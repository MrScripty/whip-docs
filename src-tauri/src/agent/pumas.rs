//! Finds models that Pumas serves on this computer, through its local HTTP contract.
//! Never starts Pumas or a model.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};
use std::path::Path;
use std::time::Duration;

use serde::Deserialize;
use serde_json::json;

use crate::process;

/// The first version this was made for.
const OLDEST: [u32; 3] = [0, 9, 0];
const CONTRACT: u32 = 1;
const TIMEOUT: Duration = Duration::from_secs(5);
const MOST: u64 = 4 << 20;

/// A model that can hold a conversation now.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Served {
    pub model: String,
    endpoint: SocketAddr,
}

#[derive(Deserialize)]
struct Build {
    package_version: String,
    protocols: Vec<Protocol>,
}

#[derive(Deserialize)]
struct Protocol {
    name: String,
    versions: Vec<u32>,
}

#[derive(Deserialize)]
struct Registry {
    libraries: Vec<Library>,
}

#[derive(Deserialize)]
struct Library {
    library_root: String,
    owner: Option<Owner>,
}

#[derive(Deserialize)]
struct Owner {
    status: String,
}

#[derive(Deserialize)]
struct Service {
    endpoint: String,
}

#[derive(Deserialize)]
struct Models {
    supported_contract_versions: Vec<u32>,
    models: Vec<Model>,
}

#[derive(Deserialize)]
struct Model {
    model: String,
    load_state: String,
    #[serde(default)]
    profile_required: bool,
    capabilities: Vec<Capability>,
}

#[derive(Deserialize)]
struct Capability {
    semantic_task: String,
    availability: Availability,
}

#[derive(Deserialize)]
struct Availability {
    state: String,
}

/// Models that are ready, or a note about what is missing. No note when Pumas is absent.
pub fn served() -> Result<Vec<Served>, Option<String>> {
    let program = process::find("pumas-rpc")
        .or_else(|| {
            let installed = Path::new("/opt/Pumas Library/resources/pumas-rpc");
            installed.is_file().then(|| installed.to_owned())
        })
        .ok_or(None)?;
    ask(&program).map_err(Some)
}

fn ask(program: &Path) -> Result<Vec<Served>, String> {
    let run = |words: &[&str]| {
        let mut command = process::command(program);
        process::answer(command.args(words), None, TIMEOUT, MOST)
            .map_err(|error| format!("Pumas could not be asked for its models: {error}."))
    };
    let unclear = |_| "Pumas answered in a way Whip Docs does not know.".to_owned();
    let build: Build = serde_json::from_slice(&run(&["--build-info"])?).map_err(unclear)?;
    let speaks = build
        .protocols
        .iter()
        .any(|p| p.name == "pumas.local-http" && p.versions.contains(&CONTRACT));
    if !speaks || version(&build.package_version) < Some(OLDEST) {
        return Err(format!(
            "Pumas {} is installed. Local models need Pumas 0.9.0 or later.",
            build.package_version
        ));
    }
    // It reports failure when no library was ever registered.
    let registry = run(&["--discover-local"]).unwrap_or_default();
    let libraries =
        serde_json::from_slice::<Registry>(&registry).map_or(Vec::new(), |r| r.libraries);
    let mut found: Vec<Served> = Vec::new();
    let mut running = false;
    for library in libraries {
        if library.owner.map_or(true, |owner| owner.status != "ready") {
            continue;
        }
        // A registered owner may be long gone; this asks it to prove itself.
        let words = [
            "--describe-local-http",
            "--launcher-root",
            &library.library_root,
        ];
        let Ok(service) = run(&words) else { continue };
        let service: Service = serde_json::from_slice(&service).map_err(unclear)?;
        let endpoint = loopback(&service.endpoint)
            .ok_or("Pumas named an address outside this computer. It was not used.")?;
        running = true;
        let body = get(endpoint, "/v1/served-models")
            .map_err(|error| format!("Pumas did not list its models: {error}."))?;
        let models: Models = serde_json::from_slice(&body).map_err(unclear)?;
        if !models.supported_contract_versions.contains(&CONTRACT) {
            return Err("This version of Pumas lists its models in a newer way.".to_owned());
        }
        for model in models.models.into_iter().filter(Model::converses) {
            if !found.iter().any(|other| other.model == model.model) {
                found.push(Served {
                    model: model.model,
                    endpoint,
                });
            }
        }
    }
    match (found.is_empty(), running) {
        (false, _) => Ok(found),
        (true, true) => {
            Err("Pumas is running. Serve a chat model there to use it here.".to_owned())
        }
        (true, false) => Err("Pumas is not running. Start it to use local models.".to_owned()),
    }
}

impl Model {
    fn converses(&self) -> bool {
        // A name served by several profiles cannot be asked for by name alone.
        self.load_state == "loaded"
            && !self.profile_required
            && self.capabilities.iter().any(|c| {
                c.semantic_task == "chat_generation" && c.availability.state == "available"
            })
    }
}

