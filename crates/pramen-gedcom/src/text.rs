//! From the bytes of a file to text.
//!
//! Files say how they are encoded, and are often wrong. What is valid UTF-8 beyond ASCII is UTF-8, whatever the
//! header says; the header decides about the rest. "ANSI" means whatever Windows used where the file was
//! written, which only the letters themselves can tell.

use std::borrow::Cow;

use encoding_rs::{Encoding, UTF_16BE, UTF_16LE, WINDOWS_1250, WINDOWS_1252};
use unicode_normalization::{UnicodeNormalization as _, is_nfc};

use crate::ReadError;

/// Text of a file and how it was read.
#[derive(Debug)]
pub struct Decoded {
    pub text: String,
    pub encoding: String,
    /// The file did not say clearly, so the names deserve a look.
    pub guessed: bool,
    /// Characters that could not be read.
    pub broken: usize,
}

/// Whether "ANSI" text is rather Windows-1250 (Central Europe) than Windows-1252 (the West). The codes are
/// the same, but `ř` in one is `ø` in the other, so words vote.
fn is_central_european(bytes: &[u8]) -> bool {
    let (mut central, mut western) = (0, 0);
    for word in bytes.split(|b| b.is_ascii() && !b.is_ascii_alphabetic()) {
        let has = |set: &[u8]| word.iter().any(|b| set.contains(b));
        // ť Ť ź Ź ł Ł ą ľ, which are signs or nothing in the West, and š ž, which are rare there.
        let letters = has(b"\x9D\x8D\x9F\x8F\xB3\xA3\xB9\xBE\x9A\x8A\x9E\x8E");
        // ř ě č ů ň ď beside á í ý: no Western language has ø ì è ù ò ï in one word with them.
        let caron = has(b"\xF8\xD8\xEC\xCC\xE8\xC8\xF9\xD9\xF2\xD2\xEF\xCF");
        if letters || caron && has(b"\xE1\xC1\xED\xCD\xFD\xDD") {
            central += 1;
        } else if caron || has(b"\xE5\xC5\xE6\xC6\xE0\xE3\xEA\xF1") {
            western += 1;
        }
    }
    // Many Czech words, such as Kučera, look Western by themselves; hardly any do it the other way round.
    central * 4 > western
}

/// Decodes a file. `wanted` overrides what the file says about itself.
pub fn decode(bytes: &[u8], wanted: Option<&str>) -> Result<Decoded, ReadError> {
    let declared = declared(bytes);
    let name = wanted.map_or_else(|| declared.clone(), str::to_uppercase);
    let done = |(text, encoding, broken): (String, &str, usize), guessed| {
        // Letters composed of two characters would not be found by search.
        let text = if is_nfc(&text) {
            text
        } else {
            text.nfc().collect()
        };
        Ok(Decoded {
            text,
            encoding: encoding.to_owned(),
            guessed,
            broken,
        })
    };
    if wanted.is_none() {
        if let Some((encoding, _)) = Encoding::for_bom(bytes) {
            return done(with(encoding, bytes), false);
        }
        match bytes {
            [b'0', 0, ..] => return done(with(UTF_16LE, bytes), false),
            [0, b'0', ..] => return done(with(UTF_16BE, bytes), false),
            _ => {}
        }
        if let Ok(text) = std::str::from_utf8(bytes) {
            return done((text.to_owned(), "UTF-8", 0), false);
        }
    }
    let name = name.replace(['_', ' '], "-");
    match name.as_str() {
        "ANSEL" => done(ansel(bytes), false),
        "" | "ANSI" | "ASCII" | "WINDOWS" | "ANSI-WINDOWS" => {
            let encoding = if is_central_european(bytes) {
                WINDOWS_1250
            } else {
                WINDOWS_1252
            };
            done(with(encoding, bytes), true)
        }
        other => {
            let label = match other {
                "UTF8" | "UNICODE" => "UTF-8",
                "CP1250" => "WINDOWS-1250",
                "CP1252" | "LATIN1" => "WINDOWS-1252",
                other => other,
            };
            let encoding = Encoding::for_label(label.as_bytes())
                .ok_or_else(|| ReadError::Encoding(name.clone()))?;
            done(with(encoding, bytes), false)
        }
    }
}

