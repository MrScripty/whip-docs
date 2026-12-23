//! What agents do in this project: runs started here, and sessions heard from a
//! terminal. Both end as facts beside the words that caused them.

use std::collections::BTreeSet;
use std::fmt::Write;
use std::path::Path;
use std::sync::mpsc;
use std::time::Duration;

use super::scene::{compare, Changes};
use super::{gone, scan, Files, Project, Shared, Signal};
use crate::agent::terminal::{self, What};
use crate::agent::{self, Job, Run, Sign};
use crate::model::Kind;
use crate::wire::{self, Change, Event, Refusal, RefusalCode};
use crate::words::{self, Heard, Moment, Outcome, Record, Status, Version};

/// Reading a whole project again takes a second or two at most.
const SETTLED: Duration = Duration::from_secs(60);
/// Earlier words handed to an agent, latest first.
const MOST_EARLIER: usize = 24;
/// More places than this are named by what contains them.
const MOST_PLACES: usize = 6;

/// A turn in a terminal that has not ended yet.
pub struct Session {
    asked: String,
    at: Moment,
    before: Files,
    run: wire::Run,
}

impl Project {
    pub fn agents(&self) -> wire::Agents {
        let (agents, notes) = agent::all();
        wire::Agents {
            agents: agents
                .into_iter()
                .map(|agent| wire::Agent {
                    id: agent.id,
                    name: agent.name,
                })
                .collect(),
            notes,
            terminal: terminal::installed(self.root()),
        }
    }

    /// Runs that have not ended.
    pub fn runs(&self) -> Vec<wire::Run> {
        let state = self.shared.state();
        let sessions = state.sessions.values().map(|session| session.run.clone());
        state.run.iter().cloned().chain(sessions).collect()
    }

    /// Follows Claude Code in a terminal, or stops doing so.
    pub fn listen(&self, on: bool) -> Result<(), Refusal> {
        let failed = |message| Refusal::new(RefusalCode::Failed, message);
        terminal::install(self.root(), on).map_err(failed)?;
        if on {
            terminal::listen(self.root()).map_err(|error| failed(error.to_string()))?;
            // Its folder is new and has to be watched.
            self.settle();
        } else {
            terminal::leave(self.root());
        }
        Ok(())
    }

    /// Keeps the person's words, then hands them to an agent.
    pub fn ask(&self, about: &[String], text: &str, id: &str) -> Result<String, Refusal> {
        let mut running = self.run();
        if running.as_ref().is_some_and(|run| !run.is_over()) {
            return Err(Refusal::new(
                RefusalCode::Unavailable,
                "An agent is still working here. Wait for it or stop it first.",
            ));
        }
        *running = None;
        let agent = agent::all().0.into_iter().find(|agent| agent.id == id);
        let agent = agent.ok_or_else(|| {
            Refusal::new(
                RefusalCode::Unavailable,
                "This agent is not available any more.",
            )
        })?;
        let task = self.shared.task(about, text)?;
        self.settle();
        let quote = self.shared.say(about, text, Heard::Here)?;
        let before = self.shared.state().files.clone();
        let name = agent.name.clone();
        {
            let mut state = self.shared.state();
            state.run = Some(wire::Run {
                id: quote.clone(),
                agent: name.clone(),
                quote: Some(quote.clone()),
                at: Moment::now().0,
                status: None,
                doing: None,
                said: None,
                trouble: None,
            });
            (self.shared.listener)(Event::Run(state.run.clone().expect("just set")));
        }
        let (shared, ending) = (self.shared.clone(), self.shared.clone());
        let (signals, kept) = (self.signals.clone(), quote.clone());
        let started = Run::start(
            &Job { agent, task },
            self.root(),
            move |sign| {
                let mut state = shared.state();
                if let Some(run) = &mut state.run {
                    follow(run, sign, shared.root.as_path());
                    (shared.listener)(Event::Run(run.clone()));
                }
            },
            move |status| {
                settle(&signals);
                let changes = ending.since(&before);
                ending.record(&kept, name, status, &changes);
                ending.end_run(status);
            },
        );
        match started {
            Ok(run) => {
                *running = Some(run);
                Ok(quote)
            }
            Err(error) => {
                let mut state = self.shared.state();
                if let Some(run) = &mut state.run {
                    run.trouble = Some(format!("{} could not be started: {error}.", run.agent));
                }
                drop(state);
                self.shared.end_run(Status::Failed);
                // The words are kept all the same.
                Ok(quote)
            }
        }
    }

