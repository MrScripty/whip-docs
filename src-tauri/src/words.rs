//! What people said about the project, in their own words.
//!
//! One file per record in `.whip/intent/`, so words travel, merge and stay readable with
//! the project. Records are only ever added. The text of a quote is exactly what a person
//! wrote; nothing here is composed by a model.

use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};

use crate::model::Kind;

pub const FOLDER: &str = ".whip/intent";
const MAX_TEXT: usize = 16_000;
const MAX_FILE: u64 = 1 << 20;
const MAX_RECORDS: usize = 20_000;
pub const MAX_ABOUT: usize = 64;

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case", deny_unknown_fields)]
pub enum Record {
    Quote(Quote),
    Outcome(Outcome),
}

/// Something a person said.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Quote {
    pub version: Version,
    pub at: Moment,
    pub text: String,
    pub about: Vec<About>,
    /// The commit the project was at.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<String>,
    /// Where it was said.
    pub heard: Heard,
}

/// What it was about, with enough to recognise it when it is gone.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct About {
    pub key: String,
    pub name: String,
    pub kind: Kind,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum Heard {
    /// In this program.
    Here,
    /// To an agent in a terminal, heard through its hook.
    Terminal,
}

/// What an agent did after a quote. Facts only.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Outcome {
    pub version: Version,
    pub at: Moment,
    pub quote: String,
    pub agent: String,
    pub status: Status,
    pub changed: Vec<String>,
    pub removed: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(test, derive(ts_rs::TS), ts(export))]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Done,
    Stopped,
    Failed,
}

/// The only version there is. Others are refused, so that nothing is half understood.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct Version;

impl Serialize for Version {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.serialize_u32(1)
    }
}

impl<'de> Deserialize<'de> for Version {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        match u32::deserialize(from)? {
            1 => Ok(Self),
            other => Err(serde::de::Error::custom(format!("version {other}"))),
        }
    }
}

/// Milliseconds since 1970, written as UTC date and time.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Moment(pub i64);

impl Moment {
    pub fn now() -> Self {
        let since = SystemTime::now().duration_since(UNIX_EPOCH);
        Self(since.map_or(0, |d| d.as_millis() as i64))
    }

    /// Year, month, day, hour, minute, second and millisecond.
    fn parts(self) -> [i64; 7] {
        let (days, rest) = (self.0.div_euclid(86_400_000), self.0.rem_euclid(86_400_000));
        // Days to a date in the proleptic Gregorian calendar (Hinnant).
        let z = days + 719_468;
        let era = z.div_euclid(146_097);
        let doe = z.rem_euclid(146_097);
        let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
        let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
        let mp = (5 * doy + 2) / 153;
        let month = if mp < 10 { mp + 3 } else { mp - 9 };
        let year = yoe + era * 400 + i64::from(month <= 2);
        let day = doy - (153 * mp + 2) / 5 + 1;
        let (h, m) = (rest / 3_600_000, rest / 60_000 % 60);
        [year, month, day, h, m, rest / 1000 % 60, rest % 1000]
    }

    fn parse(text: &str) -> Option<Self> {
        let number = |from: usize, to: usize| text.get(from..to)?.parse::<i64>().ok();
        let shape = text.len() == 24 && text.ends_with('Z') && text.as_bytes()[10] == b'T';
        let (year, month, day) = (number(0, 4)?, number(5, 7)?, number(8, 10)?);
        let y = year - i64::from(month <= 2);
        let era = y.div_euclid(400);
        let yoe = y.rem_euclid(400);
        let doy = (153 * (if month > 2 { month - 3 } else { month + 9 }) + 2) / 5 + day - 1;
        let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
        let days = era * 146_097 + doe - 719_468;
        let time = (number(11, 13)? * 60 + number(14, 16)?) * 60 + number(17, 19)?;
        let moment = Self(days * 86_400_000 + time * 1000 + number(20, 23)?);
        // Reading back what was understood refuses every impossible date.
        (shape && moment.to_string() == text).then_some(moment)
    }
}

impl std::fmt::Display for Moment {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let [y, mo, d, h, mi, s, ms] = self.parts();
        write!(f, "{y:04}-{mo:02}-{d:02}T{h:02}:{mi:02}:{s:02}.{ms:03}Z")
    }
}

