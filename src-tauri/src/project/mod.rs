//! One open project: read once, then kept in step with its files.

mod scan;
mod scene;
mod work;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{self, RecvTimeoutError};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use notify::{RecursiveMode, Watcher};

use crate::agent::{terminal, Run};
use crate::git::{Git, EVERYTHING};
use crate::history::{History, MAX_COMMITS};
use crate::model::{in_parallel, End, FileRecord, Manifests, Model, Unread};
use crate::source::{read_bounded_source, ValidatedRepoPath};
use crate::syntax::Dialect;
use crate::wire::{self, Event, Refusal, RefusalCode, Scene};
use crate::words::{self, Kept, Quote, Record, WordsError};
use scene::{compare, Changes, Drawn, Numbers};
use work::Session;

/// Receives everything the project has to say. Called from its own thread.
pub type Listener = Arc<dyn Fn(Event) + Send + Sync>;

/// Editors and agents write in bursts; one patch per burst is enough.
const SETTLE: Duration = Duration::from_millis(90);
/// With more edited paths than this, git is asked about all files instead.
const MOST_ASKED: usize = 100;
const LONGEST_WAIT: Duration = Duration::from_millis(600);
const MAX_SOURCE_LINES: usize = 400;
/// Files whose parts are known from the start. Others are shown, and read when it matters.
const MAX_READ: usize = 12_000;
/// Larger files are generated far more often than written.
const MAX_BYTES: u64 = 1024 * 1024;

type Files = BTreeMap<String, Arc<FileRecord>>;

struct State {
    files: Files,
    manifests: Manifests,
    model: Arc<Model>,
    numbers: Numbers,
    drawn: Drawn,
    truncated: bool,
    /// Files as the last commit has them, for those that differ from it.
    committed: Committed,
    head: Option<String>,
    /// Set while an earlier moment is shown.
    view: Option<View>,
    kept: Kept,
    told: wire::Words,
    /// The agent that was started here, while it works.
    run: Option<wire::Run>,
    /// Turns under way in terminals, by session.
    sessions: BTreeMap<String, Session>,
}

/// What the last commit holds of files that differ from it; `None` for new ones.
type Committed = HashMap<String, Option<Arc<FileRecord>>>;

/// The project at a commit.
struct View {
    model: Arc<Model>,
    drawn: Drawn,
    /// Content of each file at that commit.
    blobs: HashMap<String, String>,
}

struct Shared {
    root: ValidatedRepoPath,
    /// How many files are read without being asked for.
    most: usize,
    name: String,
    git: Option<Git>,
    history: Mutex<Option<History>>,
    state: Mutex<State>,
    listener: Listener,
}

enum Signal {
    Changed(BTreeSet<String>),
    Lost(String),
    /// Read everything again, then answer.
    Settle(mpsc::Sender<()>),
    Stop,
}

pub struct Project {
    shared: Arc<Shared>,
    signals: mpsc::Sender<Signal>,
    worker: Mutex<Option<JoinHandle<()>>>,
    run: Mutex<Option<Run>>,
}

impl Project {
    pub fn open(path: impl AsRef<Path>, listener: Listener) -> Result<Self, Refusal> {
        Self::reading(MAX_READ, path, listener)
    }

    fn reading(most: usize, path: impl AsRef<Path>, listener: Listener) -> Result<Self, Refusal> {
        let root = ValidatedRepoPath::parse_existing_source_root(path)
            .map_err(|error| Refusal::new(RefusalCode::Invalid, error.to_string()))?;
        let name = root.as_path().file_name().map_or_else(
            || "project".to_owned(),
            |n| n.to_string_lossy().into_owned(),
        );
        let git = Git::open(root.as_path()).ok();
        let shared = Arc::new(Shared {
            history: Mutex::new(git.clone().map(History::new)),
            git,
            state: Mutex::new(State {
                files: Files::new(),
                manifests: Manifests::default(),
                model: Arc::default(),
                numbers: Numbers::default(),
                drawn: Drawn::default(),
                truncated: false,
                committed: Committed::new(),
                head: None,
                view: None,
                kept: Kept::default(),
                told: wire::Words::default(),
                run: None,
                sessions: BTreeMap::new(),
            }),
            root,
            most,
            name,
            listener,
        });
        let (signals, inbox) = mpsc::channel();
        // Watching starts before reading, so that no edit falls between the two.
        let found = scan::scan(&shared.root);
        let watch = Watch::new(&shared, signals.clone(), &found.folders);
        shared.load(found);
        let worker = {
            let shared = shared.clone();
            std::thread::Builder::new()
                .name("project".to_owned())
                .spawn(move || shared.keep_in_step(&inbox, watch))
                .map_err(|error| Refusal::new(RefusalCode::Failed, error.to_string()))?
        };
        Ok(Self {
            shared,
            signals,
            worker: Mutex::new(Some(worker)),
            run: Mutex::new(None),
        })
    }