    pub fn stop(&self) {
        if let Some(run) = self.run().take() {
            run.stop();
        }
    }

    fn settle(&self) {
        settle(&self.signals);
    }
}

/// Waits until the model shows what is on the disk now.
fn settle(signals: &mpsc::Sender<Signal>) {
    let (done, settled) = mpsc::channel();
    if signals.send(Signal::Settle(done)).is_ok() {
        let _ = settled.recv_timeout(SETTLED);
    }
}

fn follow(run: &mut wire::Run, sign: Sign, root: &Path) {
    let inside = |path: &str| {
        let path = Path::new(path);
        if path.is_relative() {
            return Some(path.to_str()?.trim_start_matches("./").to_owned());
        }
        let real = || scan::relative(root, &path.canonicalize().ok()?);
        scan::relative(root, path).or_else(real)
    };
    // An agent that goes on has got over what troubled it.
    run.trouble = None;
    let (kind, key) = match sign {
        Sign::Reading(path) => (wire::Doing::Reading, path.as_deref().and_then(inside)),
        Sign::Changing(paths) => (
            wire::Doing::Changing,
            paths.last().and_then(|path| inside(path)),
        ),
        // It is still about the last place it looked at.
        Sign::Running => (
            wire::Doing::Running,
            run.doing.take().and_then(|doing| doing.key),
        ),
        Sign::Said(text) => {
            run.said = Some(text);
            return;
        }
        Sign::Trouble(text) => {
            run.trouble = Some(text);
            return;
        }
    };
    run.doing = Some(wire::Activity { kind, key });
}

impl Shared {
    fn end_run(&self, status: Status) {
        let mut state = self.state();
        if let Some(mut run) = state.run.take() {
            run.status = Some(status);
            run.doing = None;
            (self.listener)(Event::Run(run));
        }
    }

    /// What is different now, named as closely as possible and each thing once.
    fn since(&self, before: &Files) -> Changes {
        let now = self.state().files.clone();
        let paths: BTreeSet<&String> = before.keys().chain(now.keys()).collect();
        let pairs = paths.into_iter().map(|path| {
            (
                path.as_str(),
                before.get(path).cloned(),
                now.get(path).cloned(),
            )
        });
        tidy(compare(pairs))
    }

    fn record(&self, quote: &str, agent: String, status: Status, changes: &Changes) {
        let mut changed: Vec<String> = changes.now.keys().cloned().collect();
        changed.sort();
        let outcome = Record::Outcome(Outcome {
            version: Version,
            at: Moment::now(),
            quote: quote.to_owned(),
            agent,
            status,
            changed,
            removed: changes.removed.clone(),
        });
        if let Err(error) = words::keep(self.root.as_path(), &outcome) {
            if let Some(run) = &mut self.state().run {
                run.trouble = Some(error.to_string());
            }
        }
        self.recall_words();
    }

