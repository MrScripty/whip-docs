//! The user's own coding agents. Each is a program they installed and signed in to; this
//! only starts it in the project, hands it their words and reads what it reports.

pub mod pumas;
mod run;
pub mod terminal;

pub use run::{Job, Run};

use std::path::PathBuf;
use std::process::Command;

use serde_json::Value;

use crate::process;

/// What an agent reported doing. Paths are as the agent wrote them.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Sign {
    Reading(Option<String>),
    Changing(Vec<String>),
    Running,
    /// Its own last words. Shown while they are fresh, never kept as intent.
    Said(String),
    Trouble(String),
}

#[derive(Debug, Clone, PartialEq, Eq)]
enum Program {
    Claude,
    Codex,
    OpenCode(pumas::Served),
}

/// An agent that can be started now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Agent {
    pub id: String,
    pub name: String,
    program: Program,
    path: PathBuf,
}

/// Every agent that is ready, and what keeps the others from being so.
pub fn all() -> (Vec<Agent>, Vec<String>) {
    let mut ready = Vec::new();
    let mut notes = Vec::new();
    for (id, name, program) in [
        ("claude", "Claude Code", Program::Claude),
        ("codex", "Codex", Program::Codex),
    ] {
        if let Some(path) = process::find(id) {
            ready.push(Agent {
                id: id.to_owned(),
                name: name.to_owned(),
                program,
                path,
            });
        }
    }
    match pumas::served() {
        Ok(models) => match process::find("opencode") {
            Some(path) => ready.extend(models.into_iter().map(|served| Agent {
                id: format!("pumas:{}", served.model),
                name: format!("{} on this computer", served.model),
                program: Program::OpenCode(served),
                path: path.clone(),
            })),
            None => notes.push(
                "Models served by Pumas need OpenCode to edit files. Install it to use them."
                    .to_owned(),
            ),
        },
        Err(note) => notes.extend(note),
    }
    if ready.is_empty() {
        notes.insert(
            0,
            "No coding agent was found. Install Claude Code or Codex, or serve a model with Pumas."
                .to_owned(),
        );
    }
    (ready, notes)
}

impl Agent {
    /// The command and whether it reads its task from standard input.
    fn command(&self, task: &str) -> (Command, bool) {
        let mut command = process::command(&self.path);
        // Set for hooks, so that they do not report this run a second time.
        command.env(terminal::OWN_RUN, "1");
        let reads = match &self.program {
            Program::Claude => {
                command
                    .env_remove("CLAUDECODE")
                    .env_remove("CLAUDE_CODE_ENTRYPOINT")
                    .args(["-p", "--output-format", "stream-json", "--verbose"])
                    .args(["--permission-mode", "acceptEdits"]);
                true
            }
            Program::Codex => {
                command.args(["exec", "--json", "--sandbox", "workspace-write", "-"]);
                true
            }
            Program::OpenCode(served) => {
                command
                    .env("OPENCODE_CONFIG_CONTENT", served.configuration())
                    .args(["run", "--standalone", "--format", "json"])
                    .args(["--title", "Whip Docs", "--model"])
                    .arg(format!("pumas/{}", served.model))
                    .arg(task);
                false
            }
        };
        (command, reads)
    }

    /// Reads one line of the agent's report. Lines that say nothing useful are common.
    pub fn read(&self, line: &str) -> Vec<Sign> {
        let Ok(line) = serde_json::from_str::<Value>(line) else {
            return Vec::new();
        };
        match &self.program {
            Program::Claude => claude(&line),
            Program::Codex => codex(&line),
            Program::OpenCode(_) => opencode(&line),
        }
    }

    #[cfg(test)]
    pub fn sample(name: &str, path: PathBuf) -> Self {
        Self {
            id: name.to_owned(),
            name: name.to_owned(),
            program: Program::Claude,
            path,
        }
    }
}

fn text(value: &Value) -> Option<String> {
    let text = value.as_str()?.trim();
    (!text.is_empty()).then(|| text.to_owned())
}

/// What a file tool does, by the names agents give their tools.
pub(crate) fn tool(name: &str, input: &Value) -> Sign {
    let path = ["file_path", "filePath", "notebook_path", "path"]
        .iter()
        .find_map(|key| text(&input[*key]));
    match (name.to_ascii_lowercase().as_str(), path) {
        ("edit" | "write" | "multiedit" | "notebookedit" | "patch", Some(path)) => {
            Sign::Changing(vec![path])
        }
        ("read" | "grep" | "glob" | "list", path) => Sign::Reading(path),
        _ => Sign::Running,
    }
}

