//! Dates of GEDCOM and dates of pramen.
//!
//! Reading keeps the original text whenever the date says less, or something else, than the text did.

use pramen_core::{HistoricalDate, date::PartialDate};

use crate::{
    Version,
    calendar::{self, Days, REFORM},
};

const MONTHS: [&str; 12] = [
    "JANUARY",
    "FEBRUARY",
    "MARCH",
    "APRIL",
    "MAY",
    "JUNE",
    "JULY",
    "AUGUST",
    "SEPTEMBER",
    "OCTOBER",
    "NOVEMBER",
    "DECEMBER",
];

/// What a date says.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Reading {
    pub date: Option<HistoricalDate>,
    /// The text as written, if `date` does not say all of it.
    pub text: String,
    /// It lasted from one date to the other, rather than happening at an unknown time between them.
    pub period: bool,
}

/// First and last day a date without qualifier can mean, and whether that says all it said.
struct Point {
    first: PartialDate,
    last: PartialDate,
    exact: bool,
}

pub fn read(value: &str) -> Reading {
    let value = value.trim();
    if value.is_empty() {
        return Reading::default();
    }
    // An interpreted date, `INT 1850 (the year of the flood)`, or a phrase alone.
    let (stated, phrase) = value.split_once('(').unwrap_or((value, ""));
    let stated = stated
        .to_uppercase()
        .replace("@#DFRENCH R@", " FRENCH_R ")
        .replace("@#D", " ")
        .replace('@', " ");
    let words: Vec<&str> = stated
        .split_whitespace()
        .map(|w| w.trim_end_matches(['.', ',']))
        .filter(|w| !w.is_empty())
        .collect();
    let Some((date, exact, period)) = qualified(&words) else {
        return Reading {
            text: if value.starts_with('(') {
                phrase.trim_end_matches(')').to_owned()
            } else {
                value.to_owned()
            },
            ..Reading::default()
        };
    };
    Reading {
        date: Some(date),
        text: if exact {
            phrase.trim_end_matches(')').to_owned()
        } else {
            value.to_owned()
        },
        period,
    }
}

/// The date, whether it says all the words say, and whether it is a period.
fn qualified(words: &[&str]) -> Option<(HistoricalDate, bool, bool)> {
    use HistoricalDate::{About, After, Before, Between, On};
    let (first, rest) = words.split_first()?;
    let split = |word: &str| {
        let at = rest.iter().position(|w| *w == word)?;
        Some((&rest[..at], &rest[at + 1..]))
    };
    let range = |from: Point, to: Point| {
        let exact = from.exact && to.exact;
        let date = Between(from.first, to.last);
        // Written the wrong way round, the order is of no use, but both dates are.
        match date.to_string().parse() {
            Ok(date) => (date, exact),
            Err(_) => (Between(to.first, from.last), false),
        }
    };
    Some(match *first {
        "ABT" | "ABOUT" | "CA" | "CIRCA" | "C" | "EST" | "CAL" => {
            let p = point(rest)?;
            let exact = p.exact && !matches!(*first, "EST" | "CAL");
            (About(p.first), exact, false)
        }
        "BEF" | "BEFORE" => point(rest).map(|p| (Before(p.first), p.exact, false))?,
        "AFT" | "AFTER" => point(rest).map(|p| (After(p.last), p.exact, false))?,
        "BET" | "BETWEEN" => {
            let (from, to) = split("AND")?;
            let (date, exact) = range(point(from)?, point(to)?);
            (date, exact, false)
        }
        "FROM" => match split("TO") {
            Some((from, to)) => {
                let (date, exact) = range(point(from)?, point(to)?);
                (date, exact, true)
            }
            None => (After(point(rest)?.last), false, true),
        },
        "TO" => (Before(point(rest)?.first), false, true),
        "INT" => (on(&point(rest)?), true, false),
        _ => {
            if let [.., last] = words
                && let Some(year) = last.strip_suffix('?')
            {
                let mut words = words.to_vec();
                *words.last_mut()? = year;
                return Some((About(point(&words)?.first), false, false));
            }
            let p = point(words)?;
            let date = on(&p);
            (date, p.exact && matches!(date, On(_)), false)
        }
    })
}