    pub fn root(&self) -> &Path {
        self.shared.root.as_path()
    }

    pub fn scene(&self) -> Scene {
        let mut state = self.shared.state();
        // Whoever asks for the scene starts at the present.
        state.view = None;
        let root = self.root().to_string_lossy();
        state
            .drawn
            .scene(&self.shared.name, &root, None, state.truncated)
    }

    pub fn inside(&self, key: &str) -> Result<wire::Trace, Refusal> {
        let model = self.shared.shown();
        let end = model.end(key).ok_or_else(gone)?;
        Ok(told(&model, model.inside(end)))
    }

    /// Reads files that were left for later. What is in them arrives as a patch.
    pub fn near(&self, keys: &[String]) {
        let state = self.shared.state();
        let left = |key: &&String| {
            let file = state.files.get(*key);
            file.is_some_and(|file| file.unread == Some(Unread::Later))
        };
        let wanted: BTreeSet<String> = keys.iter().filter(left).cloned().collect();
        if !wanted.is_empty() {
            // Fails only while the project closes.
            let _ = self.signals.send(Signal::Changed(wanted));
        }
    }

    pub fn trace(&self, place: &wire::Place, way: wire::Way) -> Result<wire::Trace, Refusal> {
        let model = self.shared.shown();
        let place = place_in(&model, place).ok_or_else(gone)?;
        let way = match way {
            wire::Way::Origin => crate::model::Way::Origin,
            wire::Way::Use => crate::model::Way::Use,
        };
        let trace = model.trace(place, way).ok_or_else(gone)?;
        Ok(told(&model, trace))
    }

    pub fn source(&self, key: &str) -> Result<wire::Source, Refusal> {
        let model = self.shared.shown();
        let (file, line, end_line) = match model.end(key).ok_or_else(gone)? {
            End::File(ix) => (ix, 1, model.files[ix as usize].lines),
            End::Symbol(at) => {
                let (file, symbol) = model.part(at);
                (file, symbol.line, symbol.end_line)
            }
        };
        let path = model.files[file as usize].path.clone();
        let text = self.shared.text(&path)?;
        let known = model.files[file as usize].unread.is_none();
        let wanted = if known {
            (end_line + 1).saturating_sub(line) as usize
        } else {
            text.lines().count()
        };
        let lines: Vec<&str> = text
            .lines()
            .skip(line as usize - 1)
            .take(wanted.min(MAX_SOURCE_LINES))
            .collect();
        Ok(wire::Source {
            path,
            line,
            text: lines.join("\n"),
            truncated: wanted > MAX_SOURCE_LINES,
        })
    }
}

impl Project {
    pub fn timeline(&self) -> Result<wire::Timeline, Refusal> {
        let mut history = self.shared.history();
        let Some(history) = history.as_mut() else {
            return Ok(wire::Timeline {
                moments: Vec::new(),
                truncated: false,
            });
        };
        let commits = history.commits().map_err(unavailable)?;
        Ok(wire::Timeline {
            truncated: commits.len() == MAX_COMMITS,
            moments: commits
                .iter()
                .map(|commit| wire::Moment {
                    commit: commit.id.clone(),
                    at: commit.at,
                    subject: commit.subject.clone(),
                    files: commit.touches.len() as u32,
                })
                .collect(),
        })
    }

    /// Shows the project at a commit, or the present, and says what differs from what
    /// was shown before.
    pub fn at(&self, commit: Option<&str>) -> Result<wire::Patch, Refusal> {
        let view = match commit {
            Some(commit) => Some(self.shared.view(commit)?),
            None => None,
        };
        let mut state = self.shared.state();
        let before = state.view.as_ref().map_or(&state.drawn, |v| &v.drawn);
        let after = view.as_ref().map_or(&state.drawn, |v| &v.drawn);
        let patch = before.patch(after, Vec::new()).unwrap_or_default();
        state.view = view;
        Ok(patch)
    }

    pub fn past(&self, key: &str) -> Result<wire::Past, Refusal> {
        let folder = {
            let state = self.shared.state();
            let drawn = state.view.as_ref().map_or(&state.drawn, |v| &v.drawn);
            let node = drawn.nodes.values().find(|node| node.key == key);
            node.ok_or_else(gone)?.kind == crate::model::Kind::Directory
        };
        let dialect = self.shared.dialects();
        let mut history = self.shared.history();
        let Some(history) = history.as_mut() else {
            return Ok(wire::Past {
                changes: Vec::new(),
                truncated: false,
            });
        };
        let (changes, truncated) = history.past(key, folder, dialect).map_err(unavailable)?;
        Ok(wire::Past {
            changes: changes
                .into_iter()
                .map(|(commit, change)| wire::PastChange { commit, change })
                .collect(),
            truncated,
        })
    }

