//! Reads a project into parts and relations and keeps them current. Runs without a
//! desktop; `main.rs` and `bridge/main.rs` give it a window.
pub mod agent;
pub mod flow;
pub mod git;
pub mod history;
pub mod model;
pub mod process;
pub mod project;
pub mod service;
pub mod source;
pub mod syntax;
pub mod wire;
pub mod words;