fn on(point: &Point) -> HistoricalDate {
    if point.first == point.last {
        HistoricalDate::On(point.first)
    } else {
        HistoricalDate::Between(point.first, point.last)
    }
}

/// One date without qualifier: `[calendar] [[day] month] year`.
fn point(words: &[&str]) -> Option<Point> {
    let (calendar, words) = match words.split_first()? {
        (name @ &("GREGORIAN" | "JULIAN" | "FRENCH_R" | "HEBREW"), rest) => (*name, rest),
        _ => ("", words),
    };
    let (day, month, year) = match words {
        [one] => return year_or_digits(one, calendar),
        [month, year] => (None, *month, *year),
        [day, month, year] => (Some(day.parse::<u8>().ok()?), *month, *year),
        _ => return None,
    };
    if let "FRENCH_R" | "HEBREW" = calendar {
        return other_calendar(calendar, day, Some(month), year);
    }
    let named = |name: &&str| month.len() >= 3 && name.starts_with(month);
    let month = u8::try_from(MONTHS.iter().position(named)? + 1).ok()?;
    let (first, second) = years(year)?;
    // `11 FEB 1731/32`: the year began in March there, so we would say 1732.
    let year = second.filter(|_| month <= 3).unwrap_or(first);
    let exact = second.is_none();
    let date = PartialDate {
        year,
        month: Some(month),
        day,
    };
    if !is_valid(date) {
        // There is no such day, but the month is still worth something.
        let date = PartialDate { day: None, ..date };
        return Some(Point {
            first: date,
            last: date,
            exact: false,
        });
    }
    if calendar == "JULIAN" {
        return Some(julian(date, exact));
    }
    Some(Point {
        first: date,
        last: date,
        exact,
    })
}

/// Before the reform the day is kept as everybody wrote it; after it, the calendar makes a difference.
fn julian(date: PartialDate, exact: bool) -> Point {
    let after_reform = (date.year, date.month.unwrap_or(1), date.day.unwrap_or(1)) >= REFORM;
    let (date, exact) = match (date.month, date.day) {
        (Some(month), Some(day)) if after_reform => {
            let number = calendar::julian(date.year, month.into(), day.into());
            (calendar::gregorian(number), false)
        }
        _ => (date, exact && !after_reform),
    };
    Point {
        first: date,
        last: date,
        exact,
    }
}

fn other_calendar(name: &str, day: Option<u8>, month: Option<&str>, year: &str) -> Option<Point> {
    type Convert = fn(i32, Option<i32>, Option<i32>) -> Days;
    let (months, convert): (_, Convert) = if name == "HEBREW" {
        (calendar::HEBREW, calendar::hebrew)
    } else {
        (calendar::FRENCH, calendar::french)
    };
    let month = match month {
        Some(month) => {
            let at = months.iter().position(|m| *m == month)?;
            Some(i32::try_from(at).ok()?)
        }
        None => None,
    };
    let (first, last) = convert(year.parse().ok()?, month, day.map(i32::from))?;
    Some(Point {
        first: calendar::gregorian(first),
        last: calendar::gregorian(last),
        exact: false,
    })
}

/// A single word: `1850`, `1731/32`, or a date in digits as programs should not write but do.
fn year_or_digits(word: &str, calendar: &str) -> Option<Point> {
    if let "FRENCH_R" | "HEBREW" = calendar {
        return other_calendar(calendar, None, None, word);
    }
    let whole = |year, month, day| {
        let date = PartialDate { year, month, day };
        is_valid(date).then_some(date)
    };
    if let Some((first, second)) = years(word) {
        return Some(Point {
            first: whole(first, None, None)?,
            last: whole(second.unwrap_or(first), None, None)?,
            exact: second.is_none(),
        });
    }
    let date = if let Ok(date) = word.parse::<PartialDate>() {
        date
    } else {
        let parts: Vec<&str> = word.split(['.', '/', '-']).collect();
        let [a, b, year] = parts[..] else {
            return None;
        };
        let (year, _) = years(year).filter(|_| year.len() == 4)?;
        let (a, b) = (a.parse::<u8>().ok()?, b.parse::<u8>().ok()?);
        // 5.3.1850 is the fifth of March; 5/3/1850 depends on the country, so only the year is sure.
        let ordered = match (a > 12, b > 12, word.contains('.')) {
            (_, false, true) | (true, false, _) => whole(year, Some(b), Some(a)),
            (false, true, false) => whole(year, Some(a), Some(b)),
            _ => None,
        };
        ordered.or_else(|| whole(year, None, None))?
    };
    Some(Point {
        first: date,
        last: date,
        exact: date.day.is_some() && !word.contains('/'),
    })
}

