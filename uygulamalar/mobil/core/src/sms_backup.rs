//! Text messages in the XML format of the Android app "SMS Backup & Restore", so that they
//! can move between phones. Pictures (`<mms>`) are skipped.

use crate::history::Message;
use std::fs::{self, File};
use std::io::{self, BufRead, Read, Write};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Values of `type`; drafts and messages that were never sent have others
const RECEIVED: &str = "1";
const SENT: &str = "2";

fn escape(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            '\n' | '\r' | '\t' => out.push_str(&format!("&#{};", u32::from(c))),
            // XML has no way to write these
            c if c.is_control() => {}
            c => out.push(c),
        }
    }
    out
}

pub fn write(out: &mut impl Write, messages: &[Message]) -> io::Result<()> {
    writeln!(
        out,
        "<?xml version='1.0' encoding='UTF-8' standalone='yes' ?>"
    )?;
    writeln!(out, "<smses count=\"{}\">", messages.len())?;
    for message in messages {
        writeln!(
            out,
            "  <sms protocol=\"0\" address=\"{}\" date=\"{}\" type=\"{}\" subject=\"null\" \
             body=\"{}\" toa=\"null\" sc_toa=\"null\" service_center=\"null\" read=\"{}\" \
             status=\"-1\" locked=\"0\" />",
            escape(&message.number),
            message.time * 1000,
            if message.outgoing { SENT } else { RECEIVED },
            escape(&message.text),
            u8::from(message.read),
        )?;
    }
    writeln!(out, "</smses>")
}

/// Old versions of the app wrote an emoji as two numbers, one for each half of its UTF-16
/// form, so the text is put together in UTF-16.
fn unescape(text: &str) -> String {
    const LONGEST: usize = 8;
    let mut units = Vec::with_capacity(text.len());
    let mut rest = text;
    while let Some(start) = rest.find('&') {
        units.extend(rest[..start].encode_utf16());
        rest = &rest[start..];
        let end = rest.bytes().take(LONGEST + 2).position(|byte| byte == b';');
        let code = end.map_or("", |end| &rest[1..end]);
        let number = code.strip_prefix('#').and_then(|number| {
            number.strip_prefix(['x', 'X']).map_or_else(
                || number.parse().ok(),
                |hex| u32::from_str_radix(hex, 16).ok(),
            )
        });
        let mut buffer = [0; 2];
        match (code, number) {
            ("amp", _) => units.push(u16::from(b'&')),
            ("lt", _) => units.push(u16::from(b'<')),
            ("gt", _) => units.push(u16::from(b'>')),
            ("quot", _) => units.push(u16::from(b'"')),
            ("apos", _) => units.push(u16::from(b'\'')),
            (_, Some(number)) => match (u16::try_from(number), char::from_u32(number)) {
                (Ok(0), _) => {}
                (Ok(unit), _) => units.push(unit),
                (_, Some(c)) => units.extend_from_slice(c.encode_utf16(&mut buffer)),
                _ => {}
            },
            _ => {
                // Not an escape after all
                units.push(u16::from(b'&'));
                rest = &rest[1..];
                continue;
            }
        }
        rest = &rest[end.map_or(1, |end| end + 1)..];
    }
    units.extend(rest.encode_utf16());
    String::from_utf16_lossy(&units)
}

fn attribute(element: &str, name: &str) -> Option<String> {
    let mut rest = element;
    loop {
        let (before, after) = rest.split_once('=')?;
        let quote = after.trim_start().chars().next()?;
        let value = after.trim_start().strip_prefix(['"', '\''])?;
        let (value, tail) = value.split_once(quote)?;
        if before.split_whitespace().next_back() == Some(name) {
            return Some(unescape(value));
        }
        rest = tail;
    }
}

fn message(element: &str) -> Option<Message> {
    let outgoing = match attribute(element, "type")?.as_str() {
        RECEIVED => false,
        SENT => true,
        _ => return None,
    };
    let number = attribute(element, "address").unwrap_or_default();
    Some(Message {
        time: attribute(element, "date")?.parse::<u64>().ok()? / 1000,
        outgoing,
        read: outgoing || attribute(element, "read").as_deref() != Some("0"),
        number: if number == "null" {
            String::new()
        } else {
            number
        },
        text: attribute(element, "body")?,
        // The cards of another phone
        sim: String::new(),
    })
}

/// True when the text ends outside of quotes.
fn is_complete(element: &[u8]) -> bool {
    let mut open = None;
    for byte in element {
        match open {
            None if matches!(byte, b'"' | b'\'') => open = Some(byte),
            Some(quote) if quote == byte => open = None,
            _ => {}
        }
    }
    open.is_none()
}