fn with(encoding: &'static Encoding, bytes: &[u8]) -> (String, &'static str, usize) {
    let (text, used, broken) = encoding.decode(bytes);
    let broken = if broken {
        text.matches('\u{FFFD}').count()
    } else {
        0
    };
    (text.into_owned(), used.name(), broken)
}

/// The encoding named in the header, in capitals. The header itself is ASCII in every encoding but UTF-16.
fn declared(bytes: &[u8]) -> String {
    let head = String::from_utf8_lossy(&bytes[..bytes.len().min(1 << 14)]);
    let mut lines = head.split(['\n', '\r']).map(str::trim);
    let name = lines.find_map(|line| line.strip_prefix("1 CHAR "));
    name.unwrap_or_default().trim().to_uppercase()
}

/// ANSEL as the GEDCOM 5.5.1 standard defines it: accents come before the letter they belong to.
fn ansel(bytes: &[u8]) -> (String, &'static str, usize) {
    let mut out = String::with_capacity(bytes.len() + bytes.len() / 8);
    let mut accents: Vec<char> = Vec::new();
    let mut broken = 0;
    for &byte in bytes {
        if let Some(accent) = accent(byte) {
            // Nobody writes more than a few on one letter; a file full of them is not text.
            if accents.len() < 4 {
                accents.push(accent);
            } else {
                broken += 1;
            }
            continue;
        }
        let letter = if byte.is_ascii() {
            byte as char
        } else {
            letter(byte).unwrap_or_else(|| {
                broken += 1;
                '\u{FFFD}'
            })
        };
        if letter.is_control() {
            // The end of a line; an accent there has lost its letter.
            broken += accents.len();
            accents.clear();
        }
        out.push(letter);
        out.extend(accents.drain(..));
    }
    (out, "ANSEL", broken)
}

const fn accent(byte: u8) -> Option<char> {
    Some(match byte {
        0xE0 => '\u{309}',
        0xE1 => '\u{300}',
        0xE2 => '\u{301}',
        0xE3 => '\u{302}',
        0xE4 => '\u{303}',
        0xE5 => '\u{304}',
        0xE6 => '\u{306}',
        0xE7 => '\u{307}',
        0xE8 => '\u{308}',
        0xE9 => '\u{30C}',
        0xEA => '\u{30A}',
        0xEB => '\u{FE20}',
        0xEC => '\u{FE21}',
        0xED => '\u{315}',
        0xEE => '\u{30B}',
        0xEF => '\u{310}',
        0xF0 => '\u{327}',
        0xF1 => '\u{328}',
        0xF2 => '\u{323}',
        0xF3 => '\u{324}',
        0xF4 => '\u{325}',
        0xF5 => '\u{333}',
        0xF6 => '\u{332}',
        0xF7 => '\u{326}',
        0xF8 => '\u{31C}',
        0xF9 => '\u{32E}',
        0xFA => '\u{FE22}',
        0xFB => '\u{FE23}',
        0xFC => '\u{338}',
        0xFE => '\u{313}',
        _ => return None,
    })
}

const fn letter(byte: u8) -> Option<char> {
    Some(match byte {
        0xA1 => 'Ł',
        0xA2 => 'Ø',
        0xA3 => 'Đ',
        0xA4 => 'Þ',
        0xA5 => 'Æ',
        0xA6 => 'Œ',
        0xA7 => 'ʹ',
        0xA8 => '·',
        0xA9 => '♭',
        0xAA => '®',
        0xAB => '±',
        0xAC => 'Ơ',
        0xAD => 'Ư',
        0xAE => 'ʼ',
        0xB0 => 'ʻ',
        0xB1 => 'ł',
        0xB2 => 'ø',
        0xB3 => 'đ',
        0xB4 => 'þ',
        0xB5 => 'æ',
        0xB6 => 'œ',
        0xB7 => 'ʺ',
        0xB8 => 'ı',
        0xB9 => '£',
        0xBA => 'ð',
        0xBC => 'ơ',
        0xBD => 'ư',
        0xBE => '□',
        0xBF => '■',
        0xC0 => '°',
        0xC1 => 'ℓ',
        0xC2 => '℗',
        0xC3 => '©',
        0xC4 => '♯',
        0xC5 => '¿',
        0xC6 => '¡',
        0xC7 | 0xCF => 'ß',
        0xC8 => '€',
        0xCD => 'e',
        0xCE => 'o',
        _ => return None,
    })
}

