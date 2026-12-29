//! Dates the way people write them, turned into the forms the core knows. What could mean two things is not
//! read at all: `3/12/1931` is another day in Prague than in Boston.

use pramen_core::HistoricalDate;

use crate::{language::both, text};

/// Reads `12 March 1931`, `12.3.1931`, `about 1768`, `between 1567 and 1840` and every form of the core.
pub fn read(written: &str) -> Option<HistoricalDate> {
    let written = written.to_lowercase().replace('\u{a0}', " ");
    let written = written.trim().trim_end_matches('.');
    if let Some((from, to)) = span(written) {
        return format!("{}/{}", day(from)?, day(to)?).parse().ok();
    }
    let words = [
        ("about ", "dates.read.about"),
        ("before ", "dates.read.before"),
        ("after ", "dates.read.after"),
        ("", "dates.read.on"),
    ];
    let (how, rest) = words
        .into_iter()
        .find_map(|(how, path)| Some((how, both(path).find_map(|word| after_word(written, word))?)))
        .unwrap_or(("", written));
    format!("{how}{}", day(rest)?).parse().ok()
}

/// The two ends of `between 1567 and 1840`, `1567/1840` or `1567-1840`.
fn span(written: &str) -> Option<(&str, &str)> {
    let pairs: Vec<&str> = both("dates.read.between").collect();
    for pair in pairs.chunks_exact(2) {
        if let Some(inside) = written.strip_prefix(pair[0]) {
            return inside.split_once(pair[1]);
        }
    }
    let year = |s: &str| s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit());
    ["/", "–", "-"]
        .into_iter()
        .filter_map(|dash| written.split_once(dash))
        .map(|(from, to)| (from.trim(), to.trim()))
        .find(|(from, to)| year(from) && year(to))
        .or_else(|| written.split_once('/').filter(|(from, _)| from.len() >= 4))
}

/// What follows `word`, if it is a word of its own or a sign such as `~`.
fn after_word<'a>(written: &'a str, word: &str) -> Option<&'a str> {
    let rest = written.strip_prefix(word)?;
    let apart = !word.ends_with(char::is_alphabetic) || !rest.starts_with(char::is_alphabetic);
    apart.then(|| rest.trim_start_matches('.').trim_start())
}

/// One day, month or year as `1931-03-12`.
fn day(written: &str) -> Option<String> {
    let written = written.trim();
    if written.contains('-') {
        return Some(written.to_owned());
    }
    let words: Vec<&str> = written
        .split(|c: char| c.is_whitespace() || c == '.' || c == ',')
        .filter(|word| !word.is_empty())
        .collect();
    let month = |word: &str| {
        let number = word.parse().ok().filter(|_| written.contains('.'));
        number.or_else(|| text::month(word))
    };
    let day = |word: &str| {
        let digits = word.trim_end_matches(char::is_alphabetic);
        digits.parse::<u8>().ok()
    };
    match words[..] {
        [year] => Some(year.to_owned()),
        [m, year] => Some(format!("{year}-{:02}", month(m)?)),
        // `March 12, 1931`
        [m, d, year] if text::month(m).is_some() => {
            Some(format!("{year}-{:02}-{:02}", month(m)?, day(d)?))
        }
        [d, m, year] => Some(format!("{year}-{:02}-{:02}", month(m)?, day(d)?)),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_what_people_write() {
        for (written, expected) in [
            ("1931", "1931"),
            ("12 March 1931", "1931-03-12"),
            ("12th mar 1931", "1931-03-12"),
            ("March 12, 1931", "1931-03-12"),
            ("12.3.1931", "1931-03-12"),
            ("12. 3. 1931", "1931-03-12"),
            ("3.1931", "1931-03"),
            ("Sept 1931", "1931-09"),
            ("c. 1768", "about 1768"),
            ("~1768", "about 1768"),
            ("circa 1768", "about 1768"),
            ("before March 1700", "before 1700-03"),
            ("after 1700", "after 1700"),
            ("1567-1840", "1567/1840"),
            ("between 1567 and May 1840", "1567/1840-05"),
            ("1931-03", "1931-03"),
        ] {
            let read = read(written).map(|d| d.to_string());
            assert_eq!(read.as_deref(), Some(expected), "{written}");
        }
    }

    #[test]
    fn leaves_alone_what_could_mean_two_things() {
        for written in [
            "",
            "3/12/1931",
            "31.2.1931",
            "12.13.1931",
            "31",
            "1840-1567",
            "Lhota",
            "caesar 1700",
            "12 1931",
        ] {
            assert_eq!(read(written), None, "{written}");
        }
    }

    #[test]
    fn reads_other_languages_and_still_english() {
        crate::language::speak(crate::language::known("cs").unwrap());
        for (written, expected) in [
            ("18. června 1849", "1849-06-18"),
            ("8. červenec 1849", "1849-07-08"),
            ("kolem 1768", "about 1768"),
            ("před březnem 1700", "before 1700-03"),
            ("mezi 1567 a 1840", "1567/1840"),
            ("12 March 1931", "1931-03-12"),
            ("before 1700", "before 1700"),
        ] {
            let read = read(written).map(|d| d.to_string());
            assert_eq!(read.as_deref(), Some(expected), "{written}");
        }
        reads_what_the_interface_shows();
    }

    #[test]
    fn reads_what_the_interface_shows() {
        for date in [
            "1812-10-19",
            "1706-09",
            "about 1768",
            "before 1650",
            "after 1700-05",
            "1567/1840-02",
        ] {
            let date: HistoricalDate = date.parse().unwrap();
            assert_eq!(read(&text::date(date)), Some(date));
        }
    }
}
