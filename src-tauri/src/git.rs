//! Reads history through the user's own `git`. Never writes.

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

const TIMEOUT: Duration = Duration::from_secs(20);
const MAX_OUTPUT: u64 = 256 << 20;
const MAX_BLOB: usize = 1 << 20;

#[derive(Debug, Clone, thiserror::Error, PartialEq, Eq)]
pub enum GitError {
    #[error("this folder has no Git history")]
    NoHistory,
    #[error("git could not be used: {0}")]
    Unavailable(String),
}

#[derive(Debug, Clone)]
pub struct Git {
    root: PathBuf,
    /// Where the project sits inside its repository, with a trailing slash.
    prefix: String,
    pub folder: PathBuf,
}

/// A file as a commit has it: path inside the project and content identity.
pub type Tree = Vec<(String, String)>;

/// One commit on the project's own line; merged branches count as one.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub id: String,
    /// Milliseconds since 1970.
    pub at: i64,
    pub subject: String,
    pub touches: Vec<Touch>,
}

/// What a commit did to one file. Contents are named by their Git identity.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Touch {
    pub path: String,
    /// Its earlier path when it was renamed.
    pub was: Option<String>,
    pub old: Option<String>,
    pub new: Option<String>,
}

impl Git {
    pub fn open(root: &Path) -> Result<Self, GitError> {
        let bare = Self {
            root: root.to_owned(),
            prefix: String::new(),
            folder: PathBuf::new(),
        };
        let output = bare.run(&["rev-parse", "--show-prefix", "--absolute-git-dir"], None)?;
        let text = String::from_utf8_lossy(&output);
        let mut lines = text.lines();
        Ok(Self {
            prefix: lines.next().unwrap_or_default().to_owned(),
            folder: PathBuf::from(lines.next().unwrap_or_default()),
            ..bare
        })
    }

    pub fn head(&self) -> Option<String> {
        let output = self
            .run(&["rev-parse", "--verify", "-q", "HEAD"], None)
            .ok()?;
        Some(String::from_utf8_lossy(&output).trim().to_owned())
    }

    pub fn tree(&self, commit: &str) -> Result<Tree, GitError> {
        // Paths are relative to the project folder because git runs there.
        let output = self.run(&["ls-tree", "-r", "-z", commit, "--", "."], None)?;
        Ok(output
            .split(|b| *b == 0)
            .filter_map(|entry| {
                let entry = std::str::from_utf8(entry).ok()?;
                let (about, path) = entry.split_once('\t')?;
                let mut about = about.split(' ');
                let (mode, kind, id) = (about.next()?, about.next()?, about.next()?);
                (kind == "blob" && mode != "120000").then(|| (path.to_owned(), id.to_owned()))
            })
            .collect())
    }

    /// The latest commits, newest first.
    pub fn log(&self, most: usize) -> Result<Vec<Commit>, GitError> {
        let most = format!("-n{most}");
        let output = self.run(
            &[
                "log",
                &most,
                "--first-parent",
                "--diff-merges=first-parent",
                "--format=%x01%H%x00%ct%x00%s",
                "--raw",
                "--no-abbrev",
                "-M",
                "-z",
                "--relative",
                "--root",
                "--",
                ".",
            ],
            None,
        )?;
        let commits = output.split(|b| *b == 1).skip(1);
        Ok(commits.filter_map(commit).collect())
    }

    /// Files that differ from the last commit, tracked or not.
    pub fn unclean(&self) -> Result<Vec<String>, GitError> {
        let output = self.run(
            &[
                "status",
                "--porcelain=v1",
                "-z",
                "--no-renames",
                "-uall",
                "--",
                ".",
            ],
            None,
        )?;
        Ok(output
            .split(|b| *b == 0)
            .filter_map(|entry| std::str::from_utf8(entry).ok()?.get(3..))
            .filter_map(|path| path.strip_prefix(self.prefix.as_str()))
            .map(str::to_owned)
            .collect())
    }

