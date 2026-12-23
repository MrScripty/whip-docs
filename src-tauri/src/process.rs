//! Runs other programs, with bounded time and output for those that only answer.

use std::io::{Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, Stdio};
use std::sync::mpsc;
use std::time::Duration;

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ProcessError {
    #[error("{0}")]
    Unavailable(String),
    #[error("it took too long")]
    TooSlow,
    /// It ran and said no.
    #[error("it reported a failure")]
    Refused,
}

/// Runs a command to its end and returns what it wrote.
pub fn answer(
    command: &mut Command,
    input: Option<String>,
    timeout: Duration,
    most: u64,
) -> Result<Vec<u8>, ProcessError> {
    let unavailable = |error: std::io::Error| ProcessError::Unavailable(error.to_string());
    let stdin = match input {
        Some(_) => Stdio::piped(),
        None => Stdio::null(),
    };
    let mut child = quiet(command)
        .stdin(stdin)
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .map_err(unavailable)?;
    let writer = input.zip(child.stdin.take()).map(|(input, mut pipe)| {
        // Written beside the reader so that neither side waits for the other.
        std::thread::spawn(move || pipe.write_all(input.as_bytes()))
    });
    let stdout = child.stdout.take().expect("stdout is piped");
    let (done, finished) = mpsc::channel();
    let reader = std::thread::spawn(move || {
        let mut output = Vec::new();
        let result = stdout.take(most).read_to_end(&mut output);
        let _ = done.send(());
        result.map(|_| output)
    });
    if finished.recv_timeout(timeout).is_err() {
        stop(&mut child);
        return Err(ProcessError::TooSlow);
    }
    let output = reader
        .join()
        .map_err(|_| ProcessError::Unavailable("its output was lost".to_owned()))?
        .map_err(unavailable)?;
    if let Some(writer) = writer {
        let _ = writer.join();
    }
    if child.wait().map_err(unavailable)?.success() {
        Ok(output)
    } else {
        Err(ProcessError::Refused)
    }
}

fn stop(child: &mut Child) {
    let _ = child.kill();
    let _ = child.wait();
}

/// Finds a program the way a terminal would. Programs started from a desktop menu do not
/// get the terminal's search path, so the usual places are tried as well.
pub fn find(name: &str) -> Option<PathBuf> {
    let listed = std::env::var_os("PATH").unwrap_or_default();
    let home = std::env::home_dir().unwrap_or_default();
    let usual = [
        ".local/bin",
        ".claude/local",
        ".opencode/bin",
        ".bun/bin",
        ".npm-global/bin",
        ".volta/bin",
        ".cargo/bin",
    ];
    let mut places: Vec<PathBuf> = std::env::split_paths(&listed).collect();
    places.extend(usual.map(|place| home.join(place)));
    places.extend(["/usr/local/bin", "/opt/homebrew/bin"].map(PathBuf::from));
    let mut versions: Vec<PathBuf> = std::fs::read_dir(home.join(".nvm/versions/node"))
        .into_iter()
        .flatten()
        .flatten()
        .map(|entry| entry.path().join("bin"))
        .collect();
    versions.sort();
    places.extend(versions.into_iter().rev());
    places
        .into_iter()
        .filter(|place| place.is_absolute())
        .flat_map(|place| ENDINGS.map(|ending| place.join(format!("{name}{ending}"))))
        .find(|path| runnable(path))
}

/// What Node installs on Windows is a script beside the real program.
#[cfg(windows)]
const ENDINGS: [&str; 2] = [".exe", ".cmd"];
#[cfg(not(windows))]
const ENDINGS: [&str; 1] = [""];

fn runnable(path: &Path) -> bool {
    let Ok(about) = path.metadata() else {
        return false;
    };
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        about.is_file() && about.permissions().mode() & 0o111 != 0
    }
    #[cfg(not(unix))]
    about.is_file()
}

/// Keeps Windows from opening a console window for each program.
fn quiet(command: &mut Command) -> &mut Command {
    #[cfg(windows)]
    {
        const CREATE_NO_WINDOW: u32 = 0x0800_0000;
        std::os::windows::process::CommandExt::creation_flags(command, CREATE_NO_WINDOW);
    }
    command
}

/// A command whose own folder is searched first: programs installed with Node find the
/// matching `node` there.
pub fn command(program: &Path) -> Command {
    let mut command = Command::new(program);
    quiet(&mut command);
    let listed = std::env::var_os("PATH").unwrap_or_default();
    let own = program.parent().map(Path::to_owned);
    let places = own.into_iter().chain(std::env::split_paths(&listed));
    if let Ok(path) = std::env::join_paths(places) {
        command.env("PATH", path);
    }
    command
}

/// Asks a program and everything it started to end.
pub fn end_group(leader: u32, now: bool) {
    #[cfg(unix)]
    {
        use rustix::process::{kill_process_group, Pid, Signal};
        let signal = if now { Signal::KILL } else { Signal::TERM };
        let group = i32::try_from(leader).ok().and_then(Pid::from_raw);
        // Fails only when nothing of it is left.
        let _ = group.map(|group| kill_process_group(group, signal));
    }
    #[cfg(windows)]
    {
        let _ = now;
        let _ = quiet(&mut Command::new("taskkill"))
            .args(["/T", "/F", "/PID", &leader.to_string()])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .stderr(Stdio::null())
            .status();
    }
}

/// Gives the command a group of its own, so that it can be ended as a whole.
pub fn own_group(command: &mut Command) -> &mut Command {
    #[cfg(unix)]
    std::os::unix::process::CommandExt::process_group(command, 0);
    command
}

/// Runs `work` when this program is told to quit from outside, so that what it started
/// does not outlive it. Afterwards the program is expected to end.
pub fn on_quit(work: impl FnOnce() + Send + 'static) {
    #[cfg(unix)]
    {
        use signal_hook::consts::{SIGHUP, SIGINT, SIGTERM};
        // Fails only when the system has no signals left to give; quitting is then abrupt.
        if let Ok(mut signals) = signal_hook::iterator::Signals::new([SIGHUP, SIGINT, SIGTERM]) {
            std::thread::spawn(move || {
                if signals.forever().next().is_some() {
                    work();
                }
            });
        }
    }
    #[cfg(not(unix))]
    drop(work);
}

/// Writes a program for a test. A shell does the writing: while this process holds the
/// file open, a child started by another test would inherit it and keep it busy.
#[cfg(all(test, unix))]
pub fn script(path: &Path, text: &str) {
    let mut shell = Command::new("sh");
    shell
        .args(["-c", "cat > \"$1\" && chmod 755 \"$1\"", "sh"])
        .arg(path);
    let text = format!("#!/bin/sh\n{text}\n");
    answer(&mut shell, Some(text), Duration::from_secs(20), 1000).unwrap();
}
