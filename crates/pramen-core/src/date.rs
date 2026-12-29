//! Dates as historical records give them: partial, approximate or open-ended.
//!
//! Text form: `1812-10-19`, `1706-09`, `1887`, `about 1768`, `before 1650`, `after 1700`, `1567/1840`.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

/// How far "about" may be off. Ages in registers are often rounded or guessed by several years.
const ABOUT_YEARS: i32 = 5;

/// A calendar date of which only the year is certain to be known.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub struct PartialDate {
    pub year: i32,
    pub month: Option<u8>,
    pub day: Option<u8>,
}

/// A full year, month and day, only ever used as a bound for comparison. The day may be one off the
/// calendar, 0 or 32, for "the day before" and "the day after".
pub type Bound = (i32, u8, u8);

impl PartialDate {
    fn earliest(self) -> Bound {
        (self.year, self.month.unwrap_or(1), self.day.unwrap_or(1))
    }

    fn latest(self) -> Bound {
        let month = self.month.unwrap_or(12);
        let day = self.day.unwrap_or_else(|| days_in_month(self.year, month));
        (self.year, month, day)
    }
}

/// Every fourth year counts as a leap year, so valid Julian dates such as 1700-02-29 are accepted.
const fn days_in_month(year: i32, month: u8) -> u8 {
    match month {
        4 | 6 | 9 | 11 => 30,
        2 if year % 4 == 0 => 29,
        2 => 28,
        _ => 31,
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum HistoricalDate {
    On(PartialDate),
    About(PartialDate),
    Before(PartialDate),
    After(PartialDate),
    Between(PartialDate, PartialDate),
}

impl HistoricalDate {
    /// First day the date may refer to, if there is one.
    pub fn earliest(self) -> Option<Bound> {
        match self {
            Self::On(d) | Self::Between(d, _) => Some(d.earliest()),
            Self::About(d) => {
                let (y, m, day) = d.earliest();
                Some((y - ABOUT_YEARS, m, day))
            }
            Self::After(d) => {
                let (y, m, day) = d.latest();
                Some((y, m, day + 1))
            }
            Self::Before(_) => None,
        }
    }

    /// Last day the date may refer to, if there is one.
    pub fn latest(self) -> Option<Bound> {
        match self {
            Self::On(d) | Self::Between(_, d) => Some(d.latest()),
            Self::About(d) => {
                let (y, m, day) = d.latest();
                Some((y + ABOUT_YEARS, m, day))
            }
            Self::Before(d) => {
                let (y, m, day) = d.earliest();
                Some((y, m, day - 1))
            }
            Self::After(_) => None,
        }
    }

    /// Whether both dates can describe the same event.
    pub fn is_compatible(self, other: Self) -> bool {
        let starts_in_time = |a: Self, b: Self| match (a.earliest(), b.latest()) {
            (Some(start), Some(end)) => start <= end,
            _ => true,
        };
        starts_in_time(self, other) && starts_in_time(other, self)
    }

    /// The year to show where there is room for one number only.
    pub fn year(self) -> i32 {
        match self {
            Self::On(d)
            | Self::About(d)
            | Self::Before(d)
            | Self::After(d)
            | Self::Between(d, _) => d.year,
        }
    }

    /// Year with its qualifier: `1812`, `~1768`, `<1650`, `>1700`, `1567/1840`.
    pub fn short(self) -> String {
        match self {
            Self::On(d) => d.year.to_string(),
            Self::About(d) => format!("~{}", d.year),
            Self::Before(d) => format!("<{}", d.year),
            Self::After(d) => format!(">{}", d.year),
            Self::Between(a, b) => format!("{}/{}", a.year, b.year),
        }
    }

    /// Order by when the event may have happened first; open-ended dates sort by the bound they have.
    pub fn sort_key(self) -> Bound {
        self.earliest()
            .or_else(|| self.latest())
            .unwrap_or((self.year(), 1, 1))
    }
}

impl fmt::Display for PartialDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{:04}", self.year)?;
        if let Some(month) = self.month {
            write!(f, "-{month:02}")?;
        }
        if let Some(day) = self.day {
            write!(f, "-{day:02}")?;
        }
        Ok(())
    }
}

