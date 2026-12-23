//! Listens to Claude Code in a terminal, when the person asks for it. Its hooks drop one
//! small file per event into the project; nothing listens on the network. They do so
//! only while the project is open here, and nothing collects otherwise.

use std::io::Write;
use std::path::{Path, PathBuf};

use serde_json::{json, Map, Value};

use super::{tool, Sign};
use crate::words::folder;

/// Set for agents started here: they are followed directly.
pub const OWN_RUN: &str = "WHIP_DOCS_RUN";
pub const INBOX: &str = ".whip/live";
const SETTINGS: &str = ".claude/settings.local.json";
const OPEN: &str = "open";
/// How often the marker has to be renewed. The hook allows for three times as long.
pub const RENEW: std::time::Duration = std::time::Duration::from_secs(60);
const MOST: u64 = 8 << 20;

/// Never fails and never answers, so it cannot get in the way of the agent.
const HOOK: &str = r#"[ -z "$WHIP_DOCS_RUN" ] && d="$CLAUDE_PROJECT_DIR/.whip/live" && [ -n "$(find "$d/open" -mmin -3 2>/dev/null)" ] && t="$(mktemp "$d/.XXXXXXXX")" && cat > "$t" && mv "$t" "$t.json"; exit 0"#;
const TOOLS: &str = "Read|Grep|Glob|Edit|Write|MultiEdit|NotebookEdit|Bash";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Heard {
    pub session: String,
    pub what: What,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum What {
    /// The person's words.
    Asked(String),
    Did(Sign),
    Finished,
}

pub fn installed(root: &Path) -> bool {
    std::fs::read_to_string(root.join(SETTINGS)).is_ok_and(|text| text.contains(INBOX))
}

/// Adds the hooks to the person's own settings for this project, or takes them out.
/// Everything else in the file stays.
pub fn install(root: &Path, on: bool) -> Result<(), String> {
    let place = folder(root, ".claude").map_err(|error| error.to_string())?;
    let path = root.join(SETTINGS);
    if path.symlink_metadata().is_ok_and(|about| !about.is_file()) {
        return Err(format!(
            "{SETTINGS} is not a plain file, so it was left alone."
        ));
    }
    let mut settings: Map<String, Value> = match std::fs::read_to_string(&path) {
        Ok(text) => serde_json::from_str(&text)
            .map_err(|_| format!("{SETTINGS} cannot be understood, so it was left alone."))?,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => Map::new(),
        Err(error) => return Err(format!("{SETTINGS} could not be read: {error}.")),
    };
    let unknown =
        || format!("The hooks in {SETTINGS} have an unknown shape, so they were left alone.");
    let mut hooks = match settings.remove("hooks") {
        Some(Value::Object(hooks)) => hooks,
        Some(_) => return Err(unknown()),
        None => Map::new(),
    };
    for groups in hooks.values_mut() {
        let groups = groups.as_array_mut().ok_or_else(unknown)?;
        for group in groups.iter_mut() {
            if let Some(list) = group["hooks"].as_array_mut() {
                list.retain(|hook| !hook["command"].as_str().is_some_and(|c| c.contains(INBOX)));
            }
        }
        groups.retain(|group| has_any(&group["hooks"]));
    }
    hooks.retain(|_, groups| has_any(groups));
    if on {
        let hook = json!([{ "type": "command", "command": HOOK }]);
        for (event, group) in [
            ("UserPromptSubmit", json!({ "hooks": hook })),
            ("PostToolUse", json!({ "matcher": TOOLS, "hooks": hook })),
            ("Stop", json!({ "hooks": hook })),
        ] {
            let groups = hooks.entry(event).or_insert_with(|| json!([]));
            groups.as_array_mut().ok_or_else(unknown)?.push(group);
        }
    }
    if !hooks.is_empty() {
        settings.insert("hooks".to_owned(), Value::Object(hooks));
    }
    let failed = |error: std::io::Error| format!("{SETTINGS} could not be saved: {error}.");
    if settings.is_empty() {
        match std::fs::remove_file(&path) {
            Err(error) if error.kind() != std::io::ErrorKind::NotFound => {
                return Err(failed(error))
            }
            _ => {}
        }
        // Goes only when nothing else is in it.
        let _ = std::fs::remove_dir(place);
        return Ok(());
    }
    std::fs::create_dir_all(&place).map_err(failed)?;
    let mut text = serde_json::to_string_pretty(&settings).expect("settings are plain data");
    text.push('\n');
    let aside = place.join(".settings.local.whip");
    std::fs::write(&aside, text)
        .and_then(|()| std::fs::rename(&aside, &path))
        .map_err(failed)
}

/// False for lists that were left with nothing in them.
fn has_any(list: &Value) -> bool {
    list.as_array().map_or(true, |list| !list.is_empty())
}

/// Opens the inbox, or renews the marker that says someone is listening.
pub fn listen(root: &Path) -> std::io::Result<()> {
    let inbox = folder(root, INBOX)?;
    if !inbox.is_dir() {
        std::fs::create_dir_all(&inbox)?;
        ignore(root)?;
    }
    std::fs::write(inbox.join(OPEN), "")
}

/// Events are nobody else's business: Git must not pick them up.
fn ignore(root: &Path) -> std::io::Result<()> {
    let path = root.join(".whip/.gitignore");
    let text = std::fs::read_to_string(&path).unwrap_or_default();
    if text.lines().any(|line| line.trim() == "live/") {
        return Ok(());
    }
    let mut file = std::fs::OpenOptions::new()
        .create(true)
        .append(true)
        .open(path)?;
    let gap = if text.is_empty() || text.ends_with('\n') {
        ""
    } else {
        "\n"
    };
    writeln!(file, "{gap}live/")
}

/// Closes the inbox and removes what is still in it.
pub fn leave(root: &Path) {
    let Ok(inbox) = folder(root, INBOX) else {
        return;
    };
    let _ = std::fs::remove_file(inbox.join(OPEN));
    for (_, path) in files(&inbox) {
        let _ = std::fs::remove_file(path);
    }
    let _ = std::fs::remove_dir(inbox);
}

/// Takes everything out of the inbox, in the order it happened.
pub fn collect(root: &Path) -> Vec<Heard> {
    let Ok(inbox) = folder(root, INBOX) else {
        return Vec::new();
    };
    let mut heard = Vec::new();
    for (size, path) in files(&inbox) {
        let text = (size <= MOST)
            .then(|| std::fs::read_to_string(&path).ok())
            .flatten();
        let _ = std::fs::remove_file(&path);
        let event = text.and_then(|text| serde_json::from_str::<Value>(&text).ok());
        heard.extend(event.as_ref().and_then(understand));
    }
    heard
}

/// Complete events, oldest first.
fn files(inbox: &Path) -> Vec<(u64, PathBuf)> {
    let mut files: Vec<_> = std::fs::read_dir(inbox)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_name().to_string_lossy().ends_with(".json"))
        .filter_map(|entry| {
            let about = entry.metadata().ok().filter(std::fs::Metadata::is_file)?;
            Some((about.modified().ok()?, about.len(), entry.path()))
        })
        .collect();
    files.sort();
    files
        .into_iter()
        .map(|(_, size, path)| (size, path))
        .collect()
}