/// `1850`, or both years of `1731/32`. Two digits alone could be any century.
fn years(word: &str) -> Option<(i32, Option<i32>)> {
    let number = |text: &str| -> Option<i32> {
        let digits = (1..=4).contains(&text.len()) && text.bytes().all(|b| b.is_ascii_digit());
        digits.then(|| text.parse().ok())?
    };
    let century = |year: &i32| *year >= 100;
    let Some((first, second)) = word.split_once('/') else {
        return Some((number(word).filter(century)?, None));
    };
    let first = number(first).filter(century)?;
    let unit = 10_i32.checked_pow(u32::try_from(second.len()).ok()?)?;
    let follows = number(second)? == (first + 1) % unit;
    follows.then_some((first, Some(first + 1)))
}

fn is_valid(date: PartialDate) -> bool {
    date.to_string().parse::<PartialDate>().is_ok()
}

/// A date as GEDCOM writes it. `period` tells a range that lasted from one in which something happened.
pub fn write(date: HistoricalDate, period: bool, version: Version) -> String {
    let one = |d: PartialDate| single(d, version);
    match date {
        HistoricalDate::On(d) => one(d),
        HistoricalDate::About(d) => format!("ABT {}", one(d)),
        HistoricalDate::Before(d) => format!("BEF {}", one(d)),
        HistoricalDate::After(d) => format!("AFT {}", one(d)),
        HistoricalDate::Between(a, b) if period => format!("FROM {} TO {}", one(a), one(b)),
        HistoricalDate::Between(a, b) => format!("BET {} AND {}", one(a), one(b)),
    }
}

/// A date as a period, the only form allowed for what a source covers.
pub fn write_period(date: HistoricalDate, version: Version) -> String {
    let one = |d: PartialDate| single(d, version);
    match date {
        HistoricalDate::On(d) | HistoricalDate::About(d) => {
            format!("FROM {} TO {}", one(d), one(d))
        }
        HistoricalDate::Before(d) => format!("TO {}", one(d)),
        HistoricalDate::After(d) => format!("FROM {}", one(d)),
        HistoricalDate::Between(a, b) => format!("FROM {} TO {}", one(a), one(b)),
    }
}

