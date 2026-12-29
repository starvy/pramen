//! Days in other calendars, converted to Gregorian through the Julian day number.

use pramen_core::date::PartialDate;

/// The first day of the Gregorian calendar, 15 October 1582.
pub const REFORM: (i32, u8, u8) = (1582, 10, 15);

pub const FRENCH: [&str; 13] = [
    "VEND", "BRUM", "FRIM", "NIVO", "PLUV", "VENT", "GERM", "FLOR", "PRAI", "MESS", "THER", "FRUC",
    "COMP",
];
pub const HEBREW: [&str; 13] = [
    "TSH", "CSH", "KSL", "TVT", "SHV", "ADR", "ADS", "NSN", "IYR", "SVN", "TMZ", "AAV", "ELL",
];

/// First and last day of what a calendar calls a year, a month or a day; `None` if there is no such.
pub type Days = Option<(i32, i32)>;

pub fn julian(year: i32, month: i32, day: i32) -> i32 {
    let shift = (14 - month) / 12;
    let (y, m) = (year + 4800 - shift, month + 12 * shift - 3);
    day + (153 * m + 2) / 5 + 365 * y + y / 4 - 32083
}

/// `month` counts from 0.
pub fn french(year: i32, month: Option<i32>, day: Option<i32>) -> Days {
    // The calendar was in use until the end of 1805 and once more in 1871.
    if !(1..=14).contains(&year) && year != 79 {
        return None;
    }
    let start = |year: i32| year * 1461 / 4 + 2_375_475;
    let first = start(year);
    span(first, start(year + 1) - first, month, day, |_| 30)
}

/// `month` counts from 0 in the order of [`HEBREW`].
pub fn hebrew(year: i32, month: Option<i32>, day: Option<i32>) -> Days {
    if !(4000..=6500).contains(&year) {
        return None;
    }
    let first = hebrew_new_year(year);
    let length = hebrew_new_year(year + 1) - first;
    let leap = length > 380;
    // Adar of a common year is often written as the first Adar, which only leap years have.
    let month = month.map(|m| if m == 5 && !leap { 6 } else { m });
    span(first, length, month, day, |m| match m {
        1 if length % 10 == 5 => 30,
        2 if length % 10 == 3 => 29,
        5 if !leap => 0,
        0 | 2 | 4 | 5 | 7 | 9 | 11 => 30,
        _ => 29,
    })
}

fn span(
    first: i32,
    length: i32,
    month: Option<i32>,
    day: Option<i32>,
    days: impl Fn(i32) -> i32,
) -> Days {
    let Some(month) = month else {
        return Some((first, first + length - 1));
    };
    let start: i32 = (0..month).map(&days).sum();
    let size = days(month).min(length - start);
    match day {
        None => Some((first + start, first + start + size - 1)),
        Some(day) if (1..=size).contains(&day) => {
            Some((first + start + day - 1, first + start + day - 1))
        }
        Some(_) => None,
    }
}

/// After Reingold and Dershowitz, *Calendrical Calculations*.
fn hebrew_new_year(year: i32) -> i32 {
    let elapsed = |year: i32| {
        let months = (235 * year - 234) / 19;
        let parts = 12_084 + 13_753 * i64::from(months);
        let day = 29 * months + i32::try_from(parts / 25_920).unwrap_or(i32::MAX / 4);
        if 3 * (day + 1) % 7 < 3 { day + 1 } else { day }
    };
    let (before, this, after) = (elapsed(year - 1), elapsed(year), elapsed(year + 1));
    let delay = if after - this == 356 {
        2
    } else {
        i32::from(this - before == 382)
    };
    347_998 + this + delay
}

pub fn gregorian(day_number: i32) -> PartialDate {
    let days = day_number + 32044;
    let century = (4 * days + 3) / 146_097;
    let days = days - 146_097 * century / 4;
    let year = (4 * days + 3) / 1461;
    let days = days - 1461 * year / 4;
    let month = (5 * days + 2) / 153;
    let small = |n: i32| u8::try_from(n).ok();
    PartialDate {
        year: 100 * century + year - 4800 + month / 10,
        month: small(month + 3 - 12 * (month / 10)),
        day: small(days - (153 * month + 2) / 5 + 1),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn day(days: Days) -> String {
        let (first, last) = days.unwrap();
        if first == last {
            gregorian(first).to_string()
        } else {
            format!("{}/{}", gregorian(first), gregorian(last))
        }
    }

    #[test]
    fn known_days() {
        assert_eq!(gregorian(julian(1582, 10, 5)).to_string(), "1582-10-15");
        assert_eq!(gregorian(julian(1917, 10, 25)).to_string(), "1917-11-07");
        assert_eq!(gregorian(julian(1700, 2, 29)).to_string(), "1700-03-11");
        // 18 Brumaire VIII, 9 Thermidor II, 1 Vendémiaire I, the last day of a leap year.
        assert_eq!(day(french(8, Some(1), Some(18))), "1799-11-09");
        assert_eq!(day(french(2, Some(10), Some(9))), "1794-07-27");
        assert_eq!(day(french(1, Some(0), Some(1))), "1792-09-22");
        assert_eq!(day(french(3, Some(12), Some(6))), "1795-09-22");
        assert_eq!(day(french(2, None, None)), "1793-09-22/1794-09-21");
        assert_eq!(french(2, Some(12), Some(6)), None);
        assert_eq!(french(15, None, None), None);
        // Rosh Hashanah 5784, Passover 5784 (leap), 5 Iyar 5708, Purim 5783 (common year).
        assert_eq!(day(hebrew(5784, Some(0), Some(1))), "2023-09-16");
        assert_eq!(day(hebrew(5784, Some(7), Some(15))), "2024-04-23");
        assert_eq!(day(hebrew(5708, Some(8), Some(5))), "1948-05-14");
        assert_eq!(day(hebrew(5783, Some(6), Some(14))), "2023-03-07");
        assert_eq!(day(hebrew(5783, Some(5), Some(14))), "2023-03-07");
        assert_eq!(hebrew(5783, Some(6), Some(30)), None);
    }
}
