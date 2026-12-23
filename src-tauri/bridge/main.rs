//! Serves the built interface and the backend to a browser on this computer.
//!
//! For tests only: it is not part of the product and not built by default. It listens
//! on the loopback address, answers only holders of the token it prints, and refuses
//! other origins.
//!
//!     whip-bridge <built interface> [port]

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{Ipv4Addr, TcpListener, TcpStream};
use std::path::{Component, Path, PathBuf};
use std::sync::{mpsc, Arc, Mutex, PoisonError};
use std::time::Duration;

use whip_docs::service::Service;
use whip_docs::wire::{Refusal, RefusalCode, Request};

const MAX_BODY: usize = 1 << 20;
const MAX_CONNECTIONS: usize = 32;
/// Events a slow page may fall behind by before it is disconnected.
const BACKLOG: usize = 4096;

type Pages = Arc<Mutex<Vec<mpsc::SyncSender<String>>>>;

struct Bridge {
    service: Service,
    pages: Pages,
    files: PathBuf,
    token: String,
    port: u16,
}

fn main() -> std::io::Result<()> {
    let mut arguments = std::env::args().skip(1);
    let files = PathBuf::from(arguments.next().unwrap_or_else(|| "dist".to_owned()));
    let port = arguments.next().and_then(|p| p.parse().ok()).unwrap_or(0);
    let listener = TcpListener::bind((Ipv4Addr::LOCALHOST, port))?;
    let port = listener.local_addr()?.port();
    let mut random = [0; 16];
    std::fs::File::open("/dev/urandom")?.read_exact(&mut random)?;
    let token: String = random.iter().map(|b| format!("{b:02x}")).collect();
    let pages: Pages = Arc::default();
    let speaking = pages.clone();
    let bridge = Arc::new(Bridge {
        service: Service::new(Arc::new(move |event| {
            let text = serde_json::to_string(&event).expect("events are plain data");
            speaking
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .retain(|page| page.try_send(text.clone()).is_ok());
        })),
        pages,
        files: files.canonicalize()?,
        token,
        port,
    });
    println!("http://127.0.0.1:{port}/?token={}", bridge.token);
    let ending = bridge.clone();
    whip_docs::process::on_quit(move || {
        ending.service.close();
        std::process::exit(0);
    });
    let open = Arc::new(());
    for stream in listener.incoming().flatten() {
        if Arc::strong_count(&open) > MAX_CONNECTIONS {
            continue;
        }
        let (bridge, held) = (bridge.clone(), open.clone());
        std::thread::spawn(move || {
            let _held = held;
            // A page that went away is not an error worth reporting.
            let _ = bridge.answer(stream);
        });
    }
    Ok(())
}

impl Bridge {
    fn answer(&self, mut stream: TcpStream) -> std::io::Result<()> {
        stream.set_read_timeout(Some(Duration::from_secs(5)))?;
        stream.set_write_timeout(Some(Duration::from_secs(5)))?;
        let mut reader = BufReader::new(stream.try_clone()?).take(64 * 1024);
        let mut first = String::new();
        reader.read_line(&mut first)?;
        let mut parts = first.split_whitespace();
        let (method, target) = (parts.next().unwrap_or(""), parts.next().unwrap_or("/"));
        let (mut length, mut host, mut token) = (0, String::new(), String::new());
        loop {
            let mut line = String::new();
            if reader.read_line(&mut line)? == 0 || line == "\r\n" {
                break;
            }
            let (name, value) = line.split_once(':').unwrap_or(("", ""));
            match name.to_ascii_lowercase().as_str() {
                "content-length" => length = value.trim().parse().unwrap_or(0),
                "host" => host = value.trim().to_owned(),
                "x-whip-token" => token = value.trim().to_owned(),
                _ => {}
            }
        }
        let own = [
            format!("127.0.0.1:{}", self.port),
            format!("localhost:{}", self.port),
        ];
        if !own.contains(&host) {
            return respond(&mut stream, "403 Forbidden", "text/plain", b"");
        }
        let (path, query) = target.split_once('?').unwrap_or((target, ""));
        let admitted = token == self.token || query == format!("token={}", self.token);
        match (method, path) {
            ("GET", "/events") if admitted => self.speak(stream),
            ("POST", "/request") if admitted && length <= MAX_BODY => {
                let mut body = vec![0; length];
                let mut reader = reader.into_inner();
                reader.read_exact(&mut body)?;
                let result = serde_json::from_slice::<Request>(&body)
                    .map_err(|e| Refusal::new(RefusalCode::Invalid, e.to_string()))
                    .and_then(|request| self.service.handle(request));
                let (status, body) = match &result {
                    Ok(reply) => ("200 OK", serde_json::to_vec(reply)?),
                    Err(refusal) => ("422 Unprocessable Entity", serde_json::to_vec(refusal)?),
                };
                respond(&mut stream, status, "application/json", &body)
            }
            ("GET", "/events") | ("POST", "/request") => {
                respond(&mut stream, "403 Forbidden", "text/plain", b"")
            }
            ("GET", _) => self.file(&mut stream, path),
            _ => respond(&mut stream, "405 Method Not Allowed", "text/plain", b""),
        }
    }

    fn speak(&self, mut stream: TcpStream) -> std::io::Result<()> {
        let (send, events) = mpsc::sync_channel(BACKLOG);
        self.pages
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(send);
        stream.write_all(
            b"HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nCache-Control: no-store\r\n\r\n: open\n\n",
        )?;
        loop {
            match events.recv_timeout(Duration::from_secs(15)) {
                Ok(event) => write!(stream, "data: {event}\n\n")?,
                // Finds out whether the page is still there.
                Err(mpsc::RecvTimeoutError::Timeout) => stream.write_all(b": still here\n\n")?,
                Err(mpsc::RecvTimeoutError::Disconnected) => return Ok(()),
            }
            stream.flush()?;
        }
    }

    fn file(&self, stream: &mut TcpStream, path: &str) -> std::io::Result<()> {
        let wanted = Path::new(path.trim_start_matches('/'));
        let plain = wanted
            .components()
            .all(|part| matches!(part, Component::Normal(_)));
        let wanted = if path == "/" {
            Path::new("index.html")
        } else {
            wanted
        };
        let kind = match wanted.extension().and_then(|e| e.to_str()) {
            Some("html") => "text/html; charset=utf-8",
            Some("js") => "text/javascript",
            Some("css") => "text/css",
            Some("svg") => "image/svg+xml",
            Some("woff2") => "font/woff2",
            _ => "application/octet-stream",
        };
        match std::fs::read(self.files.join(wanted)) {
            Ok(content) if plain => respond(stream, "200 OK", kind, &content),
            _ => respond(stream, "404 Not Found", "text/plain", b""),
        }
    }
}

fn respond(stream: &mut TcpStream, status: &str, kind: &str, body: &[u8]) -> std::io::Result<()> {
    write!(
        stream,
        "HTTP/1.1 {status}\r\nContent-Type: {kind}\r\nContent-Length: {}\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n",
        body.len()
    )?;
    stream.write_all(body)?;
    stream.flush()
}