    pub fn words(&self) -> wire::Words {
        self.shared.state().told.clone()
    }

    /// Keeps what a person said, and returns the name of the record.
    pub fn say(&self, about: &[String], text: &str) -> Result<String, Refusal> {
        self.shared.say(about, text, words::Heard::Here)
    }

    fn run(&self) -> MutexGuard<'_, Option<Run>> {
        self.run.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Ends the agent first, because its end is still written down. Nothing reads or
    /// writes the project afterwards.
    pub fn close(&self) {
        self.stop();
        let _ = self.signals.send(Signal::Stop);
        let worker = self
            .worker
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        if let Some(worker) = worker {
            let _ = worker.join();
        }
    }
}

fn unavailable(error: crate::git::GitError) -> Refusal {
    Refusal::new(RefusalCode::Unavailable, error.to_string())
}

impl Drop for Project {
    fn drop(&mut self) {
        self.close();
    }
}

fn gone() -> Refusal {
    Refusal::new(RefusalCode::Gone, "This part is no longer in the project.")
}

/// Watches the project's own folders one by one. A recursive watch would also cover
/// dependencies and build output, which can be a hundred times larger.
struct Watch {
    watcher: Option<notify::RecommendedWatcher>,
    folders: BTreeSet<String>,
}

impl Watch {
    fn new(shared: &Arc<Shared>, signals: mpsc::Sender<Signal>, folders: &[String]) -> Self {
        let root = shared.root.as_path().to_owned();
        let git = shared.git.as_ref().map(|git| git.folder.clone());
        let handler = move |event: notify::Result<notify::Event>| {
            let signal = match event {
                Ok(event) if event.kind.is_access() => return,
                Ok(event) => {
                    let paths: BTreeSet<String> = event
                        .paths
                        .iter()
                        .filter_map(|path| match &git {
                            Some(git) if path.starts_with(git) => {
                                // Only a moved HEAD matters; Git writes much more.
                                path.ends_with("logs/HEAD").then(|| HEAD_MOVED.to_owned())
                            }
                            _ => scan::relative(&root, path),
                        })
                        .collect();
                    if paths.is_empty() {
                        return;
                    }
                    Signal::Changed(paths)
                }
                Err(error) => Signal::Lost(error.to_string()),
            };
            // The project may already be closing.
            let _ = signals.send(signal);
        };
        let mut watch = Self {
            watcher: notify::recommended_watcher(handler).ok(),
            folders: BTreeSet::new(),
        };
        let mut failed = watch.watcher.is_none();
        if let Some(watcher) = &mut watch.watcher {
            if let Some(git) = &shared.git {
                let _ = watcher.watch(&git.folder.join("logs"), RecursiveMode::NonRecursive);
            }
        }
        failed |= !watch.follow(shared.root.as_path(), folders);
        if failed {
            (shared.listener)(Event::Unwatched {
                message: "Changes to this folder cannot be followed. Reopen it to refresh."
                    .to_owned(),
            });
        }
        watch
    }

    /// Adds new folders and forgets removed ones. False when some cannot be watched.
    fn follow(&mut self, root: &Path, folders: &[String]) -> bool {
        let wanted: BTreeSet<String> = folders.iter().cloned().collect();
        let Some(watcher) = &mut self.watcher else {
            return false;
        };
        let mut all = true;
        for folder in wanted.difference(&self.folders) {
            all &= watcher
                .watch(&root.join(folder), RecursiveMode::NonRecursive)
                .is_ok();
        }
        for folder in self.folders.difference(&wanted) {
            let _ = watcher.unwatch(&root.join(folder));
        }
        self.folders = wanted;
        all
    }
}

const HEAD_MOVED: &str = ".git/HEAD";

impl Shared {
    fn state(&self) -> MutexGuard<'_, State> {
        // Every change to the state is a whole replacement, so it is never half done.
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Taken before the state whenever both are needed.
    fn history(&self) -> MutexGuard<'_, Option<History>> {
        self.history.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The model of the moment that is shown.
    fn shown(&self) -> Arc<Model> {
        let state = self.state();
        state
            .view
            .as_ref()
            .map_or(&state.model, |view| &view.model)
            .clone()
    }