    /// What the agent is told: where, the exact words, and what was said there before.
    fn task(&self, about: &[String], text: &str) -> Result<String, Refusal> {
        let state = self.state();
        let mut task = String::from("The user selected these parts of the project:\n");
        for key in about {
            let node = state.drawn.nodes.values().find(|node| node.key == *key);
            let node = node.ok_or_else(gone)?;
            let (path, part) = key.split_once('#').unwrap_or((key, ""));
            let _ = match node.kind {
                _ if key.is_empty() => writeln!(task, "- the whole project"),
                Kind::Directory => writeln!(task, "- the folder {path}"),
                Kind::File => writeln!(task, "- the file {path}"),
                _ => writeln!(task, "- {part} in {path}"),
            };
        }
        let _ = write!(
            task,
            "\nAbout them, the user says, word for word:\n\n<words>\n{text}\n</words>\n"
        );
        let near = |now: &str| about.iter().any(|key| holds(key, now) || holds(now, key));
        let earlier: Vec<&wire::Quote> = state
            .told
            .quotes
            .iter()
            .rev()
            .filter(|quote| quote.about.iter().any(|about| near(&about.now)))
            .take(MOST_EARLIER)
            .collect();
        if !earlier.is_empty() {
            task.push_str(
                "\nEarlier the user said this about the same parts, oldest first. \
                 It still holds unless later words change it:\n",
            );
            for quote in earlier.into_iter().rev() {
                let day = Moment(quote.at).to_string();
                let place = quote.about.first().map_or("", |about| about.now.as_str());
                let place = if place.is_empty() {
                    "the project"
                } else {
                    place
                };
                let _ = write!(
                    task,
                    "\n<words date=\"{}\" about=\"{place}\">\n{}\n</words>\n",
                    &day[..10],
                    quote.text
                );
            }
        }
        task.push_str(
            "\nMake the change the user asks for in this folder, and keep to the parts \
             above unless it needs more. Do not edit anything in .whip. \
             If the words leave a real choice open, say so instead of guessing.\n",
        );
        Ok(task)
    }

    /// Reads what came in from a terminal. Runs on the project's own thread, after the
    /// model is up to date.
    pub(super) fn hear(&self) {
        for heard in terminal::collect(self.root.as_path()) {
            let mut state = self.state();
            match heard.what {
                What::Asked(asked) => {
                    let before = state.files.clone();
                    let run = wire::Run {
                        id: heard.session.clone(),
                        agent: "Claude Code in a terminal".to_owned(),
                        quote: None,
                        at: Moment::now().0,
                        status: None,
                        doing: None,
                        said: None,
                        trouble: None,
                    };
                    (self.listener)(Event::Run(run.clone()));
                    let session = Session {
                        asked,
                        at: Moment::now(),
                        before,
                        run,
                    };
                    let earlier = state.sessions.insert(heard.session, session);
                    drop(state);
                    // It was interrupted: only a finished turn says that it ended.
                    if let Some(earlier) = earlier {
                        self.end_session(earlier, Status::Stopped);
                    }
                }
                What::Did(sign) => {
                    if let Some(session) = state.sessions.get_mut(&heard.session) {
                        follow(&mut session.run, sign, self.root.as_path());
                        (self.listener)(Event::Run(session.run.clone()));
                    }
                }
                What::Finished => {
                    let session = state.sessions.remove(&heard.session);
                    drop(state);
                    if let Some(session) = session {
                        self.end_session(session, Status::Done);
                    }
                }
            }
        }
    }

    /// Words from a terminal are kept when something came of them, with what changed as
    /// their place. Mere conversation is not.
    fn end_session(&self, mut session: Session, status: Status) {
        let changes = self.since(&session.before);
        let places = self.places(&changes);
        if !places.is_empty() {
            let head = self.git.as_ref().and_then(crate::git::Git::head);
            let quote = words::Quote::new(&session.asked, places, head, Heard::Terminal);
            let kept = quote.and_then(|mut quote| {
                quote.at = session.at;
                words::keep(self.root.as_path(), &Record::Quote(quote))
            });
            match kept {
                Ok(id) => {
                    self.record(&id, "Claude Code".to_owned(), status, &changes);
                    session.run.quote = Some(id);
                }
                Err(error) => session.run.trouble = Some(error.to_string()),
            }
        }
        session.run.status = Some(status);
        session.run.doing = None;
        (self.listener)(Event::Run(session.run));
    }