impl Served {
    /// OpenCode's settings for this one model. Nothing leaves the computer: the small
    /// jobs go to the same model, and sharing is off.
    pub fn configuration(&self) -> String {
        json!({
            "share": "disabled",
            "small_model": format!("pumas/{}", self.model),
            "provider": {
                "pumas": {
                    "npm": "@ai-sdk/openai-compatible",
                    "name": "Pumas",
                    "options": {
                        "baseURL": format!("http://{}/v1", self.endpoint),
                        "apiKey": "local",
                    },
                    "models": { &self.model: { "name": self.model } },
                },
            },
        })
        .to_string()
    }

    #[cfg(test)]
    pub fn sample() -> Self {
        Self {
            model: "demo".to_owned(),
            endpoint: ([127, 0, 0, 1], 1).into(),
        }
    }
}

fn version(text: &str) -> Option<[u32; 3]> {
    let plain = text.split(['-', '+']).next()?;
    let parts: Vec<u32> = plain
        .split('.')
        .map(str::parse)
        .collect::<Result<_, _>>()
        .ok()?;
    parts.try_into().ok()
}

fn loopback(endpoint: &str) -> Option<SocketAddr> {
    let address: SocketAddr = endpoint
        .strip_prefix("http://")?
        .trim_end_matches('/')
        .parse()
        .ok()?;
    address.ip().is_loopback().then_some(address)
}

/// One small request. HTTP/1.0 keeps the answer whole and ends it with the connection.
fn get(address: SocketAddr, path: &str) -> std::io::Result<Vec<u8>> {
    let mut stream = TcpStream::connect_timeout(&address, TIMEOUT)?;
    stream.set_read_timeout(Some(TIMEOUT))?;
    stream.set_write_timeout(Some(TIMEOUT))?;
    let request = format!("GET {path} HTTP/1.0\r\nHost: {address}\r\n\r\n");
    stream.write_all(request.as_bytes())?;
    let mut answer = Vec::new();
    stream.take(MOST).read_to_end(&mut answer)?;
    let split = answer.windows(4).position(|four| four == b"\r\n\r\n");
    let good = answer.starts_with(b"HTTP/1.0 200") || answer.starts_with(b"HTTP/1.1 200");
    match split.filter(|_| good) {
        Some(at) => Ok(answer.split_off(at + 4)),
        None => Err(std::io::Error::other("it refused the request")),
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::net::TcpListener;
    use std::path::PathBuf;

    /// Stands in for `pumas-rpc`. Its answers have the shape of the real 0.8.2, which
    /// speaks the same contract.
    fn pumas(name: &str, version: &str, body: &'static str) -> PathBuf {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let address = listener.local_addr().unwrap();
        std::thread::spawn(move || {
            for stream in listener.incoming().take(1) {
                let mut stream = stream.unwrap();
                let mut asked = [0; 512];
                let _ = stream.read(&mut asked).unwrap();
                write!(
                    stream,
                    "HTTP/1.0 200 OK\r\ncontent-type: application/json\r\n\r\n{body}"
                )
                .unwrap();
            }
        });
        let path = std::env::temp_dir().join(format!("whip-pumas-{name}-{}", std::process::id()));
        let script = format!(
            r#"case "$1" in
--build-info) echo '{{"package_version":"{version}","protocols":[{{"name":"pumas.local-http","versions":[1]}}],"schemas":[]}}' ;;
--discover-local) echo '{{"cli_schema_version":1,"registry_state":"observed","libraries":[{{"library_root":"/l","owner":{{"generation":"g","status":"ready","transport":"loopback_tcp"}}}},{{"library_root":"/m","owner":null}}]}}' ;;
--describe-local-http) echo '{{"advertisement_schema_version":1,"endpoint":"http://{address}"}}' ;;
esac
"#
        );
        process::script(&path, &script);
        path
    }

    const TWO: &str = r#"{"supported_contract_versions":[1],"models":[
{"model":"coder","profile":"p","model_id":"m","provider":"llama_cpp","load_state":"loaded","profile_required":false,"capabilities":[{"semantic_task":"chat_generation","availability":{"state":"available"}}]},
{"model":"ears","profile":"p","model_id":"n","provider":"torch","load_state":"loaded","profile_required":false,"capabilities":[{"semantic_task":"speech_to_text","availability":{"state":"unavailable","reason":"runtime_unavailable"}}]}]}"#;

    #[test]
    fn finds_models_that_can_talk() {
        let program = pumas("two", "0.9.0", TWO);
        let found = ask(&program).unwrap();
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].model, "coder");
        assert!(found[0].configuration().contains(r#""share":"disabled""#));
        std::fs::remove_file(program).unwrap();
    }

    #[test]
    fn says_what_is_missing() {
        let old = pumas("old", "0.8.2", TWO);
        assert_eq!(
            ask(&old).unwrap_err(),
            "Pumas 0.8.2 is installed. Local models need Pumas 0.9.0 or later."
        );
        let none = pumas(
            "none",
            "0.9.1",
            r#"{"supported_contract_versions":[1],"models":[]}"#,
        );
        assert!(ask(&none).unwrap_err().contains("Serve a chat model"));
        for program in [old, none] {
            std::fs::remove_file(program).unwrap();
        }
    }

    #[test]
    fn only_this_computer_is_asked() {
        assert!(loopback("http://127.0.0.1:43381").is_some());
        for far in [
            "http://10.0.0.2:80",
            "https://127.0.0.1:1",
            "http://localhost:1",
        ] {
            assert_eq!(loopback(far), None);
        }
    }
}