fn claude(line: &Value) -> Vec<Sign> {
    match line["type"].as_str() {
        Some("assistant") => line["message"]["content"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(|part| match part["type"].as_str()? {
                "tool_use" => Some(tool(part["name"].as_str()?, &part["input"])),
                "text" => text(&part["text"]).map(Sign::Said),
                _ => None,
            })
            .collect(),
        Some("result") => {
            let mut signs = Vec::new();
            let denied: Vec<&str> = line["permission_denials"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|denial| denial["tool_name"].as_str())
                .collect();
            if line["is_error"] == true {
                let said = text(&line["result"]);
                signs.push(Sign::Trouble(said.unwrap_or_else(|| {
                    "Claude Code stopped without saying why.".to_owned()
                })));
            } else if let Some(tool) = denied.first() {
                signs.push(Sign::Trouble(format!(
                    "Claude Code was not allowed to use {tool}. You can allow it in its own settings."
                )));
            }
            signs
        }
        _ => Vec::new(),
    }
}

fn codex(line: &Value) -> Vec<Sign> {
    let item = &line["item"];
    let sign = match line["type"].as_str() {
        Some("turn.failed") => text(&line["error"]["message"]).map(Sign::Trouble),
        Some("error") => text(&line["message"]).map(Sign::Trouble),
        Some("item.started" | "item.completed") => match item["type"].as_str() {
            Some("file_change") => Some(Sign::Changing(
                item["changes"]
                    .as_array()
                    .into_iter()
                    .flatten()
                    .filter_map(|change| text(&change["path"]))
                    .collect(),
            )),
            Some("command_execution") => Some(Sign::Running),
            Some("agent_message") => text(&item["text"]).map(Sign::Said),
            _ => None,
        },
        _ => None,
    };
    sign.into_iter().collect()
}

fn opencode(line: &Value) -> Vec<Sign> {
    let part = &line["part"];
    let sign = match line["type"].as_str() {
        Some("tool_use") => part["tool"]
            .as_str()
            .map(|name| tool(name, &part["state"]["input"])),
        Some("text") => text(&part["text"]).map(Sign::Said),
        Some("error") => {
            let error = &line["error"];
            let said = text(&error["data"]["message"]).or_else(|| text(&error["message"]));
            Some(Sign::Trouble(said.unwrap_or_else(|| {
                "OpenCode stopped without saying why.".to_owned()
            })))
        }
        _ => None,
    };
    sign.into_iter().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(program: Program, lines: &str) -> Vec<Sign> {
        let agent = Agent {
            program,
            ..Agent::sample("x", PathBuf::new())
        };
        lines.lines().flat_map(|line| agent.read(line)).collect()
    }

    // Shortened from real runs of Claude Code 2.1.357, Codex 0.179.0 and OpenCode 2.4.4.

    #[test]
    fn claude_code_is_understood() {
        let signs = read(
            Program::Claude,
            r#"{"type":"system","subtype":"init","cwd":"/p"}
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"t","name":"Bash","input":{"command":"grep -n x"}}]}}
{"type":"user","message":{"role":"user","content":[{"tool_use_id":"t","type":"tool_result","content":"1:x"}]}}
{"type":"assistant","message":{"content":[{"type":"tool_use","id":"u","name":"Edit","input":{"file_path":"/p/src/prices.ts","old_string":"1","new_string":"2"}}]}}
{"type":"assistant","message":{"content":[{"type":"text","text":"I changed it."}]}}
{"type":"result","subtype":"success","is_error":false,"result":"I changed it.","permission_denials":[]}"#,
        );
        let changing = Sign::Changing(vec!["/p/src/prices.ts".to_owned()]);
        let said = Sign::Said("I changed it.".to_owned());
        assert_eq!(signs, [Sign::Running, changing, said]);
        let failed = r#"{"type":"result","is_error":true,"result":"Invalid API key"}"#;
        let trouble = Sign::Trouble("Invalid API key".to_owned());
        assert_eq!(read(Program::Claude, failed), [trouble]);
    }

    #[test]
    fn codex_is_understood() {
        let signs = read(
            Program::Codex,
            r#"{"type":"thread.started","thread_id":"01a"}
{"type":"item.completed","item":{"id":"i0","type":"error","message":"Model metadata not found.","severity":"warning"}}
{"type":"item.started","item":{"id":"i1","type":"command_execution","command":"/bin/bash -lc 'cat a.ts'","aggregated_output":"","exit_code":null,"status":"in_progress"}}
{"type":"item.started","item":{"id":"i2","type":"file_change","changes":[{"path":"/p/b.ts","kind":"add"},{"path":"/p/a.ts","kind":"update"}],"status":"in_progress"}}
{"type":"item.completed","item":{"id":"i3","type":"agent_message","text":"done"}}
{"type":"error","message":"You've hit your usage limit."}"#,
        );
        let changing = Sign::Changing(vec!["/p/b.ts".to_owned(), "/p/a.ts".to_owned()]);
        let said = Sign::Said("done".to_owned());
        let limit = Sign::Trouble("You've hit your usage limit.".to_owned());
        assert_eq!(signs, [Sign::Running, changing, said, limit]);
    }

    #[test]
    fn opencode_is_understood() {
        let signs = read(
            Program::OpenCode(pumas::Served::sample()),
            r#"{"type":"step_start","part":{"type":"step-start"}}
{"type":"tool_use","part":{"type":"tool","tool":"write","state":{"status":"completed","input":{"path":"/p/new.ts","content":""}}}}
{"type":"text","part":{"type":"text","text":"Added fresh()."}}"#,
        );
        let said = Sign::Said("Added fresh().".to_owned());
        assert_eq!(signs, [Sign::Changing(vec!["/p/new.ts".to_owned()]), said]);
    }

    #[test]
    fn noise_is_passed_over() {
        for program in [Program::Claude, Program::Codex] {
            assert_eq!(read(program, "not json\n{}\n[]\n{\"type\":7}\n"), []);
        }
    }
}