    fn text(&self, path: &str) -> Result<String, Refusal> {
        let blob = {
            let state = self.state();
            state
                .view
                .as_ref()
                .map(|view| view.blobs.get(path).cloned())
        };
        match (blob, &self.git) {
            (Some(blob), Some(git)) => {
                let blob = blob.ok_or_else(gone)?;
                let mut texts = git
                    .blobs(std::slice::from_ref(&blob))
                    .map_err(unavailable)?;
                texts.remove(&blob).ok_or_else(gone)
            }
            _ => read_bounded_source(&self.root, path)
                .map_err(|error| Refusal::new(RefusalCode::Gone, error)),
        }
    }

    /// Builds the project as a commit has it, marked with what that commit changed.
    fn view(&self, id: &str) -> Result<View, Refusal> {
        let git = self.git.as_ref().ok_or_else(gone)?;
        let dialect = self.dialects();
        let mut history = self.history();
        let history = history.as_mut().ok_or_else(gone)?;
        let commit = history.commit(id).ok_or_else(gone)?.clone();
        self.lend(git, history);
        let tree: Vec<(String, String)> = git
            .tree(id)
            .map_err(unavailable)?
            .into_iter()
            .filter(|(path, _)| scan::reads(path))
            .take(scan::MAX_FILES)
            .collect();
        // What is closed today stays closed, except where this commit changed it.
        let changed: BTreeSet<&str> = commit.touches.iter().map(|t| t.path.as_str()).collect();
        let today: HashMap<String, Arc<FileRecord>> = {
            let state = self.state();
            let left = state.files.iter().filter(|(_, file)| file.unread.is_some());
            left.map(|(path, file)| (path.clone(), file.clone()))
                .collect()
        };
        let (mut open, mut left): (Vec<_>, Vec<_>) = tree.iter().cloned().partition(|(path, _)| {
            let today = today.get(path).and_then(|file| file.unread);
            today.is_none() || today == Some(Unread::Later) && changed.contains(path.as_str())
        });
        open.sort_by_key(|(path, _)| !changed.contains(path.as_str()));
        left.extend(open.split_off(open.len().min(self.most.max(changed.len()))));
        let versions = history.versions(&open, &dialect).map_err(unavailable)?;
        let closed = left.iter().map(|(path, blob)| {
            today.get(path).cloned().unwrap_or_else(|| {
                let file = FileRecord::unread(path, dialect(path), Unread::Later, 0, blob);
                Arc::new(file)
            })
        });
        let mut files: Vec<Arc<FileRecord>> = open
            .iter()
            .filter_map(|entry| versions.get(entry).cloned())
            .chain(closed)
            .collect();
        files.sort_by(|a, b| a.path.cmp(&b.path));

        let touches: Vec<_> = commit
            .touches
            .iter()
            .filter(|touch| scan::reads(&touch.path))
            .collect();
        // A renamed file is compared with itself under its earlier name.
        let earlier: Vec<(String, String)> = touches
            .iter()
            .filter_map(|touch| Some((touch.path.clone(), touch.old.clone()?)))
            .collect();
        let earlier = history.versions(&earlier, &dialect).map_err(unavailable)?;
        let changes = compare(touches.iter().filter_map(|touch| {
            let version = |blob: &Option<String>, from: &'_ HashMap<_, _>| {
                from.get(&(touch.path.clone(), blob.clone()?)).cloned()
            };
            let old: Option<Arc<FileRecord>> = version(&touch.old, &earlier);
            let new: Option<Arc<FileRecord>> = version(&touch.new, &versions);
            (old.is_some() || new.is_some()).then_some((touch.path.as_str(), old, new))
        }));
        let mut state = self.state();
        let manifests = state.manifests.clone();
        let model = Arc::new(Model::build(files, manifests));
        let drawn = Drawn::new(&self.name, &model, &changes, &mut state.numbers);
        Ok(View {
            model,
            drawn,
            blobs: tree.into_iter().collect(),
        })
    }

    /// Most files of the past are the files of the present; those are already read.
    fn lend(&self, git: &Git, history: &mut History) {
        let state = self.state();
        let Some(tree) = state.head.as_deref().and_then(|head| git.tree(head).ok()) else {
            return;
        };
        for (path, blob) in tree {
            if let Some(record) = state.files.get(&path) {
                if record.unread.is_none() && !state.committed.contains_key(&path) {
                    history.remember(&blob, record.clone());
                }
            }
        }
    }

    fn say(&self, about: &[String], text: &str, heard: words::Heard) -> Result<String, Refusal> {
        let about: Vec<words::About> = {
            let state = self.state();
            let drawn = state.view.as_ref().map_or(&state.drawn, |v| &v.drawn);
            let part = |key: &String| {
                let node = drawn.nodes.values().find(|node| node.key == *key)?;
                Some(words::About {
                    key: node.key.clone(),
                    name: node.name.clone(),
                    kind: node.kind,
                })
            };
            about
                .iter()
                .map(|key| part(key).ok_or_else(gone))
                .collect::<Result<_, _>>()?
        };
        let head = self.git.as_ref().and_then(Git::head);
        let refused = |error: WordsError| {
            let code = match error {
                WordsError::Unwritable(_) => RefusalCode::Failed,
                _ => RefusalCode::Invalid,
            };
            Refusal::new(code, error.to_string())
        };
        let quote = Quote::new(text, about, head, heard).map_err(refused)?;
        let id = words::keep(self.root.as_path(), &Record::Quote(quote)).map_err(refused)?;
        self.recall_words();
        Ok(id)
    }

    fn recall_words(&self) {
        let kept = words::read(self.root.as_path());
        self.state().kept = kept;
        self.tell_words();
    }

    /// Words follow their parts: tells them again when either has changed.
    fn tell_words(&self) {
        let (kept, keys): (Kept, BTreeSet<String>) = {
            let state = self.state();
            if state.kept == Kept::default() && state.told == wire::Words::default() {
                return;
            }
            let keys = state.drawn.nodes.values().map(|node| node.key.clone());
            (state.kept.clone(), keys.collect())
        };
        let now = |key: &str, at: words::Moment| -> String {
            if keys.contains(key) {
                return key.to_owned();
            }
            let (path, part) = key.split_at(key.find('#').unwrap_or(key.len()));
            let mut key = match self.history().as_mut() {
                Some(history) => history.renamed(path, at.0) + part,
                None => key.to_owned(),
            };
            while !keys.contains(&key) {
                let hash = key.find('#').unwrap_or(0);
                let cut = key.rfind('.').filter(|at| hash > 0 && *at > hash);
                let cut = cut.or(key.find('#')).or(key.rfind('/'));
                key.truncate(cut.unwrap_or(0));
            }
            key
        };
        let told = wire::Words {
            quotes: kept
                .quotes
                .into_iter()
                .map(|(id, quote)| wire::Quote {
                    about: quote
                        .about
                        .into_iter()
                        .map(|about| wire::About {
                            now: now(&about.key, quote.at),
                            key: about.key,
                            name: about.name,
                            kind: about.kind,
                        })
                        .collect(),
                    outcomes: kept
                        .outcomes
                        .iter()
                        .filter(|outcome| outcome.quote == id)
                        .map(|outcome| wire::Outcome {
                            at: outcome.at.0,
                            agent: outcome.agent.clone(),
                            status: outcome.status,
                            changed: outcome.changed.clone(),
                            removed: outcome.removed.clone(),
                        })
                        .collect(),
                    id,
                    at: quote.at.0,
                    text: quote.text,
                    heard: quote.heard,
                })
                .collect(),
            unread: kept.unread,
        };
        let mut state = self.state();
        if state.told != told {
            state.told = told.clone();
            (self.listener)(Event::Words(told));
        }
    }

    fn read(&self, path: &str, dialect: Dialect) -> Option<Arc<FileRecord>> {
        let bytes = self.about(path)?.len();
        let text = (bytes <= MAX_BYTES).then(|| read_bounded_source(&self.root, path).ok());
        match text.flatten() {
            Some(text) => Some(Arc::new(FileRecord::read(path, &text, dialect))),
            None => self.closed(path, dialect, Unread::Never),
        }
    }

    /// A file as it is seen without reading it. `None` when it is gone.
    fn closed(&self, path: &str, dialect: Dialect, why: Unread) -> Option<Arc<FileRecord>> {
        let about = self.about(path)?;
        let stamp = format!("{:?}", about.modified().ok());
        let record = FileRecord::unread(path, dialect, why, about.len(), &stamp);
        Some(Arc::new(record))
    }

    fn about(&self, path: &str) -> Option<std::fs::Metadata> {
        let about = self.root.as_path().join(path).symlink_metadata().ok()?;
        about.is_file().then_some(about)
    }

    fn load(&self, found: scan::Scan) {
        let header = scan::header_dialect(found.files.iter().map(|(_, dialect)| *dialect));
        let mut files = found.files;
        // With more files than are read, those somebody works on come first.
        let unclean = (files.len() > self.most).then(|| self.unclean(&[EVERYTHING]));
        if let Some(unclean) = &unclean {
            let unclean: HashSet<&String> = unclean.iter().collect();
            files.sort_by_key(|(path, _)| !unclean.contains(path));
        }
        let total = files.len().min(self.most) as u32;
        let done = AtomicU32::new(0);
        let (read, committed) = std::thread::scope(|scope| {
            let committed = scope.spawn(|| {
                let everything = &[EVERYTHING];
                let head = self.git.as_ref().and_then(Git::head);
                let unclean = unclean.unwrap_or_else(|| self.unclean(everything));
                let committed =
                    self.committed(head.as_deref(), everything, unclean, routes(header));
                (head, committed)
            });
            let read = in_parallel(files.len(), |ix| {
                let (path, dialect) = &files[ix];
                if ix >= self.most {
                    return self.closed(path, *dialect, Unread::Later);
                }
                let record = self.read(path, *dialect);
                let now = done.fetch_add(1, Ordering::Relaxed) + 1;
                if now % 64 == 0 || now == total {
                    (self.listener)(Event::Reading { done: now, total });
                }
                record
            });
            (read, committed.join().expect("git is asked safely"))
        });
        let files: Files = read
            .into_iter()
            .flatten()
            .map(|record| (record.path.clone(), record))
            .collect();
        let model = Arc::new(Model::build(
            files.values().cloned().collect(),
            found.manifests.clone(),
        ));
        {
            let mut state = self.state();
            state.files = files;
            state.manifests = found.manifests;
            state.truncated = found.truncated;
            state.model = model;
            (state.head, state.committed) = committed;
        }
        self.draw(&BTreeSet::new());
        self.recall_words();
    }

    /// Files at or below the given paths that differ from the last commit.
    fn unclean(&self, among: &[&str]) -> Vec<String> {
        let git = self.git.as_ref();
        git.and_then(|git| git.unclean(among).ok())
            .unwrap_or_default()
    }

    /// What a commit holds of files that differ from it.
    fn committed(
        &self,
        head: Option<&str>,
        among: &[&str],
        unclean: Vec<String>,
        dialect_of: impl Fn(&str) -> Dialect + Sync,
    ) -> Committed {
        let Some(git) = &self.git else {
            return Committed::new();
        };
        let tree: HashMap<String, String> = head
            .and_then(|head| git.tree_of(head, among).ok())
            .unwrap_or_default()
            .into_iter()
            .collect();
        let wanted: Vec<(String, Option<&String>)> = unclean
            .into_iter()
            .filter(|path| scan::reads(path))
            .map(|path| {
                let id = tree.get(&path);
                (path, id)
            })
            .collect();
        let ids: Vec<String> = wanted.iter().filter_map(|(_, id)| id.cloned()).collect();
        let texts = git.blobs(&ids).unwrap_or_default();
        let records = in_parallel(wanted.len(), |ix| {
            let (path, id) = &wanted[ix];
            let text = texts.get(id.as_ref()?.as_str())?;
            Some(Arc::new(FileRecord::read(path, text, dialect_of(path))))
        });
        let paths = wanted.into_iter().map(|(path, _)| path);
        paths.zip(records).collect()
    }

    /// Asks again what differs from the last commit. While that commit stays the last,
    /// only `edited` paths can have come to differ or stopped differing.
    fn recall_commit(&self, edited: Option<&BTreeSet<String>>) {
        let head = self.git.as_ref().and_then(Git::head);
        let mut kept = None;
        if let Some(edited) = edited.filter(|edited| edited.len() <= MOST_ASKED) {
            let state = self.state();
            if state.head == head {
                let below = |path: &str| {
                    let mut around = path.match_indices('/').map(|(end, _)| &path[..end]);
                    edited.contains(path) || around.any(|folder| edited.contains(folder))
                };
                let mut committed = state.committed.clone();
                committed.retain(|path, _| !below(path));
                kept = Some((committed, edited.iter().map(String::as_str).collect()));
            }
        }
        let (mut committed, among) = kept.unwrap_or((Committed::new(), vec![EVERYTHING]));
        let unclean = self.unclean(&among);
        committed.extend(self.committed(head.as_deref(), &among, unclean, self.dialects()));
        let mut state = self.state();
        (state.head, state.committed) = (head, committed);
    }

    fn dialects(&self) -> impl Fn(&str) -> Dialect {
        routes(scan::header_dialect(
            self.state().files.values().map(|f| f.dialect),
        ))
    }

    /// Draws the current model and tells what changed since it was last drawn.
    fn draw(&self, edited: &BTreeSet<String>) {
        let mut state = self.state();
        let State {
            files,
            model,
            numbers,
            drawn,
            committed,
            view,
            ..
        } = &mut *state;
        let changes: Changes = compare(
            committed
                .iter()
                .map(|(path, old)| {
                    let now = files.get(path).cloned();
                    (path.as_str(), old.clone(), now)
                })
                .filter(|(_, old, now)| old.is_some() || now.is_some()),
        );
        let next = Drawn::new(&self.name, model, &changes, numbers);
        let first = drawn.nodes.is_empty();
        let touched = edited.iter().map(|key| numbers.of(key)).collect();
        let patch = drawn.patch(&next, touched);
        *drawn = next;
        // Sent while the state is held, so patches arrive in the order they apply.
        // Someone looking at the past gets it all at once on their return.
        if let Some(patch) = patch.filter(|_| !first && view.is_none()) {
            (self.listener)(Event::Patch(patch));
        }
    }

    fn keep_in_step(self: Arc<Self>, inbox: &mpsc::Receiver<Signal>, mut watch: Watch) {
        let listening = || terminal::installed(self.root.as_path());
        if listening() {
            let _ = terminal::listen(self.root.as_path());
            self.settle(&mut watch);
        }
        'open: loop {
            let signal = match inbox.recv_timeout(terminal::RENEW) {
                Ok(signal) => signal,
                Err(RecvTimeoutError::Timeout) => {
                    if listening() {
                        let _ = terminal::listen(self.root.as_path());
                    }
                    continue;
                }
                Err(RecvTimeoutError::Disconnected) => Signal::Stop,
            };
            let mut answers = Vec::new();
            let mut paths = match signal {
                Signal::Changed(paths) => paths,
                Signal::Settle(answer) => {
                    self.settle(&mut watch);
                    let _ = answer.send(());
                    continue;
                }
                Signal::Lost(message) => {
                    (self.listener)(Event::Unwatched { message });
                    continue;
                }
                Signal::Stop => break,
            };
            let started = Instant::now();
            while started.elapsed() < LONGEST_WAIT {
                match inbox.recv_timeout(SETTLE) {
                    Ok(Signal::Changed(more)) => paths.extend(more),
                    Ok(Signal::Lost(_)) => {}
                    Ok(Signal::Settle(answer)) => {
                        answers.push(answer);
                        break;
                    }
                    Ok(Signal::Stop) | Err(RecvTimeoutError::Disconnected) => break 'open,
                    Err(RecvTimeoutError::Timeout) => break,
                }
            }
            let heard = paths.iter().any(|path| path.starts_with(terminal::INBOX));
            // A turn is judged by what is on the disk, which the watcher may not have told yet.
            if answers.is_empty() && !heard {
                self.update(&paths, &mut watch, false);
            } else {
                self.settle(&mut watch);
            }
            if heard {
                self.hear();
            }
            for answer in answers {
                let _ = answer.send(());
            }
        }
        if listening() {
            terminal::leave(self.root.as_path());
        }
    }

    fn settle(&self, watch: &mut Watch) {
        let state = self.state();
        let read = state.files.iter().filter(|(_, file)| file.unread.is_none());
        let all = read.map(|(path, _)| path.clone()).collect();
        drop(state);
        self.update(&all, watch, true);
    }

    /// Reads the given files again, and looks for new ones when there is reason to.
    fn update(&self, paths: &BTreeSet<String>, watch: &mut Watch, look: bool) {
        let committed = paths.contains(HEAD_MOVED);
        let known = |path: &String| self.state().files.contains_key(path);
        // Anything that can change which files belong needs a fresh look at the folder.
        let rescan = look
            || paths.iter().any(|path| {
                scan::is_manifest(path)
                    || !known(path)
                        && (scan::reads(path) || self.root.as_path().join(path).is_dir())
                    || watch.folders.contains(path)
            });
        let (mut files, mut manifests, mut truncated) = {
            let state = self.state();
            (
                state.files.clone(),
                state.manifests.clone(),
                state.truncated,
            )
        };
        let mut wanted: Vec<(String, Dialect)> = Vec::new();
        if rescan {
            let found = scan::scan(&self.root);
            watch.follow(self.root.as_path(), &found.folders);
            files.retain(|path, _| {
                found
                    .files
                    .binary_search_by(|(other, _)| other.cmp(path))
                    .is_ok()
            });
            for (path, dialect) in found.files {
                if paths.contains(&path) || !files.contains_key(&path) {
                    wanted.push((path, dialect));
                }
            }
            manifests = found.manifests;
            truncated = found.truncated;
        } else {
            for path in paths {
                if let Some(record) = files.get(path) {
                    wanted.push((path.clone(), record.dialect));
                }
            }
        }
        // After new folders are watched, so that no words fall between.
        let live = |path: &str| path.starts_with(terminal::INBOX);
        if look
            || paths
                .iter()
                .any(|path| path.starts_with(".whip") && !live(path))
        {
            self.recall_words();
        }
        // Files that were asked for or edited come first; others only while there is room.
        wanted.sort_by_key(|(path, _)| !paths.contains(path));
        let asked = wanted.iter().filter(|(path, _)| paths.contains(path));
        let known = files.values().filter(|file| file.unread.is_none());
        let room = asked.count() + self.most.saturating_sub(known.count());
        let read = in_parallel(wanted.len(), |ix| {
            let (path, dialect) = &wanted[ix];
            if ix < room {
                self.read(path, *dialect)
            } else {
                self.closed(path, *dialect, Unread::Later)
            }
        });
        let mut edited = BTreeSet::new();
        let mut opened = false;
        for ((path, _), record) in wanted.iter().zip(read) {
            let Some(record) = record else {
                files.remove(path);
                continue;
            };
            let before = files.get(path);
            if before.is_some_and(|before| before.digest == record.digest) {
                continue;
            }
            // Reading a file for the first time does not change it.
            let left = before.filter(|before| before.unread.is_some());
            let now = left.and_then(|left| self.closed(path, left.dialect, Unread::Later));
            if left
                .zip(now)
                .is_some_and(|(left, now)| left.digest == now.digest)
            {
                opened = true;
                files.insert(path.clone(), record);
                continue;
            }
            edited.insert(path.clone());
            edited.extend(
                compare([(path.as_str(), before.cloned(), Some(record.clone()))])
                    .now
                    .into_keys(),
            );
            files.insert(path.clone(), record);
        }
        let same = {
            let state = self.state();
            edited.is_empty()
                && !opened
                && state.files.len() == files.len()
                && state.manifests == manifests
        };
        if !same {
            let model = Arc::new(Model::build(
                files.values().cloned().collect(),
                manifests.clone(),
            ));
            let mut state = self.state();
            state.files = files;
            state.manifests = manifests;
            state.truncated = truncated;
            state.model = model;
        }
        if !same || committed {
            // Ignore rules decide about files that nobody edited.
            let all = look || committed || paths.iter().any(|path| scan::is_manifest(path));
            self.recall_commit((!all).then_some(paths));
            self.draw(&edited);
            self.tell_words();
        }
        if committed {
            (self.listener)(Event::Committed);
        }
    }
}