fn single(date: PartialDate, version: Version) -> String {
    let PartialDate { year, month, day } = date;
    let Some(month) = month else {
        return year.to_string();
    };
    let name = &MONTHS[usize::from(month.clamp(1, 12)) - 1][..3];
    let day_text = day.map_or_else(String::new, |day| format!("{day} "));
    // Without a calendar the date would claim to be Gregorian, which did not exist yet.
    let before_reform = (year, month, day.unwrap_or(1)) < REFORM;
    let only_julian = month == 2 && day == Some(29) && year % 100 == 0 && year % 400 != 0;
    let calendar = match version {
        _ if !before_reform && !only_julian => "",
        Version::V551 => "@#DJULIAN@ ",
        Version::V7 => "JULIAN ",
    };
    format!("{calendar}{day_text}{name} {year}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dates_that_say_everything() {
        for (gedcom, expected) in [
            ("19 OCT 1812", "1812-10-19"),
            ("SEP 1706", "1706-09"),
            ("1887", "1887"),
            ("ABT 1768", "about 1768"),
            ("BEF 3 MAR 1650", "before 1650-03-03"),
            ("AFT 1700", "after 1700"),
            ("BET 1567 AND 1840", "1567/1840"),
            ("BET MAR 1850 AND 2 APR 1850", "1850-03/1850-04-02"),
            ("@#DGREGORIAN@ 1 JAN 1900", "1900-01-01"),
            ("@#DJULIAN@ 5 MAR 1567", "1567-03-05"),
            ("JULIAN 5 MAR 1567", "1567-03-05"),
            ("Abt. June 1850", "about 1850-06"),
            ("Sept 1850", "1850-09"),
            ("1850-03-05", "1850-03-05"),
            ("5.3.1850", "1850-03-05"),
            ("13-3-1850", "1850-03-13"),
        ] {
            let read = read(gedcom);
            let date = read.date.map(|d| d.to_string());
            assert_eq!(date.as_deref(), Some(expected), "{gedcom}");
            assert_eq!(read.text, "", "{gedcom}");
        }
    }

    #[test]
    fn dates_that_said_more_keep_their_text() {
        for (gedcom, expected) in [
            ("CAL 3 MAR 1820", "about 1820-03-03"),
            ("EST 1820", "about 1820"),
            ("1850?", "about 1850"),
            ("11 FEB 1731/32", "1732-02-11"),
            ("11 FEB 1699/00", "1700-02-11"),
            ("24 DEC 1731/32", "1731-12-24"),
            ("1903/4", "1903/1904"),
            ("@#DJULIAN@ 25 OCT 1917", "1917-11-07"),
            ("@#DJULIAN@ 29 FEB 1700", "1700-03-11"),
            ("@#DFRENCH R@ 18 BRUM 8", "1799-11-09"),
            ("FRENCH_R 2", "1793-09-22/1794-09-21"),
            ("@#DHEBREW@ 15 NSN 5784", "2024-04-23"),
            ("ABT HEBREW 5784", "about 2023-09-16"),
            ("BET 1850 AND 1840", "1840/1850"),
            ("31 FEB 1850", "1850-02"),
            ("5/3/1850", "1850"),
            ("FROM 1900", "after 1900"),
            ("TO 1910", "before 1910"),
        ] {
            let read = read(gedcom);
            let date = read.date.map(|d| d.to_string());
            assert_eq!(date.as_deref(), Some(expected), "{gedcom}");
            assert_eq!(read.text, gedcom);
        }
    }

    #[test]
    fn what_is_not_understood_is_not_guessed() {
        for text in [
            "44 B.C.",
            "JULIAN 15 MAR 44 BCE",
            "vor 1850",
            "12 MAR 85",
            "@#DROMAN@ 1 JAN 700",
            "BET 1850",
            "UNKNOWN",
            "1850/1870",
            "99999",
            "@#DHEBREW@ 31 TSH 5784",
            "40 40 40",
            "ABT",
            "@",
        ] {
            assert_eq!(read(text).date, None, "{text}");
            assert_eq!(read(text).text, text);
        }
        assert_eq!(read(" "), Reading::default());
        assert_eq!(read("(Easter Monday)").text, "Easter Monday");
        let interpreted = read("INT 1850 (the year of the flood)");
        assert_eq!(
            interpreted.date.map(|d| d.to_string()).as_deref(),
            Some("1850")
        );
        assert_eq!(interpreted.text, "the year of the flood");
    }

    #[test]
    fn written_dates_are_read_back() {
        for text in [
            "1812-10-19",
            "1706-09",
            "1887",
            "about 1768-02",
            "before 1650",
            "after 1700-12-31",
            "1567/1840",
            "1567-03-05",
            "1582-10-15",
            "1582-10-04/1700-03-01",
            "0987",
        ] {
            let date: HistoricalDate = text.parse().unwrap();
            for version in [Version::V551, Version::V7] {
                for period in [false, true] {
                    let written = write(date, period, version);
                    let read = read(&written);
                    assert_eq!(
                        (read.date, read.text.as_str()),
                        (Some(date), ""),
                        "{written}"
                    );
                    assert_eq!(read.period, period && text.contains('/'));
                }
            }
        }
        let leap = "1700-02-29".parse().unwrap();
        assert_eq!(write(leap, false, Version::V7), "JULIAN 29 FEB 1700");
    }
}
