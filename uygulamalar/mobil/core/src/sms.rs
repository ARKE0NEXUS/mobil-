//! How many SMS parts a text needs (3GPP TS 23.038 and 23.040).

/// GSM 7-bit default alphabet, without the escape character
const BASIC: &str = "@£$¥èéùìòÇ\nØø\rÅåΔ_ΦΓΛΩΠΨΣΘΞÆæßÉ !\"#¤%&'()*+,-./0123456789:;<=>?\
    ¡ABCDEFGHIJKLMNOPQRSTUVWXYZÄÖÑÜ§¿abcdefghijklmnopqrstuvwxyzäöñüà";
/// Sent as two characters
const EXTENDED: &str = "\u{c}^{}\\[~]|€";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Size {
    pub parts: usize,
    /// Characters that still fit into the last part
    pub left: usize,
}

fn gsm_length(text: &str) -> Option<usize> {
    text.chars()
        .map(|c| {
            if BASIC.contains(c) {
                Some(1)
            } else {
                EXTENDED.contains(c).then_some(2)
            }
        })
        .sum()
}

/// One character outside the basic alphabet (such as ş, ğ, ı or an emoji) halves the room.
pub fn size(text: &str) -> Size {
    let (length, single, multi) = match gsm_length(text) {
        Some(length) => (length, 160, 153),
        None => (text.encode_utf16().count(), 70, 67),
    };
    let (parts, room) = if length <= single {
        (1, single)
    } else {
        let parts = length.div_ceil(multi);
        (parts, parts * multi)
    };
    Size {
        parts,
        left: room - length,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn counts_parts() {
        let of = |text: &str| {
            let size = size(text);
            (size.parts, size.left)
        };
        assert_eq!(BASIC.chars().count(), 127);
        assert_eq!(of(""), (1, 160));
        assert_eq!(of(&"a".repeat(160)), (1, 0));
        assert_eq!(of(&"a".repeat(161)), (2, 145));
        assert_eq!(of("€"), (1, 158));
        assert_eq!(of("ş"), (1, 69));
        assert_eq!(of(&"ı".repeat(71)), (2, 63));
        assert_eq!(of("👋"), (1, 68));
    }
}