impl Serialize for Moment {
    fn serialize<S: serde::Serializer>(&self, to: S) -> Result<S::Ok, S::Error> {
        to.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Moment {
    fn deserialize<D: serde::Deserializer<'de>>(from: D) -> Result<Self, D::Error> {
        let text = String::deserialize(from)?;
        Self::parse(&text).ok_or_else(|| serde::de::Error::custom("not a UTC time"))
    }
}

#[derive(Debug, thiserror::Error)]
pub enum WordsError {
    #[error("Say something first.")]
    Empty,
    #[error("That is too long to keep. Say it in fewer than {MAX_TEXT} characters.")]
    TooLong,
    #[error("Choose what this is about first, and at most {MAX_ABOUT} parts.")]
    About,
    #[error("Your words could not be saved in {FOLDER}: {0}")]
    Unwritable(String),
}

impl Quote {
    pub fn new(
        text: &str,
        about: Vec<About>,
        head: Option<String>,
        heard: Heard,
    ) -> Result<Self, WordsError> {
        if text.trim().is_empty() {
            return Err(WordsError::Empty);
        }
        if text.chars().count() > MAX_TEXT {
            return Err(WordsError::TooLong);
        }
        if about.is_empty() || about.len() > MAX_ABOUT {
            return Err(WordsError::About);
        }
        Ok(Self {
            version: Version,
            at: Moment::now(),
            text: text.to_owned(),
            about,
            head,
            heard,
        })
    }
}

/// Every record that could be read, oldest first, and the names of files that could not.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Kept {
    pub quotes: Vec<(String, Quote)>,
    pub outcomes: Vec<Outcome>,
    pub unread: Vec<String>,
}

pub fn read(root: &Path) -> Kept {
    let mut kept = Kept::default();
    let Ok(folder) = folder(root, FOLDER) else {
        return kept;
    };
    let mut files: Vec<PathBuf> = std::fs::read_dir(folder)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|entry| entry.file_type().is_ok_and(|kind| kind.is_file()))
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|e| e == "json"))
        .collect();
    files.sort();
    let extra = files.len().saturating_sub(MAX_RECORDS);
    for path in files.drain(extra..) {
        let id = path
            .file_stem()
            .map_or_else(String::new, |s| s.to_string_lossy().into_owned());
        let small = path.metadata().is_ok_and(|m| m.len() <= MAX_FILE);
        let text = small.then(|| std::fs::read_to_string(&path).ok()).flatten();
        match text.and_then(|text| serde_json::from_str(&text).ok()) {
            Some(Record::Quote(quote)) => kept.quotes.push((id, quote)),
            Some(Record::Outcome(outcome)) => kept.outcomes.push(outcome),
            None => kept.unread.push(id),
        }
    }
    kept.quotes.sort_by_key(|(_, quote)| quote.at);
    kept.outcomes.sort_by_key(|outcome| outcome.at);
    kept
}

/// Adds one record and returns its name. Never replaces anything.
pub fn keep(root: &Path, record: &Record) -> Result<String, WordsError> {
    let failed = |error: std::io::Error| WordsError::Unwritable(error.to_string());
    let folder = folder(root, FOLDER).map_err(failed)?;
    std::fs::create_dir_all(&folder).map_err(failed)?;
    let at = match record {
        Record::Quote(quote) => quote.at,
        Record::Outcome(outcome) => outcome.at,
    };
    let mut text = serde_json::to_string_pretty(record).expect("records are plain data");
    text.push('\n');
    let digest = crate::syntax::hash(&text);
    let short = digest.trim_start_matches("sha256:").get(..8).unwrap_or("");
    let time: String = at
        .to_string()
        .chars()
        .filter(|c| c.is_ascii_alphanumeric())
        .collect();
    let id = format!("{time}-{short}");
    // Written aside first, so that nobody reads half a record.
    let aside = folder.join(format!(".{id}.part"));
    let written = std::fs::File::create(&aside)
        .and_then(|mut file| {
            file.write_all(text.as_bytes())?;
            file.sync_all()
        })
        .and_then(|()| std::fs::hard_link(&aside, folder.join(format!("{id}.json"))));
    let _ = std::fs::remove_file(&aside);
    match written {
        // The same words at the same moment are the same record.
        Err(error) if error.kind() != std::io::ErrorKind::AlreadyExists => Err(failed(error)),
        _ => Ok(id),
    }
}