/// Text without the control characters GEDCOM forbids.
pub fn clean(text: &str) -> Cow<'_, str> {
    let banned = |c: char| c.is_control() && !matches!(c, '\n' | '\r' | '\t');
    if text.contains(banned) {
        Cow::Owned(text.replace(banned, ""))
    } else {
        Cow::Borrowed(text)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read(bytes: &[u8]) -> (String, String, bool) {
        let decoded = decode(bytes, None).unwrap();
        (decoded.text, decoded.encoding, decoded.guessed)
    }

    fn name(declared: &str, name: &[u8]) -> (String, String, bool) {
        let mut bytes = format!("0 HEAD\n1 CHAR {declared}\n0 ").into_bytes();
        bytes.extend(name);
        let (text, encoding, guessed) = read(&bytes);
        let last = text.split("\n0 ").last().unwrap().to_owned();
        (last, encoding, guessed)
    }

    #[test]
    fn what_is_utf8_is_read_as_such_whatever_it_claims() {
        for claim in ["UTF-8", "ANSEL", "ANSI", "ASCII"] {
            let (text, encoding, guessed) = name(claim, "Dvořák".as_bytes());
            assert_eq!(
                (text.as_str(), encoding.as_str(), guessed),
                ("Dvořák", "UTF-8", false)
            );
        }
        assert_eq!(read("\u{FEFF}0 HEAD".as_bytes()).0, "0 HEAD");
        // Decomposed letters, as macOS writes them.
        assert_eq!(name("UTF-8", "Dvor\u{30C}a\u{301}k".as_bytes()).0, "Dvořák");
    }

    #[test]
    fn utf16_with_and_without_mark() {
        let text = "0 HEAD\n1 NOTE Dvořák";
        for mark in ["\u{FEFF}", ""] {
            let units: Vec<u16> = format!("{mark}{text}").encode_utf16().collect();
            let little: Vec<u8> = units.iter().flat_map(|u| u.to_le_bytes()).collect();
            let big: Vec<u8> = units.iter().flat_map(|u| u.to_be_bytes()).collect();
            assert_eq!(read(&little).0, text);
            assert_eq!(read(&big).0, text);
        }
    }

    #[test]
    fn ansel_accents_move_behind_their_letter() {
        // Dvořák, Jiří, Růžena, Łódź, Müller, Weiß
        for (bytes, expected) in [
            (&b"Dvo\xE9r\xE2ak"[..], "Dvořák"),
            (b"Ji\xE9r\xE2i", "Jiří"),
            (b"R\xEAu\xE9zena", "Růžena"),
            (b"\xA1\xE2od\xE2z", "Łódź"),
            (b"M\xE8uller", "Müller"),
            (b"Wei\xCF", "Weiß"),
        ] {
            assert_eq!(name("ANSEL", bytes).0, expected);
        }
    }

    #[test]
    fn ansi_is_told_apart_by_its_letters() {
        assert_eq!(
            name("ANSI", b"R\xF9\x9Eena Dvo\xF8\xE1k"),
            ("Růžena Dvořák".to_owned(), "windows-1250".to_owned(), true)
        );
        assert_eq!(name("ANSI", b"M\xFCller, S\xF8ren").0, "Müller, Søren");
        assert_eq!(name("ANSI", b"Dvo\xF8\xE1k, Ku\xE8era").0, "Dvořák, Kučera");
        let danish = b"S\xF8ren J\xF8rgensen, B\xF8rge, \xC5se, Bj\xF8rn \x8Aimek";
        assert_eq!(
            name("ANSI", danish).0,
            "Søren Jørgensen, Børge, Åse, Bjørn Šimek"
        );
        assert_eq!(name("WINDOWS-1250", b"Dvo\xF8\xE1k").0, "Dvořák");
    }

    #[test]
    fn an_unknown_encoding_is_refused_rather_than_garbled() {
        let bytes = b"0 HEAD\n1 CHAR IBMPC\n0 Dvo\xFD\xA0k";
        let error = decode(bytes, None).unwrap_err().to_string();
        assert!(
            error.contains("IBMPC") && error.contains("iconv"),
            "{error}"
        );
        assert_eq!(decode(bytes, Some("windows-1250")).unwrap().broken, 0);
    }
}
