//! The project as it was. Reads commits through Git and the files they hold through the
//! same reader as the present, so both look alike.

use std::collections::HashMap;
use std::sync::Arc;

use crate::git::{Commit, Git, GitError};
use crate::model::{in_parallel, FileRecord};
use crate::syntax::Dialect;
use crate::wire::Change;

/// How far back the timeline reaches.
pub const MAX_COMMITS: usize = 3_000;
/// Versions of one file that are read to tell the past of a part.
const MAX_VERSIONS: usize = 80;
const MAX_REMEMBERED: usize = 60_000;

pub struct History {
    git: Git,
    head: Option<String>,
    /// Newest first.
    commits: Vec<Commit>,
    positions: HashMap<String, usize>,
    /// By content and path: the path decides how the content is read.
    records: HashMap<(String, String), Arc<FileRecord>>,
}

impl History {
    pub fn new(git: Git) -> Self {
        Self {
            git,
            head: None,
            commits: Vec::new(),
            positions: HashMap::new(),
            records: HashMap::new(),
        }
    }

    /// Commits, newest first. Read again only when the project moved to another one.
    pub fn commits(&mut self) -> Result<&[Commit], GitError> {
        let head = self.git.head();
        if head != self.head {
            self.commits = match head {
                Some(_) => self.git.log(MAX_COMMITS)?,
                None => Vec::new(),
            };
            self.positions = (0..)
                .zip(&self.commits)
                .map(|(at, commit)| (commit.id.clone(), at))
                .collect();
            self.head = head;
        }
        Ok(&self.commits)
    }

    pub fn commit(&mut self, id: &str) -> Option<&Commit> {
        self.commits().ok()?;
        self.commits.get(*self.positions.get(id)?)
    }

    /// Versions that are already read need not be read again.
    pub fn remember(&mut self, blob: &str, record: Arc<FileRecord>) {
        if self.records.len() >= MAX_REMEMBERED {
            self.records.clear();
        }
        let key = (blob.to_owned(), record.path.clone());
        self.records.insert(key, record);
    }

    /// The given versions, by path and content. Unreadable ones are left out.
    pub fn versions(
        &mut self,
        wanted: &[(String, String)],
        dialect: impl Fn(&str) -> Dialect + Sync,
    ) -> Result<HashMap<(String, String), Arc<FileRecord>>, GitError> {
        let known = |records: &HashMap<_, _>, path: &String, blob: &String| {
            records.contains_key(&(blob.clone(), path.clone()))
        };
        let missing: Vec<&(String, String)> = wanted
            .iter()
            .filter(|(path, blob)| !known(&self.records, path, blob))
            .collect();
        let mut ids: Vec<String> = missing.iter().map(|(_, blob)| blob.clone()).collect();
        ids.sort_unstable();
        ids.dedup();
        let texts = self.git.blobs(&ids)?;
        let read = in_parallel(missing.len(), |ix| {
            let (path, blob) = missing[ix];
            let text = texts.get(blob)?;
            Some((blob, Arc::new(FileRecord::read(path, text, dialect(path)))))
        });
        for (blob, record) in read.into_iter().flatten() {
            self.remember(blob, record);
        }
        Ok(wanted
            .iter()
            .filter_map(|(path, blob)| {
                let record = self.records.get(&(blob.clone(), path.clone()))?;
                Some(((path.clone(), blob.clone()), record.clone()))
            })
            .collect())
    }

    /// Where a file from an earlier time is now, following renames.
    pub fn renamed(&mut self, path: &str, since: i64) -> String {
        let mut path = path.to_owned();
        for commit in self.commits().unwrap_or_default().iter().rev() {
            // Commit times have whole seconds.
            if commit.at + 999 < since {
                continue;
            }
            let moved = commit
                .touches
                .iter()
                .find(|touch| touch.was.as_deref() == Some(path.as_str()));
            if let Some(touch) = moved {
                path.clone_from(&touch.path);
            }
        }
        path
    }

    /// Commits that changed a part, newest first, and whether older ones were left out.
    pub fn past(
        &mut self,
        key: &str,
        folder: bool,
        dialect: impl Fn(&str) -> Dialect + Sync,
    ) -> Result<(Vec<(String, Change)>, bool), GitError> {
        self.commits()?;
        if folder {
            let inside = |path: &str| {
                key.is_empty() || path.strip_prefix(key).is_some_and(|r| r.starts_with('/'))
            };
            let touching = |commit: &&Commit| commit.touches.iter().any(|t| inside(&t.path));
            let found = self.commits.iter().filter(touching);
            return Ok((
                found.map(|c| (c.id.clone(), Change::Modified)).collect(),
                self.commits.len() == MAX_COMMITS,
            ));
        }
        let (file, part) = key
            .split_once('#')
            .map_or((key, None), |(f, p)| (f, Some(p)));
        let mut path = file.to_owned();
        let mut touched = Vec::new();
        for commit in &self.commits {
            let Some(touch) = commit.touches.iter().find(|t| t.path == path) else {
                continue;
            };
            let before = touch.was.clone().unwrap_or_else(|| path.clone());
            touched.push((commit.id.clone(), before.clone(), path, touch.clone()));
            path = before;
        }
        let Some(part) = part else {
            let told = |touch: &crate::git::Touch| match touch.old {
                None => Change::Added,
                Some(_) => Change::Modified,
            };
            let all = touched.iter().map(|(id, _, _, t)| (id.clone(), told(t)));
            return Ok((all.collect(), false));
        };
        let more = touched.len() > MAX_VERSIONS;
        touched.truncate(MAX_VERSIONS);
        let mut wanted = Vec::new();
        for (_, before, after, touch) in &touched {
            wanted.extend(touch.old.iter().map(|blob| (before.clone(), blob.clone())));
            wanted.extend(touch.new.iter().map(|blob| (after.clone(), blob.clone())));
        }
        let versions = self.versions(&wanted, dialect)?;
        let digest = |path: &String, blob: &Option<String>| {
            let record = versions.get(&(path.clone(), blob.clone()?))?;
            let symbol = record.symbols.iter().find(|s| s.key == part)?;
            Some(symbol.digest)
        };
        let changes = touched.iter().filter_map(|(id, before, after, touch)| {
            match (digest(before, &touch.old), digest(after, &touch.new)) {
                (None, Some(_)) => Some((id.clone(), Change::Added)),
                (Some(old), Some(new)) if old != new => Some((id.clone(), Change::Modified)),
                _ => None,
            }
        });
        Ok((changes.collect(), more))
    }
}
