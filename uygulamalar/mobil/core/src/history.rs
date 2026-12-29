//! Call log and messages: one tab-separated record per line, private to the user.

use crate::{files, phone};
use std::collections::HashSet;
use std::path::Path;
use std::{fs, io};

const CALLS: &str = "calls.tsv";
const MESSAGES: &str = "messages.tsv";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CallKind {
    Outgoing,
    Incoming,
    Missed,
    /// Rejected without ringing
    Blocked,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Call {
    /// Seconds since 1970, UTC
    pub time: u64,
    pub kind: CallKind,
    pub number: String,
    pub seconds: u32,
    /// Card that was used, see `sims`; empty when unknown
    pub sim: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Message {
    pub time: u64,
    pub outgoing: bool,
    pub read: bool,
    pub number: String,
    pub text: String,
    pub sim: String,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Conversation {
    pub key: String,
    /// Oldest first
    pub messages: Vec<Message>,
    pub unread: usize,
}

pub(crate) fn escape(text: &str) -> String {
    text.replace('\\', "\\\\")
        .replace('\t', "\\t")
        .replace('\n', "\\n")
        .replace('\r', "\\r")
}

pub(crate) fn unescape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars();
    while let Some(c) = chars.next() {
        match (c, c == '\\') {
            (_, false) => out.push(c),
            _ => match chars.next() {
                Some('t') => out.push('\t'),
                Some('n') => out.push('\n'),
                Some('r') => out.push('\r'),
                Some(other) => out.push(other),
                None => {}
            },
        }
    }
    out
}

impl Call {
    fn encode(&self) -> String {
        let kind = match self.kind {
            CallKind::Outgoing => "out",
            CallKind::Incoming => "in",
            CallKind::Missed => "missed",
            CallKind::Blocked => "blocked",
        };
        format!(
            "{}\t{kind}\t{}\t{}\t{}\n",
            self.time,
            self.seconds,
            escape(&self.number),
            escape(&self.sim)
        )
    }

    fn decode(line: &str) -> Option<Self> {
        let mut fields = line.split('\t');
        Some(Self {
            time: fields.next()?.parse().ok()?,
            kind: match fields.next()? {
                "out" => CallKind::Outgoing,
                "in" => CallKind::Incoming,
                "missed" => CallKind::Missed,
                "blocked" => CallKind::Blocked,
                _ => return None,
            },
            seconds: fields.next()?.parse().ok()?,
            number: unescape(fields.next()?),
            // Missing in records from before dual SIM
            sim: unescape(fields.next().unwrap_or_default()),
        })
    }
}

impl Message {
    fn encode(&self) -> String {
        format!(
            "{}\t{}\t{}\t{}\t{}\t{}\n",
            self.time,
            if self.outgoing { "out" } else { "in" },
            if self.read { "read" } else { "new" },
            escape(&self.number),
            escape(&self.text),
            escape(&self.sim)
        )
    }

    fn decode(line: &str) -> Option<Self> {
        let mut fields = line.split('\t');
        Some(Self {
            time: fields.next()?.parse().ok()?,
            outgoing: fields.next()? == "out",
            read: fields.next()? == "read",
            number: unescape(fields.next()?),
            text: unescape(fields.next()?),
            sim: unescape(fields.next().unwrap_or_default()),
        })
    }
}

/// Damaged lines (e.g. after a power cut) are skipped, the rest stays usable.
fn load<T>(dir: &Path, name: &str, decode: impl Fn(&str) -> Option<T>) -> io::Result<Vec<T>> {
    match fs::read(dir.join(name)) {
        Ok(bytes) => Ok(String::from_utf8_lossy(&bytes)
            .lines()
            .filter_map(decode)
            .collect()),
        Err(error) if error.kind() == io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(error) => Err(error),
    }
}

pub fn add_call(dir: &Path, call: &Call) -> io::Result<()> {
    files::append(dir, CALLS, &call.encode())
}

/// Newest first.
pub fn calls(dir: &Path) -> io::Result<Vec<Call>> {
    let mut calls = load(dir, CALLS, Call::decode)?;
    calls.reverse();
    Ok(calls)
}

pub fn add_message(dir: &Path, message: &Message) -> io::Result<()> {
    files::append(dir, MESSAGES, &message.encode())
}

/// In the order in which they were stored.
pub fn messages(dir: &Path) -> io::Result<Vec<Message>> {
    load(dir, MESSAGES, Message::decode)
}

/// Adds messages of another phone or of a backup, but none that is already there.
/// Returns how many were new.
pub fn import_messages(dir: &Path, others: Vec<Message>) -> io::Result<usize> {
    let mut all = messages(dir)?;
    let before = all.len();
    let identity = |m: &Message| (m.time, m.outgoing, phone::key(&m.number), m.text.clone());
    let mut known: HashSet<_> = all.iter().map(identity).collect();
    all.extend(others.into_iter().filter(|m| known.insert(identity(m))));
    if all.len() > before {
        let content: String = all.iter().map(Message::encode).collect();
        files::replace(dir, MESSAGES, content.as_bytes())?;
    }
    Ok(all.len() - before)
}

/// Conversations with the latest activity first.
pub fn conversations(dir: &Path) -> io::Result<Vec<Conversation>> {
    let mut list: Vec<Conversation> = Vec::new();
    for message in load(dir, MESSAGES, Message::decode)? {
        let key = phone::key(&message.number);
        let position = list.iter().position(|c| c.key == key).unwrap_or_else(|| {
            list.push(Conversation {
                key,
                messages: Vec::new(),
                unread: 0,
            });
            list.len() - 1
        });
        let conversation = &mut list[position];
        conversation.unread += usize::from(!message.outgoing && !message.read);
        conversation.messages.push(message);
    }
    // Stable sorts keep the arrival order of messages within the same second
    for conversation in &mut list {
        conversation.messages.sort_by_key(|m| m.time);
    }
    list.sort_by_key(|c| std::cmp::Reverse(c.messages.last().map_or(0, |m| m.time)));
    Ok(list)
}

fn rewrite(dir: &Path, change: impl Fn(Message) -> Option<Message>) -> io::Result<()> {
    let content: String = load(dir, MESSAGES, Message::decode)?
        .into_iter()
        .filter_map(change)
        .map(|m| m.encode())
        .collect();
    files::replace(dir, MESSAGES, content.as_bytes())
}

pub fn mark_read(dir: &Path, key: &str) -> io::Result<()> {
    rewrite(dir, |mut message| {
        message.read |= phone::key(&message.number) == key;
        Some(message)
    })
}

pub fn delete_conversation(dir: &Path, key: &str) -> io::Result<()> {
    rewrite(dir, |message| {
        (phone::key(&message.number) != key).then_some(message)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(name: &str) -> Self {
            let dir = std::env::temp_dir().join(format!("mobil-{name}-{}", std::process::id()));
            let _ = fs::remove_dir_all(&dir);
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn incoming(time: u64, number: &str, text: &str) -> Message {
        Message {
            time,
            outgoing: false,
            read: false,
            number: number.into(),
            text: text.into(),
            sim: "8990A".into(),
        }
    }

    #[test]
    fn text_survives_storage() {
        let dir = TempDir::new("text");
        let text = "Merhaba\tğüşiöç\n\\n değil 👋\r\nson";
        add_message(&dir.0, &incoming(1, "BANKA", text)).unwrap();
        let stored = conversations(&dir.0).unwrap().remove(0).messages.remove(0);
        assert_eq!((stored.text.as_str(), stored.sim.as_str()), (text, "8990A"));
    }

    #[test]
    fn groups_spellings_and_counts_unread() {
        let dir = TempDir::new("group");
        add_message(&dir.0, &incoming(10, "+905550000000", "bir")).unwrap();
        add_message(&dir.0, &incoming(30, "BANKA", "kod")).unwrap();
        let reply = Message {
            outgoing: true,
            read: true,
            ..incoming(20, "0555 000 00 00", "iki")
        };
        add_message(&dir.0, &reply).unwrap();

        let list = conversations(&dir.0).unwrap();
        assert_eq!(
            list.iter().map(|c| c.key.as_str()).collect::<Vec<_>>(),
            ["BANKA", "+905550000000"]
        );
        assert_eq!((list[1].messages.len(), list[1].unread), (2, 1));

        mark_read(&dir.0, "+905550000000").unwrap();
        let list = conversations(&dir.0).unwrap();
        assert_eq!((list[0].unread, list[1].unread), (1, 0));

        delete_conversation(&dir.0, "BANKA").unwrap();
        assert_eq!(conversations(&dir.0).unwrap().len(), 1);
    }

    #[test]
    fn a_backup_is_added_only_once() {
        let dir = TempDir::new("import");
        add_message(&dir.0, &incoming(10, "0555 000 00 00", "bir")).unwrap();
        let backup = || {
            vec![
                incoming(10, "+905550000000", "bir"),
                incoming(4, "+905550000000", "önce"),
                incoming(4, "+905550000000", "önce"),
            ]
        };
        assert_eq!(import_messages(&dir.0, backup()).unwrap(), 1);
        assert_eq!(import_messages(&dir.0, backup()).unwrap(), 0);
        let list = conversations(&dir.0).unwrap();
        let texts: Vec<_> = list[0].messages.iter().map(|m| m.text.as_str()).collect();
        assert_eq!(texts, ["önce", "bir"]);
    }

    #[test]
    fn damaged_lines_do_not_lose_the_rest() {
        let dir = TempDir::new("damage");
        let call = Call {
            time: 5,
            kind: CallKind::Missed,
            number: "112".into(),
            seconds: 0,
            sim: String::new(),
        };
        add_call(&dir.0, &call).unwrap();
        files::append(&dir.0, CALLS, "17\tout\n\u{0}\u{0}garbage\n").unwrap();
        let later = Call {
            time: 9,
            kind: CallKind::Blocked,
            number: "+4420".into(),
            seconds: 61,
            sim: "8990B".into(),
        };
        add_call(&dir.0, &later).unwrap();
        assert_eq!(calls(&dir.0).unwrap(), [later, call]);
    }

    #[test]
    fn records_from_before_dual_sim_stay_readable() {
        let dir = TempDir::new("old");
        files::append(&dir.0, CALLS, "5\tmissed\t0\t112\n").unwrap();
        files::append(&dir.0, MESSAGES, "5\tin\tnew\tBANKA\tkod\n").unwrap();
        assert_eq!(calls(&dir.0).unwrap()[0].sim, "");
        let list = conversations(&dir.0).unwrap();
        assert_eq!(
            (list[0].messages[0].text.as_str(), list[0].unread),
            ("kod", 1)
        );
    }

    #[test]
    fn empty_without_files() {
        let dir = TempDir::new("none");
        assert!(calls(&dir.0).unwrap().is_empty());
        assert!(conversations(&dir.0).unwrap().is_empty());
    }
}
