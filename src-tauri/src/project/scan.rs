//! Finds the source files that belong to a project.

use std::path::Path;

use ignore::WalkBuilder;

use crate::model::Manifests;
use crate::source::{read_bounded_source, ValidatedRepoPath};
use crate::syntax::{route, Dialect};

/// Beyond this a picture of single files stops helping; the scene says it is cut.
pub const MAX_FILES: usize = 12_000;
/// Larger files are generated far more often than written.
const MAX_BYTES: u64 = 1024 * 1024;

/// Folders of other people's code and of build output, even when not ignored by Git.
const FOREIGN: &[&str] = &[
    "node_modules",
    "target",
    "dist",
    "build",
    "out",
    "vendor",
    "third_party",
    "venv",
    "site-packages",
    "__pycache__",
    "zig-cache",
    "zig-out",
    "bin",
    "obj",
    "coverage",
];

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Scan {
    pub files: Vec<(String, Dialect)>,
    pub folders: Vec<String>,
    pub manifests: Manifests,
    pub truncated: bool,
}

pub fn scan(root: &ValidatedRepoPath) -> Scan {
    let mut scan = Scan::default();
    let mut headers = Vec::new();
    let walk = WalkBuilder::new(root.as_path())
        .require_git(false)
        .follow_links(false)
        .max_depth(Some(40))
        .filter_entry(|entry| {
            let folder = entry.file_type().is_some_and(|t| t.is_dir());
            let name = entry.file_name().to_string_lossy();
            entry.depth() == 0 || !folder || !is_foreign(&name)
        })
        .build();
    for entry in walk.flatten() {
        let Some(path) = relative(root.as_path(), entry.path()) else {
            continue;
        };
        let Some(kind) = entry.file_type() else {
            continue;
        };
        if kind.is_dir() {
            scan.folders.push(path);
            continue;
        }
        if !kind.is_file() {
            continue;
        }
        if is_manifest(&path) {
            if let Ok(text) = read_bounded_source(root, &path) {
                manifest(&path, &text, &mut scan.manifests);
            }
        }
        let header = path.ends_with(".h");
        let dialect = route(&path, None);
        if !header && dialect.is_err() || is_generated(&path) {
            continue;
        }
        if entry.metadata().is_ok_and(|m| m.len() > MAX_BYTES) {
            continue;
        }
        if scan.files.len() + headers.len() >= MAX_FILES {
            scan.truncated = true;
            break;
        }
        match dialect {
            Ok(dialect) => scan.files.push((path, dialect)),
            Err(_) => headers.push(path),
        }
    }
    let dialect = header_dialect(scan.files.iter().map(|(_, d)| *d));
    scan.files
        .extend(headers.into_iter().map(|path| (path, dialect)));
    let own = [".whip", crate::words::FOLDER, crate::agent::terminal::INBOX];
    let is_folder = |path: &&str| {
        let about = root.as_path().join(path).symlink_metadata();
        about.is_ok_and(|m| m.is_dir())
    };
    scan.folders
        .extend(own.iter().copied().filter(is_folder).map(str::to_owned));
    scan.files.sort();
    scan.folders.sort();
    scan.manifests.npm.sort();
    scan.manifests.cargo.sort();
    // Longer prefixes are more specific.
    scan.manifests
        .aliases
        .sort_by(|a, b| b.0.len().cmp(&a.0.len()).then(a.cmp(b)));
    scan
}

/// A `.h` file is C unless the project has C++ around it.
pub fn header_dialect(others: impl IntoIterator<Item = Dialect>) -> Dialect {
    if others.into_iter().any(|d| d == Dialect::Cpp) {
        Dialect::Cpp
    } else {
        Dialect::C
    }
}

/// Whether a path is source this product reads, wherever it comes from.
pub fn reads(path: &str) -> bool {
    !is_generated(path)
        && (path.ends_with(".h") || route(path, None).is_ok())
        && !path.rsplit_once('/').is_some_and(|(folders, _)| {
            folders
                .split('/')
                .any(|f| is_foreign(f) || f.starts_with('.'))
        })
}

pub fn is_manifest(path: &str) -> bool {
    let name = path.rsplit('/').next().unwrap_or(path);
    matches!(
        name,
        "Cargo.toml"
            | "package.json"
            | "tsconfig.json"
            | "jsconfig.json"
            | ".gitignore"
            | ".ignore"
    )
}

pub fn relative(root: &Path, path: &Path) -> Option<String> {
    let inside = path.strip_prefix(root).ok()?;
    let parts: Option<Vec<&str>> = inside.iter().map(|part| part.to_str()).collect();
    Some(parts?.join("/"))
}

fn is_foreign(name: &str) -> bool {
    FOREIGN.contains(&name)
}

fn is_generated(path: &str) -> bool {
    path.contains(".min.") || path.ends_with(".d.ts") && path.contains("generated")
}

fn manifest(path: &str, text: &str, into: &mut Manifests) {
    let (folder, name) = path.rsplit_once('/').unwrap_or(("", path));
    match name {
        "Cargo.toml" => {
            let mut section = "";
            for line in text.lines().map(str::trim) {
                if line.starts_with('[') {
                    section = line;
                } else if section == "[package]" && line.starts_with("name") {
                    if let Some(name) = line.split('"').nth(1) {
                        into.cargo.push((name.replace('-', "_"), folder.to_owned()));
                    }
                }
            }
        }
        "package.json" => {
            let parsed: Option<serde_json::Value> = serde_json::from_str(text).ok();
            if let Some(name) = parsed.as_ref().and_then(|p| p["name"].as_str()) {
                into.npm.push((name.to_owned(), folder.to_owned()));
            }
        }
        "tsconfig.json" | "jsconfig.json" => {
            // These files allow comments; whole-line ones are the usual case.
            let plain: String = text
                .lines()
                .filter(|line| !line.trim_start().starts_with("//"))
                .collect();
            let parsed: Option<serde_json::Value> = serde_json::from_str(&plain).ok();
            let Some(options) = parsed.as_ref().map(|p| &p["compilerOptions"]) else {
                return;
            };
            let base = options["baseUrl"].as_str().unwrap_or(".");
            for (prefix, targets) in options["paths"].as_object().into_iter().flatten() {
                let Some(target) = targets[0].as_str() else {
                    continue;
                };
                let folder = [folder, base, target.trim_end_matches('*')]
                    .iter()
                    .flat_map(|part| part.split('/'))
                    .filter(|part| !part.is_empty() && *part != ".")
                    .collect::<Vec<_>>()
                    .join("/");
                into.aliases
                    .push((prefix.trim_end_matches('*').to_owned(), folder));
            }
        }
        _ => {}
    }
}