    /// The parts that changed, or what contains them when there are many.
    fn places(&self, changes: &Changes) -> Vec<words::About> {
        let state = self.state();
        let known = |key: &str| state.drawn.nodes.values().find(|node| node.key == key);
        let mut keys: BTreeSet<String> = changes.now.keys().cloned().collect();
        for key in &changes.removed {
            let mut key = key.clone();
            while known(&key).is_none() {
                let at = key.rfind(['#', '/']).unwrap_or(0);
                key.truncate(at);
            }
            keys.insert(key);
        }
        if keys.len() > MOST_PLACES {
            keys = keys
                .iter()
                .map(|key| key.split('#').next().unwrap_or("").to_owned())
                .collect();
        }
        if keys.len() > MOST_PLACES {
            keys = BTreeSet::from([shared_folder(&keys)]);
        }
        // Words belong to the outermost of the parts they are about.
        let outer = |key: &&String| !keys.iter().any(|other| other != *key && holds(other, key));
        keys.iter()
            .filter(outer)
            .filter_map(|key| known(key))
            .map(|node| words::About {
                key: node.key.clone(),
                name: node.name.clone(),
                kind: node.kind,
            })
            .collect()
    }
}

/// Whether one part is the other or contains it.
fn holds(outer: &str, inner: &str) -> bool {
    let rest = inner.strip_prefix(outer);
    outer.is_empty()
        || rest.is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '#', '.']))
}

fn shared_folder(paths: &BTreeSet<String>) -> String {
    let mut shared = paths.first().cloned().unwrap_or_default();
    while !shared.is_empty()
        && !paths
            .iter()
            .all(|path| path.starts_with(&format!("{shared}/")))
    {
        shared.truncate(shared.rfind('/').unwrap_or(0));
    }
    shared
}

/// Leaves out whatever only changed because something in it did, and the parts of
/// anything entirely new.
fn tidy(mut changes: Changes) -> Changes {
    let holders = |key: &str| -> Vec<String> {
        let hash = key.find('#');
        let dots = key
            .char_indices()
            .filter(|(at, c)| *c == '#' || *c == '.' && hash.is_some_and(|hash| *at > hash));
        dots.map(|(at, _)| key[..at].to_owned()).collect()
    };
    let keys: BTreeSet<String> = changes.now.keys().cloned().collect();
    for key in &keys {
        for holder in holders(key) {
            match changes.now.get(&holder) {
                Some(Change::Added) => {
                    changes.now.remove(key);
                    break;
                }
                Some(Change::Modified) => {
                    changes.now.remove(&holder);
                }
                None => {}
            }
        }
    }
    for key in &changes.removed {
        for holder in holders(key) {
            if changes.now.get(&holder) == Some(&Change::Modified) {
                changes.now.remove(&holder);
            }
        }
    }
    changes
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn changes_are_named_closely_and_once() {
        let now = |list: &[(&str, Change)]| Changes {
            now: list.iter().map(|(k, c)| ((*k).to_owned(), *c)).collect(),
            removed: Vec::new(),
        };
        let all = now(&[
            ("a.ts", Change::Modified),
            ("a.ts#A", Change::Modified),
            ("a.ts#A.run", Change::Modified),
            ("a.ts#B", Change::Added),
            ("a.ts#B.go", Change::Added),
            ("new.ts", Change::Added),
            ("new.ts#x", Change::Added),
            ("text.ts", Change::Modified),
        ]);
        let expected = now(&[
            ("a.ts#A.run", Change::Modified),
            ("a.ts#B", Change::Added),
            ("new.ts", Change::Added),
            ("text.ts", Change::Modified),
        ]);
        assert_eq!(tidy(all), expected);
    }

    #[test]
    fn many_files_share_their_nearest_folder() {
        let of = |list: &[&str]| shared_folder(&list.iter().map(|s| (*s).to_owned()).collect());
        assert_eq!(of(&["src/a/b.ts", "src/a/c/d.ts"]), "src/a");
        assert_eq!(of(&["src/a.ts", "srv/b.ts"]), "");
    }
}
