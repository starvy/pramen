//! Matching of names across centuries of spelling.
//!
//! One Czech family may appear as Dvořák, Dworzak and Dwořaková, depending on the clerk and the language.
//! The rules cover Slavic and German spellings; other names match by [`fold`], without case and accents.
//! [`key`] reduces a name to the consonants that survive, so such spellings compare equal. It is meant
//! for *finding* candidates and errs on the side of too many matches; it never decides identity.

/// Lower case without diacritics; for plain substring search.
pub fn fold(text: &str) -> String {
    text.chars()
        .flat_map(char::to_lowercase)
        .map(|c| match c {
            'á' | 'ä' | 'â' | 'à' | 'ą' | 'ã' | 'å' | 'ă' | 'ā' => 'a',
            'č' | 'ć' | 'ç' => 'c',
            'ď' | 'đ' | 'ð' => 'd',
            'é' | 'ě' | 'è' | 'ê' | 'ę' | 'ë' | 'ē' | 'ė' => 'e',
            'ğ' | 'ģ' => 'g',
            'í' | 'î' | 'ï' | 'ì' | 'ı' | 'ī' | 'į' => 'i',
            'ķ' => 'k',
            'ľ' | 'ĺ' | 'ł' | 'ļ' => 'l',
            'ň' | 'ń' | 'ñ' | 'ņ' => 'n',
            'ó' | 'ö' | 'ô' | 'ő' | 'ò' | 'õ' | 'ø' | 'ō' => 'o',
            'ř' | 'ŕ' => 'r',
            'š' | 'ś' | 'ß' | 'ş' | 'ș' => 's',
            'ť' | 'ţ' | 'ț' => 't',
            'ú' | 'ů' | 'ü' | 'ű' | 'ù' | 'ū' | 'ų' => 'u',
            'ý' | 'ÿ' => 'y',
            'ž' | 'ź' | 'ż' => 'z',
            other => other,
        })
        .collect()
}

/// Spelling-independent key of a single name. Empty if nothing distinctive is left.
pub fn key(name: &str) -> String {
    let mut s: String = fold(name)
        .chars()
        .filter(char::is_ascii_lowercase)
        .collect();
    // Feminine surnames: Nováková -> Novák, Černá -> Černý. The bare vowel is dropped below.
    let stem = s.strip_suffix("ova").or_else(|| s.strip_suffix("owa"));
    if let Some(stem) = stem.filter(|stem| stem.len() > 2) {
        s = stem.to_owned();
    }
    // Longest digraphs first: German and pre-reform Czech spellings of one sound.
    for (from, to) in [
        ("tsch", "c"),
        ("sch", "s"),
        ("cz", "c"),
        ("rz", "r"),
        ("sz", "s"),
        ("ch", "h"),
        ("ck", "k"),
        ("th", "t"),
        ("ph", "f"),
        ("dt", "t"),
        ("qu", "kv"),
    ] {
        s = s.replace(from, to);
    }

    let mut out = String::with_capacity(s.len());
    let letters: Vec<char> = s.chars().collect();
    for (i, &c) in letters.iter().enumerate() {
        let next = letters.get(i + 1);
        let mapped = match c {
            'w' => 'v',
            'z' => 's',
            // Latin and German c before a, o, u sounds like k: Carolus, Karel.
            'c' if matches!(next, Some('a' | 'o' | 'u')) => 'k',
            // Old Czech wrote j as g or y, and all of them come and go: Hogda, Hojda.
            'g' if matches!(next, Some('n' | 'i' | 'e')) => continue,
            'a' | 'e' | 'i' | 'j' | 'o' | 'u' | 'y' if i > 0 => continue,
            'j' | 'y' => 'i',
            other => other,
        };
        if !out.ends_with(mapped) {
            out.push(mapped);
        }
    }
    out
}

/// Whether two names may be spellings of the same one.
pub fn matches(a: &str, b: &str) -> bool {
    let (ka, kb) = (key(a), key(b));
    !ka.is_empty() && ka == kb
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spellings_of_one_name_match() {
        for group in [
            &["Novák", "Nowak", "Nováková", "Nowakowa"][..],
            &["Dvořák", "Dworzak", "Dvořáková"],
            &["Černý", "Czerny", "Tscherny", "Černá"],
            &["Petr", "Peter", "Petrová"],
            &["Šimek", "Schimek", "Schimmek", "Šimková"],
            &["Müller", "Miller", "Müllerová"],
            &["Růžička", "Ruzicka", "Ruschitschka", "Ružičková"],
            &["Procházka", "Prochaska"],
            &["Karel", "Carel"],
        ] {
            for other in group {
                assert!(matches(group[0], other), "{} / {other}", group[0]);
            }
        }
    }

    #[test]
    fn different_names_stay_apart() {
        for (a, b) in [
            ("Novák", "Dvořák"),
            ("Petr", "Petr-Král"),
            ("Kolář", "Kryl"),
            ("Anna", "Jan"),
            ("Václav", "Vincenc"),
            ("Josef", "Josefa Marie"),
        ] {
            assert!(!matches(a, b), "{a} / {b}");
        }
    }

    #[test]
    fn empty_names_match_nothing() {
        assert!(!matches("", ""));
        assert!(!matches("?", "?"));
    }
}
