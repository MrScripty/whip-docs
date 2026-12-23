//! Answers the interface. Tauri carries it in the product and a loopback bridge in
//! tests; both hand the same requests to the same place.

use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::project::{Listener, Project};
use crate::wire::{Refusal, RefusalCode, Reply, Request};

pub struct Service {
    listener: Listener,
    project: Mutex<Option<Arc<Project>>>,
}

impl Service {
    pub fn new(listener: Listener) -> Self {
        Self {
            listener,
            project: Mutex::new(None),
        }
    }

    /// Always answers. Reading arbitrary code can hit a defect in a grammar or in this
    /// program; the person is told, instead of being left waiting.
    pub fn handle(&self, request: Request) -> Result<Reply, Refusal> {
        catch_unwind(AssertUnwindSafe(|| self.answer(request))).unwrap_or_else(|_| {
            // What was half done is not to be trusted.
            self.close();
            Err(Refusal::new(
                RefusalCode::Failed,
                "Whip Docs hit a fault while reading this project.",
            ))
        })
    }

    fn answer(&self, request: Request) -> Result<Reply, Refusal> {
        match request {
            Request::Current {} => Ok(self
                .project()
                .as_ref()
                .map_or(Reply::Nothing, |p| Reply::Scene(Box::new(p.scene())))),
            Request::Open { path } => {
                let mut open = self.project();
                // The previous project must stop speaking before the next one starts.
                if let Some(before) = open.take() {
                    before.close();
                }
                let project = open.insert(Arc::new(Project::open(path, self.listener.clone())?));
                Ok(Reply::Scene(Box::new(project.scene())))
            }
            Request::Close {} => {
                self.close();
                Ok(Reply::Nothing)
            }
            Request::Inside { key } => self.with(|p| p.inside(&key).map(Reply::Trace)),
            Request::Near { keys } => self.with(|p| {
                p.near(&keys);
                Ok(Reply::Nothing)
            }),
            Request::Trace { place, way } => self.with(|p| p.trace(&place, way).map(Reply::Trace)),
            Request::Source { key } => self.with(|p| p.source(&key).map(Reply::Source)),
            Request::Timeline {} => self.with(|p| p.timeline().map(Reply::Timeline)),
            Request::At { commit } => self.with(|p| p.at(commit.as_deref()).map(Reply::Moved)),
            Request::Past { key } => self.with(|p| p.past(&key).map(Reply::Past)),
            Request::Words {} => self.with(|p| Ok(Reply::Words(p.words()))),
            Request::Say { about, text } => {
                self.with(|p| p.say(&about, &text).map(|_| Reply::Nothing))
            }
            Request::Agents {} => self.with(|p| Ok(Reply::Agents(p.agents()))),
            Request::Ask { about, text, agent } => {
                self.with(|p| p.ask(&about, &text, &agent).map(|_| Reply::Nothing))
            }
            Request::Stop {} => self.with(|p| {
                p.stop();
                Ok(Reply::Nothing)
            }),
            Request::Runs {} => self.with(|p| Ok(Reply::Runs(p.runs()))),
            Request::Listen { on } => self.with(|p| p.listen(on).map(|()| Reply::Nothing)),
        }
    }

    /// Stops watching. Everything that was running for the project ends here, even when
    /// another request still looks at it.
    pub fn close(&self) {
        if let Some(project) = self.project().take() {
            project.close();
        }
    }

    fn project(&self) -> MutexGuard<'_, Option<Arc<Project>>> {
        self.project.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with(
        &self,
        work: impl FnOnce(&Project) -> Result<Reply, Refusal>,
    ) -> Result<Reply, Refusal> {
        // Long work on one request must not hold up the others.
        let project = self.project().clone();
        match project {
            Some(project) => work(&project),
            None => Err(Refusal::new(
                RefusalCode::NothingOpen,
                "Open a project first.",
            )),
        }
    }
}