impl fmt::Display for HistoricalDate {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::On(d) => write!(f, "{d}"),
            Self::About(d) => write!(f, "about {d}"),
            Self::Before(d) => write!(f, "before {d}"),
            Self::After(d) => write!(f, "after {d}"),
            Self::Between(a, b) => write!(f, "{a}/{b}"),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "`{0}` is not a date; use 1812-10-19, 1706-09, 1887, `about 1768`, `before 1650`, `after 1700` or `1567/1840`"
)]
pub struct DateError(String);

impl FromStr for PartialDate {
    type Err = DateError;

    fn from_str(s: &str) -> Result<Self, DateError> {
        let error = || DateError(s.to_owned());
        let field = |text: &str, len: usize| {
            if text.len() == len && text.bytes().all(|b| b.is_ascii_digit()) {
                text.parse::<u16>().map_err(|_| error())
            } else {
                Err(error())
            }
        };
        let small = |text: &str| field(text, 2).and_then(|n| u8::try_from(n).map_err(|_| error()));

        let mut parts = s.split('-');
        let year = i32::from(field(parts.next().unwrap_or_default(), 4)?);
        let month = parts.next().map(small).transpose()?;
        let day = parts.next().map(small).transpose()?;
        let month_ok = month.is_none_or(|m| (1..=12).contains(&m));
        let day_ok = match (month, day) {
            (Some(m), Some(d)) => d >= 1 && d <= days_in_month(year, m),
            _ => true,
        };
        if parts.next().is_some() || !month_ok || !day_ok {
            return Err(error());
        }
        Ok(Self { year, month, day })
    }
}

impl FromStr for HistoricalDate {
    type Err = DateError;

    fn from_str(s: &str) -> Result<Self, DateError> {
        let error = |_| DateError(s.to_owned());
        let s = s.trim();
        if let Some((from, to)) = s.split_once('/') {
            let (from, to): (PartialDate, PartialDate) =
                (from.parse().map_err(error)?, to.parse().map_err(error)?);
            return if from.earliest() <= to.latest() {
                Ok(Self::Between(from, to))
            } else {
                Err(DateError(s.to_owned()))
            };
        }
        match s.split_once(' ') {
            None => s.parse().map(Self::On).map_err(error),
            Some(("about", d)) => d.parse().map(Self::About).map_err(error),
            Some(("before", d)) => d.parse().map(Self::Before).map_err(error),
            Some(("after", d)) => d.parse().map(Self::After).map_err(error),
            Some(_) => Err(DateError(s.to_owned())),
        }
    }
}

impl Serialize for HistoricalDate {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for HistoricalDate {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn date(s: &str) -> HistoricalDate {
        s.parse().unwrap()
    }

    #[test]
    fn text_form_round_trips() {
        for s in [
            "1812-10-19",
            "1706-09",
            "1887",
            "about 1768",
            "before 1729-11-16",
            "after 1700",
            "1567/1840",
            "1700-02-29",
        ] {
            assert_eq!(date(s).to_string(), s);
        }
    }

    #[test]
    fn rejects_impossible_or_ambiguous_dates() {
        for bad in [
            "",
            "812",
            "1812-13",
            "1812-02-30",
            "1811-02-29",
            "19.10.1812",
            "1812-1-1",
            "circa 1800",
            "1840/1567",
            "1812-10-19-1",
        ] {
            assert!(bad.parse::<HistoricalDate>().is_err(), "{bad}");
        }
    }

    #[test]
    fn compatibility_respects_precision_and_open_ends() {
        assert!(date("1812").is_compatible(date("1812-10-19")));
        assert!(date("about 1810").is_compatible(date("1812-10-19")));
        assert!(date("before 1650").is_compatible(date("1600")));
        assert!(date("before 1650").is_compatible(date("after 1500")));
        assert!(!date("before 1650").is_compatible(date("1650")));
        assert!(!date("after 1700").is_compatible(date("1700")));
        assert!(date("after 1700").is_compatible(date("1701-01-01")));
        assert!(!date("1775-04-17").is_compatible(date("1773-01-27")));
        assert!(!date("about 1764").is_compatible(date("1773")));
    }
}
