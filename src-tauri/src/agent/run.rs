//! One agent at work. The process, its children and the threads that read it belong to
//! the run and end with it.

use std::io::{BufRead, BufReader, Read, Write};
use std::path::Path;
use std::process::{Child, ChildStdout, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use super::{Agent, Sign};
use crate::process;
use crate::words::Status;

/// A line can hold a whole file.
const LONGEST_LINE: u64 = 32 << 20;
/// How long an agent gets to end by itself when it is stopped.
const PATIENCE: Duration = Duration::from_secs(3);
const GLANCE: Duration = Duration::from_millis(60);

pub struct Job {
    pub agent: Agent,
    pub task: String,
}

pub struct Run {
    leader: u32,
    stopped: Arc<AtomicBool>,
    over: Arc<AtomicBool>,
    thread: Mutex<Option<JoinHandle<()>>>,
}

impl Run {
    /// Starts the agent in `folder`. `heard` gets its signs in order; `ended` comes last.
    pub fn start(
        job: &Job,
        folder: &Path,
        mut heard: impl FnMut(Sign) + Send + 'static,
        ended: impl FnOnce(Status) + Send + 'static,
    ) -> std::io::Result<Self> {
        let (mut command, reads) = job.agent.command(&job.task);
        process::own_group(&mut command);
        let mut child = command
            .current_dir(folder)
            .stdin(if reads { Stdio::piped() } else { Stdio::null() })
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let leader = child.id();
        let stopped = Arc::new(AtomicBool::new(false));
        let over = Arc::new(AtomicBool::new(false));
        if let Some(mut stdin) = child.stdin.take() {
            let task = job.task.clone();
            // Ends when all is written or the agent is gone.
            std::thread::spawn(move || stdin.write_all(task.as_bytes()));
        }
        let agent = job.agent.clone();
        let flags = (stopped.clone(), over.clone());
        let thread = std::thread::Builder::new()
            .name("agent".to_owned())
            .spawn(move || {
                let (stopped, over) = flags;
                let trouble = Trouble::default();
                let clean = follow(&mut child, &trouble, |line| {
                    for sign in agent.read(line) {
                        if let Sign::Trouble(_) = sign {
                            trouble.told.store(true, Ordering::Relaxed);
                        }
                        heard(sign);
                    }
                });
                let status = if stopped.load(Ordering::Relaxed) {
                    Status::Stopped
                } else if clean {
                    Status::Done
                } else {
                    if !trouble.told.load(Ordering::Relaxed) {
                        heard(Sign::Trouble(trouble.last_words(&agent.name)));
                    }
                    Status::Failed
                };
                ended(status);
                over.store(true, Ordering::Release);
            })?;
        Ok(Self {
            leader,
            stopped,
            over,
            thread: Mutex::new(Some(thread)),
        })
    }

    /// Ends the agent and everything it started, and waits until it is gone.
    pub fn stop(&self) {
        let thread = self
            .thread
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take();
        let Some(thread) = thread else { return };
        if !self.is_over() {
            self.stopped.store(true, Ordering::Relaxed);
            process::end_group(self.leader, false);
            let asked = Instant::now();
            while !thread.is_finished() && asked.elapsed() < PATIENCE {
                std::thread::sleep(GLANCE);
            }
            if !thread.is_finished() {
                process::end_group(self.leader, true);
            }
        }
        let _ = thread.join();
    }

    pub fn is_over(&self) -> bool {
        self.over.load(Ordering::Acquire)
    }
}

impl Drop for Run {
    fn drop(&mut self) {
        self.stop();
    }
}

#[derive(Default)]
struct Trouble {
    told: AtomicBool,
    errors: Mutex<Vec<u8>>,
}

impl Trouble {
    /// The end of what the program wrote to its error output.
    fn last_words(&self, name: &str) -> String {
        let errors = self.errors.lock().unwrap_or_else(PoisonError::into_inner);
        let text = String::from_utf8_lossy(&errors);
        let last = text.lines().rev().find(|line| !line.trim().is_empty());
        last.map_or_else(
            || format!("{name} ended without saying why."),
            |line| line.trim().chars().take(300).collect(),
        )
    }
}

/// Reads until the agent has ended. True when it ended well.
fn follow(child: &mut Child, trouble: &Trouble, mut line: impl FnMut(&str)) -> bool {
    let leader = child.id();
    let (lines, inbox) = mpsc::sync_channel(64);
    let stdout = child.stdout.take().expect("stdout is piped");
    let reader = std::thread::spawn(move || send_lines(stdout, &lines));
    let stderr = child.stderr.take().expect("stderr is piped");
    let (errors, mistakes) = mpsc::channel();
    let listener = std::thread::spawn(move || {
        let mut stderr = stderr;
        let mut last = Vec::new();
        let mut buffer = [0; 4096];
        while let Ok(count @ 1..) = stderr.read(&mut buffer) {
            last.extend_from_slice(&buffer[..count]);
            let extra = last.len().saturating_sub(8192);
            last.drain(..extra);
        }
        let _ = errors.send(last);
    });
    let status = loop {
        match inbox.recv_timeout(GLANCE) {
            Ok(text) => line(&text),
            Err(mpsc::RecvTimeoutError::Timeout) => {}
            Err(mpsc::RecvTimeoutError::Disconnected) => std::thread::sleep(GLANCE),
        }
        match child.try_wait() {
            Ok(None) => {}
            Ok(Some(status)) => break status.success(),
            Err(_) => break false,
        }
    };
    // Something it left running may hold the pipes open. Its last lines come first.
    while let Ok(text) = inbox.recv_timeout(GLANCE) {
        line(&text);
    }
    process::end_group(leader, true);
    for text in inbox {
        line(&text);
    }
    let _ = reader.join();
    let _ = listener.join();
    if let Ok(last) = mistakes.try_recv() {
        *trouble
            .errors
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = last;
    }
    status
}

fn send_lines(stdout: ChildStdout, lines: &mpsc::SyncSender<String>) {
    let mut stdout = BufReader::new(stdout);
    loop {
        let mut line = Vec::new();
        match (&mut stdout)
            .take(LONGEST_LINE)
            .read_until(b'\n', &mut line)
        {
            Ok(0) | Err(_) => return,
            Ok(_) => {}
        }
        if lines
            .send(String::from_utf8_lossy(&line).into_owned())
            .is_err()
        {
            return;
        }
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn agent(name: &str, script: &str) -> (Job, PathBuf) {
        let folder = std::env::temp_dir().join(format!("whip-run-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&folder);
        std::fs::create_dir_all(&folder).unwrap();
        let path = folder.join("agent");
        process::script(&path, script);
        let job = Job {
            agent: Agent::sample("Sample", path),
            task: "Do \"this\"\n".to_owned(),
        };
        (job, folder)
    }

    fn start(job: &Job, folder: &Path) -> (Run, mpsc::Receiver<Result<Sign, Status>>) {
        let (tell, told) = mpsc::channel();
        let ended = tell.clone();
        let run = Run::start(
            job,
            folder,
            move |sign| tell.send(Ok(sign)).unwrap(),
            move |status| ended.send(Err(status)).unwrap(),
        );
        (run.unwrap(), told)
    }

    #[test]
    fn the_task_arrives_and_the_report_is_read_to_its_end() {
        let (job, folder) = agent(
            "whole",
            r#"cat > got; echo '{"type":"assistant","message":{"content":[{"type":"text","text":"Hello"}]}}'"#,
        );
        let (run, told) = start(&job, &folder);
        let all: Vec<_> = told.iter().collect();
        assert_eq!(all, [Ok(Sign::Said("Hello".to_owned())), Err(Status::Done)]);
        assert_eq!(
            std::fs::read_to_string(folder.join("got")).unwrap(),
            job.task
        );
        run.stop();
        assert!(run.is_over());
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn stopping_ends_everything_it_started() {
        let (job, folder) = agent(
            "stop",
            "trap '' TERM; (trap '' TERM; sleep 60) & echo $! > child; wait; sleep 60",
        );
        let (run, told) = start(&job, &folder);
        let child = folder.join("child");
        while std::fs::read_to_string(&child).map_or(true, |text| text.trim().is_empty()) {
            std::thread::sleep(GLANCE);
        }
        run.stop();
        assert_eq!(told.iter().last(), Some(Err(Status::Stopped)));
        let id: i32 = std::fs::read_to_string(child)
            .unwrap()
            .trim()
            .parse()
            .unwrap();
        let id = rustix::process::Pid::from_raw(id).unwrap();
        let asked = Instant::now();
        while rustix::process::test_kill_process(id).is_ok() {
            assert!(asked.elapsed() < PATIENCE, "a child is still running");
            std::thread::sleep(GLANCE);
        }
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn what_it_leaves_running_does_not_hold_up_the_end() {
        let (job, folder) = agent("left", "sleep 60 &");
        let started = Instant::now();
        let (_run, told) = start(&job, &folder);
        assert_eq!(told.iter().last(), Some(Err(Status::Done)));
        assert!(started.elapsed() < Duration::from_secs(20));
        std::fs::remove_dir_all(folder).unwrap();
    }

    #[test]
    fn a_failure_is_told_in_the_programs_own_words() {
        let (job, folder) = agent("fail", "echo 'Not signed in.' >&2; exit 3");
        let (_run, told) = start(&job, &folder);
        let all: Vec<_> = told.iter().collect();
        let trouble = Sign::Trouble("Not signed in.".to_owned());
        assert_eq!(all, [Ok(trouble), Err(Status::Failed)]);
        std::fs::remove_dir_all(folder).unwrap();
    }
}