fn understand(event: &Value) -> Option<Heard> {
    let what = match event["hook_event_name"].as_str()? {
        "UserPromptSubmit" => {
            What::Asked(event["prompt"].as_str().filter(|p| is_said(p))?.to_owned())
        }
        "PostToolUse" => What::Did(tool(event["tool_name"].as_str()?, &event["tool_input"])),
        "Stop" => What::Finished,
        _ => return None,
    };
    Some(Heard {
        session: event["session_id"].as_str()?.to_owned(),
        what,
    })
}

/// Claude Code also submits messages of its own. Those are not the person's words.
fn is_said(prompt: &str) -> bool {
    const MACHINE: [&str; 4] = [
        "<task-notification",
        "<system-reminder",
        "<local-command",
        "<command-",
    ];
    let prompt = prompt.trim_start();
    !prompt.is_empty() && !MACHINE.iter().any(|start| prompt.starts_with(start))
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("whip-hear-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    /// Runs the installed command the way Claude Code does.
    fn hook(root: &Path, event: &Value, own: bool) {
        let settings = std::fs::read_to_string(root.join(SETTINGS)).unwrap();
        let settings: Value = serde_json::from_str(&settings).unwrap();
        let command = &settings["hooks"]["Stop"][0]["hooks"][0]["command"];
        let mut shell = std::process::Command::new("sh");
        shell.args(["-c", command.as_str().unwrap()]);
        shell.env("CLAUDE_PROJECT_DIR", root).env_remove(OWN_RUN);
        if own {
            shell.env(OWN_RUN, "1");
        }
        let timeout = std::time::Duration::from_secs(10);
        crate::process::answer(&mut shell, Some(event.to_string()), timeout, 1000).unwrap();
    }

    #[test]
    fn events_arrive_in_order_and_only_while_someone_listens() {
        let root = root("order");
        install(&root, true).unwrap();
        let asked = |text: &str| json!({"hook_event_name": "UserPromptSubmit", "session_id": "s", "prompt": text});
        hook(&root, &asked("too early"), false);
        listen(&root).unwrap();
        hook(&root, &asked("Say \"yes\"\nto it"), false);
        hook(&root, &asked("from here"), true);
        hook(
            &root,
            &asked("<task-notification>done</task-notification>"),
            false,
        );
        hook(
            &root,
            &json!({"hook_event_name": "PostToolUse", "session_id": "s", "tool_name": "Edit", "tool_input": {"file_path": "/p/a.ts"}}),
            false,
        );
        hook(
            &root,
            &json!({"hook_event_name": "Stop", "session_id": "s"}),
            false,
        );
        let heard: Vec<What> = collect(&root).into_iter().map(|h| h.what).collect();
        let edit = What::Did(Sign::Changing(vec!["/p/a.ts".to_owned()]));
        assert_eq!(
            heard,
            [
                What::Asked("Say \"yes\"\nto it".to_owned()),
                edit,
                What::Finished
            ]
        );
        assert_eq!(collect(&root), []);
        leave(&root);
        assert!(!root.join(INBOX).exists());
        assert_eq!(
            std::fs::read_to_string(root.join(".whip/.gitignore")).unwrap(),
            "live/\n"
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn other_settings_stay_as_they_were() {
        let root = root("settings");
        let path = root.join(SETTINGS);
        std::fs::create_dir_all(root.join(".claude")).unwrap();
        let own = json!({
            "zeta": 1,
            "hooks": { "Stop": [{ "hooks": [{ "type": "command", "command": "chime" }] }] },
            "alpha": [true],
        });
        let text = serde_json::to_string_pretty(&own).unwrap() + "\n";
        std::fs::write(&path, &text).unwrap();
        install(&root, true).unwrap();
        install(&root, true).unwrap();
        assert!(installed(&root));
        let now: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(now["hooks"]["Stop"].as_array().unwrap().len(), 2);
        install(&root, false).unwrap();
        let back: Value = serde_json::from_str(&std::fs::read_to_string(&path).unwrap()).unwrap();
        assert_eq!(back, own);
        assert!(!installed(&root));

        std::fs::write(&path, "{ // mine\n}").unwrap();
        assert!(install(&root, true).unwrap_err().contains("left alone"));
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "{ // mine\n}");
        std::fs::remove_dir_all(root).unwrap();
    }
}
