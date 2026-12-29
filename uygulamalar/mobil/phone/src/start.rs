//! What the command line asks for.

use crate::ui::View;
use mobil_core::phone;

#[derive(Debug, Clone, PartialEq)]
pub struct Start {
    pub view: View,
    /// Number for the keypad, or the conversation to open
    pub target: String,
    /// Show what the operator said without being asked
    pub operator_text: bool,
}

fn percent_decoded(text: &str) -> String {
    let mut bytes = Vec::with_capacity(text.len());
    let mut rest = text.as_bytes();
    while let Some((&byte, tail)) = rest.split_first() {
        let code = (byte == b'%')
            .then(|| tail.get(..2))
            .flatten()
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        if let Some(code) = code {
            bytes.push(code);
            rest = &tail[2..];
        } else {
            bytes.push(byte);
            rest = tail;
        }
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// `None` for an unknown option. A link never dials by itself: it only fills in the
/// number, so a web page cannot start a call or run a network code.
pub fn parse(arguments: &[String]) -> Option<Start> {
    let start = |view, target: &str| {
        Some(Start {
            view,
            target: target.to_string(),
            operator_text: false,
        })
    };
    let first = arguments.first().map_or("", String::as_str);
    match (first, arguments.get(1)) {
        ("", _) => start(View::Keypad, ""),
        ("--history", _) => start(View::Recents, ""),
        ("--operator-text", _) => start(View::Keypad, "").map(|start| Start {
            operator_text: true,
            ..start
        }),
        ("--messages", _) => start(View::Messages, ""),
        ("--call", _) => start(View::Call, ""),
        ("--conversation", Some(key)) => start(View::Conversation, key),
        _ => {
            let (scheme, rest) = first.split_once(':')?;
            let address = percent_decoded(rest.split(['?', ';']).next().unwrap_or_default());
            let number = phone::normalize(&address).unwrap_or_default();
            match scheme.to_ascii_lowercase().as_str() {
                "tel" => start(View::Keypad, &number),
                "sms" | "smsto" if number.is_empty() => start(View::Messages, ""),
                "sms" | "smsto" => start(View::Conversation, &phone::key(&number)),
                _ => None,
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn options_and_links() {
        let run = |arguments: &[&str]| {
            let arguments: Vec<String> = arguments.iter().map(ToString::to_string).collect();
            parse(&arguments).map(|start| (start.view, start.target))
        };
        assert_eq!(run(&[]), Some((View::Keypad, String::new())));
        assert_eq!(run(&["--call"]), Some((View::Call, String::new())));
        assert_eq!(
            run(&["--conversation", "BANKA"]),
            Some((View::Conversation, "BANKA".into()))
        );
        let asked = |argument: &str| parse(&[argument.to_string()]).unwrap().operator_text;
        assert!(asked("--operator-text"));
        assert!(!asked("--messages"));
        assert_eq!(run(&["--conversation"]), None);
        assert_eq!(run(&["--what"]), None);
        assert_eq!(
            run(&["tel:+90%20555-000-00-00;ext=1"]),
            Some((View::Keypad, "+905550000000".into()))
        );
        assert_eq!(
            run(&["tel:%2A123%23"]),
            Some((View::Keypad, "*123#".into()))
        );
        assert_eq!(
            run(&["tel:javascript"]),
            Some((View::Keypad, String::new()))
        );
        assert_eq!(
            run(&["sms:05550000000?body=x"]),
            Some((View::Conversation, "+905550000000".into()))
        );
        assert_eq!(run(&["https://example.org"]), None);
        assert_eq!(run(&["tel:%"]), Some((View::Keypad, String::new())));
    }
}
