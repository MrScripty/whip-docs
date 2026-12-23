//! Answers the interface. Tauri carries it in the product and a loopback bridge in
//! tests; both hand the same requests to the same place.

use std::sync::{Mutex, MutexGuard, PoisonError};

use crate::project::{Listener, Project};
use crate::wire::{Refusal, RefusalCode, Reply, Request};

pub struct Service {
    listener: Listener,
    project: Mutex<Option<Project>>,
}

impl Service {
    pub fn new(listener: Listener) -> Self {
        Self {
            listener,
            project: Mutex::new(None),
        }
    }

    pub fn handle(&self, request: Request) -> Result<Reply, Refusal> {
        match request {
            Request::Current {} => Ok(self
                .project()
                .as_ref()
                .map_or(Reply::Nothing, |p| Reply::Scene(Box::new(p.scene())))),
            Request::Open { path } => {
                let mut open = self.project();
                // The previous project must stop speaking before the next one starts.
                *open = None;
                let project = open.insert(Project::open(path, self.listener.clone())?);
                Ok(Reply::Scene(Box::new(project.scene())))
            }
            Request::Close {} => {
                *self.project() = None;
                Ok(Reply::Nothing)
            }
            Request::Inside { key } => self.with(|p| p.inside(&key).map(Reply::Trace)),
            Request::Trace { place, way } => self.with(|p| p.trace(&place, way).map(Reply::Trace)),
            Request::Source { key } => self.with(|p| p.source(&key).map(Reply::Source)),
        }
    }

    fn project(&self) -> MutexGuard<'_, Option<Project>> {
        self.project.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn with(
        &self,
        work: impl FnOnce(&Project) -> Result<Reply, Refusal>,
    ) -> Result<Reply, Refusal> {
        match self.project().as_ref() {
            Some(project) => work(project),
            None => Err(Refusal::new(
                RefusalCode::NothingOpen,
                "Open a project first.",
            )),
        }
    }
}