/// The dialect of any path, in a project whose headers are written in `header`.
fn routes(header: Dialect) -> impl Fn(&str) -> Dialect {
    move |path| crate::syntax::route(path, None).unwrap_or(header)
}

fn place_in(model: &Model, place: &wire::Place) -> Option<crate::model::Place> {
    use crate::model::Place as P;
    let file = |path: &str| match model.end(path)? {
        End::File(ix) => Some(ix),
        End::Symbol(_) => None,
    };
    let symbol = |key: &str| match model.end(key)? {
        End::Symbol(at) => Some(at),
        End::File(_) => None,
    };
    Some(match place {
        wire::Place::Slot { file: path, index } => P::Slot(file(path)?, *index),
        wire::Place::Call { file: path, index } => P::Call(file(path)?, *index),
        wire::Place::Argument {
            file: path,
            call,
            position,
        } => P::Argument(file(path)?, *call, *position),
        wire::Place::Return { key } => P::Return(symbol(key)?),
        wire::Place::Memory { key } => P::Memory(symbol(key)?),
    })
}

fn told(model: &Model, trace: crate::model::Trace) -> wire::Trace {
    use crate::model::Place as P;
    let path = |ix: u32| model.files[ix as usize].path.clone();
    let steps = trace
        .steps
        .into_iter()
        .map(|step| wire::Step {
            place: match step.place {
                P::Slot(file, index) => wire::Place::Slot {
                    file: path(file),
                    index,
                },
                P::Call(file, index) => wire::Place::Call {
                    file: path(file),
                    index,
                },
                P::Argument(file, call, position) => wire::Place::Argument {
                    file: path(file),
                    call,
                    position,
                },
                P::Return(symbol) => wire::Place::Return {
                    key: model.key(End::Symbol(symbol)),
                },
                P::Memory(symbol) => wire::Place::Memory {
                    key: model.key(End::Symbol(symbol)),
                },
            },
            kind: step.kind,
            name: step.name,
            text: step.text,
            within: model.key(step.within),
            line: step.line,
            target: step.target.map(|end| model.key(end)),
            exact: step.exact,
            hops: step.hops,
        })
        .collect();
    wire::Trace {
        steps,
        links: trace.links,
        truncated: trace.truncated,
    }
}