    /// Text of many blobs in one process. Binary and oversized ones are left out.
    pub fn blobs(&self, ids: &[String]) -> Result<HashMap<String, String>, GitError> {
        if ids.is_empty() {
            return Ok(HashMap::new());
        }
        let mut input = ids.join("\n");
        input.push('\n');
        let output = self.run(&["cat-file", "--batch"], Some(input))?;
        let mut reader = BufReader::new(&output[..]);
        let mut found = HashMap::new();
        let mut header = String::new();
        loop {
            header.clear();
            if reader.read_line(&mut header).unwrap_or(0) == 0 {
                return Ok(found);
            }
            let mut parts = header.split_whitespace();
            let (Some(id), Some("blob"), Some(size)) = (parts.next(), parts.next(), parts.next())
            else {
                continue;
            };
            let Ok(size) = size.parse::<usize>() else {
                continue;
            };
            let mut content = vec![0; size + 1];
            if reader.read_exact(&mut content).is_err() {
                return Ok(found);
            }
            content.pop();
            if size <= MAX_BLOB {
                if let Ok(text) = String::from_utf8(content) {
                    found.insert(id.to_owned(), text);
                }
            }
        }
    }

    /// Runs one read-only command with bounded time and output.
    pub fn run(&self, arguments: &[&str], input: Option<String>) -> Result<Vec<u8>, GitError> {
        let unavailable = |error: std::io::Error| GitError::Unavailable(error.to_string());
        let mut child = Command::new("git")
            .args(["-c", "core.quotepath=off", "--no-optional-locks"])
            .args(arguments)
            .current_dir(&self.root)
            .env("GIT_TERMINAL_PROMPT", "0")
            .env("LC_ALL", "C")
            .stdin(if input.is_some() {
                Stdio::piped()
            } else {
                Stdio::null()
            })
            .stdout(Stdio::piped())
            .stderr(Stdio::null())
            .spawn()
            .map_err(unavailable)?;
        let writer = input.zip(child.stdin.take()).map(|(input, mut pipe)| {
            // Written beside the reader so that neither side waits for the other.
            std::thread::spawn(move || pipe.write_all(input.as_bytes()))
        });
        let stdout = child.stdout.take().expect("stdout is piped");
        let (done, finished) = mpsc::channel();
        let reader = std::thread::spawn(move || {
            let mut output = Vec::new();
            let result = stdout.take(MAX_OUTPUT).read_to_end(&mut output);
            let _ = done.send(());
            result.map(|_| output)
        });
        if finished.recv_timeout(TIMEOUT).is_err() {
            stop(&mut child);
            return Err(GitError::Unavailable("git took too long".to_owned()));
        }
        let output = reader
            .join()
            .map_err(|_| GitError::Unavailable("git output was lost".to_owned()))?
            .map_err(unavailable)?;
        if let Some(writer) = writer {
            let _ = writer.join();
        }
        let status = child.wait().map_err(unavailable)?;
        if status.success() {
            Ok(output)
        } else {
            Err(GitError::NoHistory)
        }
    }
}

fn commit(text: &[u8]) -> Option<Commit> {
    let mut parts = text.split(|b| *b == 0).map(String::from_utf8_lossy);
    let id = parts.next()?.into_owned();
    let at = parts.next()?.parse::<i64>().ok()? * 1000;
    let subject = parts.next()?.trim_end().to_owned();
    let mut touches = Vec::new();
    while let Some(about) = parts.next() {
        // :100644 100644 <old> <new> M
        let Some((_, about)) = about.split_once(':') else {
            continue;
        };
        let fields: Vec<&str> = about.split(' ').collect();
        let [_, _, old, new, status] = fields[..] else {
            continue;
        };
        let exists = |id: &str| id.bytes().any(|b| b != b'0').then(|| id.to_owned());
        let first = parts.next()?.into_owned();
        let (path, was) = if status.starts_with('R') {
            (parts.next()?.into_owned(), Some(first))
        } else {
            (first, None)
        };
        touches.push(Touch {
            path,
            was,
            old: exists(old),
            new: exists(new),
        });
    }
    Some(Commit {
        id,
        at,
        subject,
        touches,
    })
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}