/// A folder inside this project. A link that leads elsewhere is refused.
pub fn folder(root: &Path, place: &str) -> std::io::Result<PathBuf> {
    let mut path = root.to_owned();
    for part in place.split('/') {
        path.push(part);
        if path.symlink_metadata().is_ok_and(|m| !m.is_dir()) {
            return Err(std::io::Error::other(format!(
                "{} is not a folder",
                path.display()
            )));
        }
    }
    Ok(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn root(name: &str) -> PathBuf {
        let path = std::env::temp_dir().join(format!("whip-words-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        path
    }

    fn about(key: &str) -> Vec<About> {
        vec![About {
            key: key.to_owned(),
            name: "a".to_owned(),
            kind: Kind::Function,
        }]
    }

    #[test]
    fn words_come_back_exactly_as_they_were_said() {
        let root = root("exact");
        let said = "Round it down — never up.\n  \"Always\" in the buyer's favour. 蟹\t";
        let quote = Quote::new(said, about("src/a.ts#a"), None, Heard::Here).unwrap();
        let id = keep(&root, &Record::Quote(quote.clone())).unwrap();
        assert_eq!(keep(&root, &Record::Quote(quote.clone())).unwrap(), id);
        let kept = read(&root);
        assert_eq!(kept.quotes, [(id, quote)]);
        assert_eq!(kept.quotes[0].1.text, said);
        std::fs::remove_dir_all(root).unwrap();
    }

    #[test]
    fn a_record_that_is_not_understood_is_named_and_left_alone() {
        let root = root("unread");
        let folder = folder(&root, FOLDER).unwrap();
        std::fs::create_dir_all(&folder).unwrap();
        let newer = r#"{"kind":"quote","version":2,"at":"2026-01-02T03:04:05.006Z","text":"x","about":[],"heard":"here"}"#;
        std::fs::write(folder.join("newer.json"), newer).unwrap();
        std::fs::write(folder.join("broken.json"), "{").unwrap();
        let kept = read(&root);
        assert!(kept.quotes.is_empty());
        assert_eq!(kept.unread, ["broken", "newer"]);
        assert_eq!(
            std::fs::read_to_string(folder.join("newer.json")).unwrap(),
            newer
        );
        std::fs::remove_dir_all(root).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn words_never_leave_the_project_through_a_link() {
        let (root, other) = (root("link"), root("link-target"));
        std::os::unix::fs::symlink(&other, root.join(".whip")).unwrap();
        let quote = Quote::new("x", about("a"), None, Heard::Here).unwrap();
        assert!(keep(&root, &Record::Quote(quote)).is_err());
        assert_eq!(std::fs::read_dir(&other).unwrap().count(), 0);
        std::fs::remove_dir_all(root).unwrap();
        std::fs::remove_dir_all(other).unwrap();
    }

    #[test]
    fn empty_and_endless_words_are_refused() {
        let said = |text: &str, about| Quote::new(text, about, None, Heard::Here);
        assert!(matches!(said(" \n", about("a")), Err(WordsError::Empty)));
        assert!(matches!(said("x", Vec::new()), Err(WordsError::About)));
        let long = "x".repeat(MAX_TEXT + 1);
        assert!(matches!(said(&long, about("a")), Err(WordsError::TooLong)));
    }

    #[test]
    fn moments_are_written_as_dates_and_impossible_dates_are_refused() {
        for (ms, text) in [
            (0, "1970-01-01T00:00:00.000Z"),
            (951_827_696_789, "2000-02-29T12:34:56.789Z"),
            (1_798_010_120_645, "2026-12-23T07:15:20.645Z"),
        ] {
            assert_eq!(Moment(ms).to_string(), text);
            assert_eq!(Moment::parse(text), Some(Moment(ms)));
        }
        for bad in [
            "2026-02-30T00:00:00.000Z",
            "2026-01-01",
            "2026-01-01T00:00:00.000+",
            "",
        ] {
            assert_eq!(Moment::parse(bad), None, "{bad}");
        }
    }
}
