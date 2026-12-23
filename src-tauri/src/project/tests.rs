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
        self.reading(MAX_READ)
    }

    fn reading(&self, most: usize) -> (Project, Receiver<Event>) {
        let (send, events) = channel();
        let send = Mutex::new(send);
        let listener: Listener = Arc::new(move |event| {
            let _ = send.lock().unwrap().send(event);
        });
        (Project::reading(most, &self.0, listener).unwrap(), events)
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
    let expected = ["", "src", "src/a.ts", "src/a.ts#a", "src/binary.py"];
    assert_eq!(keys, expected);
    let closed = ("src/binary.py".to_owned(), Unread::Never);
    assert_eq!(unread(&project), [closed]);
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
fn an_edit_leaves_what_differs_elsewhere_alone() {
    let folder = Folder::new("elsewhere");
    let first = "export function a() { return 1; }\n";
    for path in ["a.ts", "b.ts", "deep/[c].ts", "deep/d.ts"] {
        folder.write(path, first);
    }
    folder.git(&["init", "-q"]);
    folder.git(&["add", "."]);
    folder.git(&["commit", "-qm", "first"]);
    folder.write("a.ts", "export function a() { return 2; }\n");
    let (project, events) = folder.open();
    let change = |path: &str| part(&project, path).and_then(|node| node.change);
    assert_eq!(change("a.ts"), Some(Change::Modified));

    // A name that Git would otherwise take for a pattern.
    folder.write("deep/[c].ts", "export function a() { return 3; }\n");
    next_patch(&events);
    assert_eq!(change("deep/[c].ts"), Some(Change::Modified));
    assert_eq!(change("a.ts"), Some(Change::Modified));
    assert_eq!(change("b.ts"), None);

    folder.write("a.ts", first);
    next_patch(&events);
    assert_eq!(change("a.ts"), None);
    assert_eq!(change("deep/[c].ts"), Some(Change::Modified));

    std::fs::remove_dir_all(folder.0.join("deep")).unwrap();
    while project.scene().removed != ["deep/[c].ts", "deep/d.ts"] {
        next_patch(&events);
    }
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

fn commit(folder: &Folder, message: &str) {
    folder.git(&["add", "-A"]);
    folder.git(&["commit", "-qm", message]);
}

fn part(project: &Project, key: &str) -> Option<wire::Node> {
    project.scene().nodes.into_iter().find(|n| n.key == key)
}

#[test]
fn an_earlier_moment_is_shown_with_what_it_changed_and_the_present_comes_back() {
    let folder = Folder::new("time");
    folder.git(&["init", "-q"]);
    folder.write("src/a.ts", "export function a() { return 1 }\n");
    commit(&folder, "feat: a");
    folder.write(
        "src/a.ts",
        "import { b } from './b';\nexport function a() { return b() }\n",
    );
    folder.write("src/b.ts", "export function b() { return 2 }\n");
    commit(&folder, "feat: b helps a");
    folder.write("src/c.ts", "export function c() {}\n");
    let (project, events) = folder.open();
    let present = project.scene();

    let timeline = project.timeline().unwrap();
    let subjects: Vec<_> = timeline
        .moments
        .iter()
        .map(|m| m.subject.as_str())
        .collect();
    assert_eq!(subjects, ["feat: b helps a", "feat: a"]);
    assert_eq!(timeline.moments[0].files, 2);

    let second = project.at(Some(&timeline.moments[0].commit)).unwrap();
    let change = |patch: &wire::Patch, key: &str| {
        let node = patch.nodes.iter().find(|n| n.key == key);
        node.and_then(|n| n.change)
    };
    assert_eq!(change(&second, "src/a.ts#a"), Some(Change::Modified));
    assert_eq!(change(&second, "src/b.ts#b"), Some(Change::Added));
    assert_eq!(second.gone.len(), 2, "c.ts did not exist yet");
    let source = project.source("src/a.ts#a").unwrap();
    assert_eq!(source.text, "export function a() { return b() }");

    let first = project.at(Some(&timeline.moments[1].commit)).unwrap();
    assert_eq!(change(&first, "src/a.ts#a"), Some(Change::Added));
    assert_eq!(first.cut.len(), 2, "{:?}", first.cut);

    // What happens now is not lost while someone looks back.
    folder.write("src/d.ts", "export function d() {}\n");
    while part_now(&project, "src/d.ts").is_none() {
        std::thread::sleep(Duration::from_millis(20));
    }
    assert!(!events.try_iter().any(|e| matches!(e, Event::Patch(_))));
    let back = project.at(None).unwrap();
    assert!(back.nodes.iter().any(|n| n.key == "src/d.ts#d"));
    let scene = project.scene();
    for node in &present.nodes {
        assert!(scene.nodes.contains(node), "{} changed", node.key);
    }
    let unknown = project.at(Some("0123456789")).unwrap_err();
    assert_eq!(unknown.code, RefusalCode::Gone);
}

/// Reads the present without leaving the moment that is shown.
fn part_now(project: &Project, key: &str) -> Option<wire::Node> {
    let state = project.shared.state();
    let found = state.drawn.nodes.values().find(|n| n.key == key).cloned();
    found
}

#[test]
fn the_past_of_a_part_names_only_commits_that_changed_it() {
    let folder = Folder::new("past");
    folder.git(&["init", "-q"]);
    folder.write("a.ts", "export function a() { return 1 }\n");
    commit(&folder, "one");
    folder.write(
        "a.ts",
        "export function a() { return 1 }\nexport function b() {}\n",
    );
    commit(&folder, "two");
    folder.git(&["mv", "a.ts", "moved.ts"]);
    commit(&folder, "three");
    folder.write(
        "moved.ts",
        "export function a() { return 2 }\nexport function b() {}\n",
    );
    commit(&folder, "four");
    let (project, _events) = folder.open();
    let moments = project.timeline().unwrap().moments;
    let told = |key: &str| -> Vec<(String, Change)> {
        let past = project.past(key).unwrap();
        let subject = |id: &String| {
            moments
                .iter()
                .find(|m| m.commit == *id)
                .unwrap()
                .subject
                .clone()
        };
        past.changes
            .iter()
            .map(|c| (subject(&c.commit), c.change))
            .collect()
    };
    let expected = |list: &[(&str, Change)]| -> Vec<(String, Change)> {
        list.iter().map(|(s, c)| ((*s).to_owned(), *c)).collect()
    };
    assert_eq!(
        told("moved.ts#a"),
        expected(&[("four", Change::Modified), ("one", Change::Added)])
    );
    assert_eq!(told("moved.ts#b"), expected(&[("two", Change::Added)]));
    assert_eq!(told("moved.ts").len(), 4);
    assert_eq!(told("").len(), 4);
}

#[test]
fn words_stay_with_what_they_were_about() {
    let folder = Folder::new("words");
    folder.git(&["init", "-q"]);
    folder.write("src/a.ts", "export class A { run() { return 1 } }\n");
    commit(&folder, "feat: a");
    let (project, events) = folder.open();
    let text = "  Never round up.  ";
    project.say(&["src/a.ts#A.run".to_owned()], text).unwrap();
    let words = project.words();
    assert_eq!(words.quotes[0].text, text);
    assert_eq!(words.quotes[0].about[0].now, "src/a.ts#A.run");
    let gone = project.say(&["src/a.ts#B".to_owned()], text).unwrap_err();
    assert_eq!(gone.code, RefusalCode::Gone);

    // Commit times have whole seconds.
    std::thread::sleep(Duration::from_millis(1100));
    folder.git(&["mv", "src/a.ts", "src/moved.ts"]);
    commit(&folder, "refactor: move a");
    folder.write("src/moved.ts", "export class A { go() { return 1 } }\n");
    let mut now = String::new();
    while now != "src/moved.ts#A" {
        if let Event::Words(words) = events.recv_timeout(Duration::from_secs(10)).expect("words") {
            now.clone_from(&words.quotes[0].about[0].now);
        }
    }
    assert_eq!(project.words().quotes[0].about[0].key, "src/a.ts#A.run");
    assert!(part(&project, ".whip").is_none());
}

#[test]
fn words_written_by_someone_else_appear() {
    let folder = Folder::new("words-pulled");
    folder.write("a.ts", "export function a() {}\n");
    let (project, events) = folder.open();
    let quote = Quote::new(
        "Keep it small.",
        vec![words::About {
            key: "a.ts#a".to_owned(),
            name: "a".to_owned(),
            kind: crate::model::Kind::Function,
        }],
        None,
        words::Heard::Here,
    );
    words::keep(&folder.0, &Record::Quote(quote.unwrap())).unwrap();
    loop {
        if let Event::Words(words) = events.recv_timeout(Duration::from_secs(10)).expect("words") {
            assert_eq!(words.quotes[0].text, "Keep it small.");
            break;
        }
    }
    drop(project);
}

#[cfg(unix)]
mod agents {
    use super::*;
    use crate::agent::terminal;
    use crate::words::{Heard, Status};

    /// A stand-in for Claude Code, first in the search path of this test process.
    fn stand_in(script: &str) {
        static ONCE: std::sync::Once = std::sync::Once::new();
        let bin = std::env::temp_dir().join(format!("whip-bin-{}", std::process::id()));
        std::fs::create_dir_all(&bin).unwrap();
        ONCE.call_once(|| {
            let path = std::env::var_os("PATH").unwrap_or_default();
            let places = std::iter::once(bin.clone()).chain(std::env::split_paths(&path));
            std::env::set_var("PATH", std::env::join_paths(places).unwrap());
        });
        crate::process::script(&bin.join("claude"), script);
    }

    fn until(events: &mpsc::Receiver<Event>, what: impl Fn(&wire::Run) -> bool) -> wire::Run {
        loop {
            let event = events.recv_timeout(Duration::from_secs(20)).expect("a run");
            if let Event::Run(run) = event {
                if what(&run) {
                    return run;
                }
            }
        }
    }

    #[test]
    fn an_agent_gets_the_words_and_its_work_is_written_down() {
        let folder = Folder::new("agent");
        folder.write("src/a.ts", "export function a() { return 1 }\n");
        let (project, events) = folder.open();
        let about = ["src/a.ts#a".to_owned()];
        project.say(&about, "Never return zero.").unwrap();
        stand_in(
            r#"cat > task.txt
echo '{"type":"assistant","message":{"content":[{"type":"tool_use","name":"Edit","input":{"file_path":"'"$PWD"'/src/a.ts"}}]}}'
while [ ! -e go ]; do sleep 0.05; done
echo 'export function a() { return 2 }
export function b() {}' > src/a.ts
echo '{"type":"assistant","message":{"content":[{"type":"text","text":"Returns two now."}]}}'"#,
        );
        project.ask(&about, "Return \"two\".\n", "claude").unwrap();
        let busy = until(&events, |run| run.doing.is_some());
        let doing = busy.doing.unwrap();
        assert_eq!(
            (doing.kind, doing.key.as_deref()),
            (wire::Doing::Changing, Some("src/a.ts"))
        );
        assert_eq!(project.runs().len(), 1);
        let second = project.ask(&about, "And this.", "claude").unwrap_err();
        assert_eq!(second.code, RefusalCode::Unavailable);

        folder.write("go", "");
        let run = until(&events, |run| run.status.is_some());
        assert_eq!(run.status, Some(Status::Done));
        assert_eq!(run.said.as_deref(), Some("Returns two now."));
        assert_eq!(project.runs(), []);
        let words = project.words();
        assert_eq!(words.quotes.len(), 2, "a refused question is not kept");
        let quote = &words.quotes[1];
        assert_eq!(quote.text, "Return \"two\".\n");
        assert_eq!(quote.outcomes[0].changed, ["src/a.ts#a", "src/a.ts#b"]);
        let task = std::fs::read_to_string(folder.0.join("task.txt")).unwrap();
        assert!(
            task.contains("<words>\nReturn \"two\".\n\n</words>"),
            "{task}"
        );
        assert!(task.contains("- a in src/a.ts"), "{task}");
        assert!(task.contains("Never return zero."), "{task}");

        // Closing ends an agent that is still at work, and says so in the project.
        stand_in("cat > /dev/null; sleep 60");
        project.ask(&about, "Wait.", "claude").unwrap();
        let started = std::time::Instant::now();
        project.close();
        assert!(started.elapsed() < Duration::from_secs(20));
        let kept = words::read(&folder.0);
        assert_eq!(kept.outcomes.last().unwrap().status, Status::Stopped);
    }

    #[test]
    fn a_terminal_is_heard_and_only_words_with_consequences_are_kept() {
        let folder = Folder::new("terminal");
        folder.write("src/a.ts", "export function a() { return 1 }\n");
        let (project, events) = folder.open();
        project.listen(true).unwrap();
        assert!(project.agents().terminal);
        let mut count = 0;
        let mut drop_in = |event: serde_json::Value| {
            count += 1;
            let inbox = folder.0.join(terminal::INBOX);
            let aside = inbox.join(format!(".{count}"));
            std::fs::write(&aside, event.to_string()).unwrap();
            std::fs::rename(&aside, inbox.join(format!(".{count}.json"))).unwrap();
        };
        let asked = |text: &str| serde_json::json!({"hook_event_name": "UserPromptSubmit", "session_id": "s", "prompt": text});
        let stop = serde_json::json!({"hook_event_name": "Stop", "session_id": "s"});
        drop_in(asked("What does a do?"));
        until(&events, |run| run.status.is_none());
        drop_in(stop.clone());
        until(&events, |run| run.status == Some(Status::Done));
        assert_eq!(project.words().quotes, []);

        drop_in(asked("make it three please"));
        until(&events, |run| run.status.is_none());
        let path = folder.0.join("src/a.ts");
        drop_in(
            serde_json::json!({"hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Edit", "tool_input": {"file_path": path}}),
        );
        until(&events, |run| run.doing.is_some());
        folder.write("src/a.ts", "export function a() { return 3 }\n");
        // The end may arrive before the watcher told of the edit.
        drop_in(stop);
        let run = until(&events, |run| run.status == Some(Status::Done));
        let words = project.words();
        assert_eq!(words.quotes.len(), 1);
        let quote = &words.quotes[0];
        assert_eq!(run.quote.as_deref(), Some(quote.id.as_str()));
        assert_eq!(
            (quote.text.as_str(), quote.heard),
            ("make it three please", Heard::Terminal)
        );
        assert_eq!(quote.about[0].key, "src/a.ts#a");
        project.listen(false).unwrap();
        assert!(!folder.0.join(".claude/settings.local.json").exists());
        project.close();
        assert!(!folder.0.join(terminal::INBOX).exists());
    }
}

fn unread(project: &Project) -> Vec<(String, Unread)> {
    let nodes = project.scene().nodes;
    let left = nodes.into_iter().filter_map(|n| Some((n.key, n.unread?)));
    let mut left: Vec<_> = left.collect();
    left.sort_by(|a, b| a.0.cmp(&b.0));
    left
}

fn named(patch: &wire::Patch) -> Vec<&str> {
    patch.nodes.iter().map(|node| node.key.as_str()).collect()
}

#[test]
fn every_file_is_shown_and_the_rest_is_read_on_approach() {
    let folder = Folder::new("many");
    for name in ["a", "b", "c", "d"] {
        folder.write(
            &format!("{name}.ts"),
            &format!("export function {name}() {{}}\n"),
        );
    }
    folder.git(&["init", "-q", "-b", "main"]);
    folder.git(&["add", "."]);
    folder.git(&["commit", "-qm", "feat: four"]);
    folder.write("d.ts", "export function d() { return 1; }\n");
    let (project, events) = folder.reading(2);
    // What somebody works on is read first.
    let later = |name: &str| (format!("{name}.ts"), Unread::Later);
    assert_eq!(unread(&project), [later("b"), later("c")]);

    project.near(&["b.ts".to_owned(), "a.ts".to_owned(), "gone.ts".to_owned()]);
    let patch = next_patch(&events);
    assert_eq!(named(&patch), ["b.ts", "b.ts#b"]);
    // It was opened, not changed.
    assert!(patch.touched.is_empty());
    assert!(patch.nodes.iter().all(|node| node.change.is_none()));
    assert_eq!(unread(&project), [later("c")]);

    folder.write("c.ts", "export function c() { return 2; }\n");
    let patch = next_patch(&events);
    assert_eq!(named(&patch), ["c.ts", "c.ts#c"]);
    // Which part was edited cannot be known; that the file was, can.
    assert_eq!(patch.touched.len(), 1);
    assert_eq!(unread(&project), []);
}

#[test]
fn the_past_of_files_left_for_later_shows_what_a_commit_changed() {
    let folder = Folder::new("many-past");
    folder.git(&["init", "-q", "-b", "main"]);
    for name in ["a", "b", "c"] {
        folder.write(
            &format!("{name}.ts"),
            &format!("export function {name}() {{}}\n"),
        );
    }
    folder.git(&["add", "."]);
    folder.git(&["commit", "-qm", "feat: three"]);
    folder.write("c.ts", "export function c() { return 2; }\n");
    folder.git(&["commit", "-qam", "fix: c"]);
    folder.write("a.ts", "export function a() { return 1; }\n");
    folder.git(&["commit", "-qam", "fix: a"]);
    let (project, _events) = folder.reading(1);
    let moments = project.timeline().unwrap().moments;
    let patch = project.at(Some(&moments[1].commit)).unwrap();
    let changed: Vec<_> = patch
        .nodes
        .iter()
        .filter(|n| n.change == Some(Change::Modified))
        .map(|n| n.key.as_str())
        .collect();
    assert_eq!(changed, ["c.ts", "c.ts#c"]);
    let back = project.at(None).unwrap();
    assert!(!back.nodes.is_empty());
    assert_eq!(unread(&project).len(), 2);
}

#[test]
fn a_very_large_file_is_shown_closed() {
    let folder = Folder::new("large");
    folder.write("a.ts", "export function a() {}\n");
    folder.write("data.ts", &"// a long table\n".repeat(80_000));
    let (project, _events) = folder.open();
    assert_eq!(unread(&project), [("data.ts".to_owned(), Unread::Never)]);
    assert!(project.source("data.ts").unwrap().truncated);
    project.near(&["data.ts".to_owned()]);
}
