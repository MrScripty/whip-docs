use std::sync::mpsc::{channel, Receiver};

use super::*;
use crate::wire::Change;

/// A project folder that is removed again, with a Git history when asked.
struct Folder(std::path::PathBuf);

impl Folder {
    fn new(name: &str) -> Self {
        let path = std::env::temp_dir().join(format!("whip-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Self(path.canonicalize().unwrap())
    }

    fn write(&self, path: &str, text: &str) {
        let path = self.0.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, text).unwrap();
    }

    fn git(&self, arguments: &[&str]) {
        let status = std::process::Command::new("git")
            .args([
                "-c",
                "user.name=t",
                "-c",
                "user.email=t@t",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(arguments)
            .current_dir(&self.0)
            .stdout(std::process::Stdio::null())
            .status();
        assert!(status.unwrap().success(), "{arguments:?}");
    }

    fn open(&self) -> (Project, Receiver<Event>) {
        let (send, events) = channel();
        let send = Mutex::new(send);
        let listener: Listener = Arc::new(move |event| {
            let _ = send.lock().unwrap().send(event);
        });
        (Project::open(&self.0, listener).unwrap(), events)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

fn next_patch(events: &Receiver<Event>) -> wire::Patch {
    loop {
        match events
            .recv_timeout(Duration::from_secs(10))
            .expect("a patch")
        {
            Event::Patch(patch) => return patch,
            _ => continue,
        }
    }
}

fn node<'a>(scene: &'a Scene, key: &str) -> &'a wire::Node {
    scene
        .nodes
        .iter()
        .find(|n| n.key == key)
        .unwrap_or_else(|| {
            panic!(
                "{key} in {:?}",
                scene.nodes.iter().map(|n| &n.key).collect::<Vec<_>>()
            )
        })
}

#[test]
fn reads_what_belongs_to_the_project_and_nothing_else() {
    let folder = Folder::new("scan");
    folder.write(".gitignore", "secret/\n");
    folder.write("src/a.ts", "export function a() {}\n");
    folder.write("secret/b.ts", "export function b() {}\n");
    folder.write("node_modules/x/index.js", "export function x() {}\n");
    folder.write("notes.md", "# hi\n");
    std::fs::write(folder.0.join("src/binary.py"), [255]).unwrap();
    #[cfg(unix)]
    std::os::unix::fs::symlink("/etc/hostname", folder.0.join("src/link.ts")).unwrap();
    let (project, _events) = folder.open();
    let scene = project.scene();
    let keys: Vec<_> = scene.nodes.iter().map(|n| n.key.as_str()).collect();
    assert_eq!(keys, ["", "src", "src/a.ts", "src/a.ts#a"]);
}

#[test]
fn an_edit_arrives_as_a_patch_that_keeps_every_other_identity() {
    let folder = Folder::new("live");
    folder.write(
        "a.ts",
        "import { b } from './b';\nexport function a() { b(1); }\nexport function c() {}\n",
    );
    folder.write("b.ts", "export function b(n: number) { return n; }\n");
    folder.git(&["init", "-q"]);
    folder.git(&["add", "."]);
    folder.git(&["commit", "-qm", "first"]);
    let (project, events) = folder.open();
    let before = project.scene();
    assert!(before.nodes.iter().all(|n| n.change.is_none()));

    folder.write("a.ts", "// moved down\nimport { b } from './b';\nexport function a() { b(2); }\nexport function c() {}\nexport function d() { b(3); }\n");
    let patch = next_patch(&events);
    let after = project.scene();
    for key in ["a.ts", "a.ts#a", "a.ts#c", "b.ts#b"] {
        assert_eq!(node(&before, key).id, node(&after, key).id, "{key}");
    }
    assert_eq!(node(&after, "a.ts#a").change, Some(Change::Modified));
    assert_eq!(node(&after, "a.ts#c").change, None);
    assert_eq!(node(&after, "a.ts#d").change, Some(Change::Added));
    let touched: BTreeSet<u32> = patch.touched.iter().copied().collect();
    let wanted = ["a.ts", "a.ts#a", "a.ts#d"].map(|key| node(&after, key).id);
    assert_eq!(touched, wanted.into_iter().collect());
    assert!(!patch.nodes.iter().any(|n| n.key.starts_with("b.ts")));

    folder.write("sub/e.ts", "export function e() {}\n");
    assert!(next_patch(&events)
        .nodes
        .iter()
        .any(|n| n.key == "sub/e.ts#e"));
    folder.write("sub/e.ts", "export function f() {}\n");
    let patch = next_patch(&events);
    assert!(patch.nodes.iter().any(|n| n.key == "sub/e.ts#f"));
    assert_eq!(patch.gone.len(), 1);

    std::fs::remove_file(folder.0.join("b.ts")).unwrap();
    let patch = next_patch(&events);
    assert!(patch.gone.contains(&node(&before, "b.ts#b").id));
    assert_eq!(project.scene().removed, ["b.ts"]);

    folder.git(&["add", "-A"]);
    folder.git(&["commit", "-qm", "second"]);
    next_patch(&events);
    assert!(project.scene().nodes.iter().all(|n| n.change.is_none()));
}

#[test]
fn traces_and_source_are_addressed_by_what_was_shown() {
    let folder = Folder::new("ask");
    folder.write(
        "a.ts",
        "export function a(x: number) {\n  return b(x);\n}\nfunction b(y: number) { return y; }\n",
    );
    let (project, _events) = folder.open();
    let inside = project.inside("a.ts#b").unwrap();
    let y = inside.steps.iter().find(|s| s.name == "y").unwrap();
    let trace = project.trace(&y.place, wire::Way::Origin).unwrap();
    let steps: Vec<_> = trace
        .steps
        .iter()
        .map(|s| (s.name.as_str(), s.within.as_str()))
        .collect();
    assert_eq!(steps, [("y", "a.ts#b"), ("x", "a.ts#a")]);
    let source = project.source("a.ts#a").unwrap();
    assert_eq!((source.line, source.text.lines().count()), (1, 3));
    assert_eq!(
        project.inside("a.ts#z").unwrap_err().code,
        RefusalCode::Gone
    );
}