/// Reads element by element: a backup with pictures can be larger than the memory.
pub fn read(mut input: impl BufRead) -> io::Result<Vec<Message>> {
    let mut messages = Vec::new();
    let mut element = Vec::new();
    loop {
        element.clear();
        // What precedes the next element: line breaks
        if input.read_until(b'<', &mut element)? == 0 {
            return Ok(messages);
        }
        element.clear();
        loop {
            if input.read_until(b'>', &mut element)? == 0 {
                return Ok(messages);
            }
            if !element.starts_with(b"sms") || is_complete(&element) {
                break;
            }
        }
        if !element.ends_with(b">") {
            // The file was cut off here
            return Ok(messages);
        }
        let text = String::from_utf8_lossy(&element);
        if let Some(attributes) = text.strip_prefix("sms") {
            if attributes.starts_with(|c: char| c.is_ascii_whitespace()) {
                messages.extend(message(attributes));
            }
        }
    }
}

fn is_backup(path: &Path) -> bool {
    const START: u64 = 4096;
    let mut start = Vec::new();
    path.extension().is_some_and(|kind| kind == "xml")
        && File::open(path).is_ok_and(|file| file.take(START).read_to_end(&mut start).is_ok())
        && String::from_utf8_lossy(&start).contains("<smses")
}

/// Backups in these folders, newest first.
pub fn find(folders: &[PathBuf]) -> Vec<(PathBuf, SystemTime)> {
    let mut found: Vec<_> = folders
        .iter()
        .filter_map(|folder| fs::read_dir(folder).ok())
        .flatten()
        .filter_map(|entry| {
            let entry = entry.ok()?;
            let time = entry.metadata().ok()?.modified().ok()?;
            is_backup(&entry.path()).then(|| (entry.path(), time))
        })
        .collect();
    found.sort_by_key(|(_, time)| std::cmp::Reverse(*time));
    found
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sent(time: u64, number: &str, text: &str) -> Message {
        Message {
            time,
            outgoing: true,
            read: true,
            number: number.into(),
            text: text.into(),
            sim: String::new(),
        }
    }

    #[test]
    fn what_is_written_can_be_read() {
        let messages = [
            sent(
                1_767_000_000,
                "+905550000000",
                "a < b > c & \"d\" 'e'\n\tğüş 👋",
            ),
            Message {
                outgoing: false,
                read: false,
                ..sent(5, "BANKA", "")
            },
        ];
        let mut file = Vec::new();
        write(&mut file, &messages).unwrap();
        assert_eq!(read(file.as_slice()).unwrap(), messages);
    }

    #[test]
    fn files_of_the_android_app() {
        let file = r#"<?xml version='1.0' encoding='UTF-8' standalone='yes' ?>
<!-- comment -->
<smses count="4" backup_set="x">
  <sms protocol="0" address="+905550000000" date="1767000000123" type="1" subject="null" body="It's &#55357;&#56395; &#128075; &#x130;&#10;x > y &unknown; 5&6" read="0" contact_name="body=&quot;no&quot;" />
  <mms date="1" address="1"><parts><part ct="image/png" data="AAAA" text="null" /></parts></mms>
  <sms address='1' date='2000' type='2' body='tek "tırnak"' read='1'/>
  <sms address="1" date="3000" type="3" body="draft" read="1" />
  <sms address="1" date="no" type="1" body="damaged" read="1" />
</smses>"#;
        let messages = read(file.as_bytes()).unwrap();
        assert_eq!(messages.len(), 2);
        assert_eq!(messages[0].text, "It's 👋 👋 İ\nx > y &unknown; 5&6");
        assert_eq!((messages[0].time, messages[0].read), (1_767_000_000, false));
        assert_eq!(messages[1], sent(2, "1", "tek \"tırnak\""));
    }

    #[test]
    fn a_file_that_was_cut_off_keeps_its_start() {
        let mut file = Vec::new();
        write(&mut file, &[sent(1, "1", "a"), sent(2, "1", "b")]).unwrap();
        file.truncate(file.len() - 60);
        assert_eq!(read(file.as_slice()).unwrap(), [sent(1, "1", "a")]);
        assert!(read(&b"not xml & \" '"[..]).unwrap().is_empty());
    }

    #[test]
    fn only_message_backups_are_offered() {
        let dir = std::env::temp_dir().join(format!("mobil-backups-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        fs::write(dir.join("calls.xml"), "<calls count=\"1\">").unwrap();
        fs::write(dir.join("sms.txt"), "<smses>").unwrap();
        fs::write(dir.join("sms.xml"), "<?xml ?>\n<smses>").unwrap();
        let found = find(&[dir.clone(), dir.join("missing")]);
        fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found.len(), 1);
        assert!(found[0].0.ends_with("sms.xml"));
    }
}
