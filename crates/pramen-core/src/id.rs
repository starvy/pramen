//! Short, stable, typed ids such as `P12` or `R294`.
//!
//! They are cheap to write in a prompt, say what they point to, and are never reused.

use std::{fmt, str::FromStr};

use serde::{Deserialize, Deserializer, Serialize, Serializer, de};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Person,
    Source,
    Record,
    Claim,
    Lookup,
    Question,
    Place,
    File,
    Story,
    Request,
}

impl Kind {
    pub const ALL: [Self; 10] = [
        Self::Person,
        Self::Source,
        Self::Record,
        Self::Claim,
        Self::Lookup,
        Self::Question,
        Self::Place,
        Self::File,
        Self::Story,
        Self::Request,
    ];

    pub const fn prefix(self) -> char {
        match self {
            Self::Person => 'P',
            Self::Source => 'S',
            Self::Record => 'R',
            Self::Claim => 'C',
            Self::Lookup => 'L',
            Self::Question => 'Q',
            Self::Place => 'G',
            Self::File => 'F',
            Self::Story => 'T',
            Self::Request => 'A',
        }
    }

    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Person => "person",
            Self::Source => "source",
            Self::Record => "record",
            Self::Claim => "claim",
            Self::Lookup => "lookup",
            Self::Question => "question",
            Self::Place => "place",
            Self::File => "file",
            Self::Story => "story",
            Self::Request => "request",
        }
    }
}

impl fmt::Display for Kind {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct Id {
    pub kind: Kind,
    pub number: u32,
}

impl Id {
    pub const fn new(kind: Kind, number: u32) -> Self {
        Self { kind, number }
    }
}

impl fmt::Display for Id {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{}", self.kind.prefix(), self.number)
    }
}

#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error(
    "`{0}` is not an id; ids look like P12 (person), S3 (source), R7 (record), C40 (claim), L2 (lookup), Q5 (question), G4 (place), F8 (file), T1 (story) or A6 (request to an archive)"
)]
pub struct IdError(String);

impl FromStr for Id {
    type Err = IdError;

    fn from_str(s: &str) -> Result<Self, IdError> {
        let error = || IdError(s.to_owned());
        let mut chars = s.chars();
        let prefix = chars.next().ok_or_else(error)?.to_ascii_uppercase();
        let digits = chars.as_str();
        let kind = Kind::ALL.into_iter().find(|k| k.prefix() == prefix);
        let canonical = digits.bytes().all(|b| b.is_ascii_digit()) && !digits.starts_with('0');
        match (kind, digits.parse()) {
            (Some(kind), Ok(number)) if canonical => Ok(Self { kind, number }),
            _ => Err(error()),
        }
    }
}

impl Serialize for Id {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

impl<'de> Deserialize<'de> for Id {
    fn deserialize<D: Deserializer<'de>>(deserializer: D) -> Result<Self, D::Error> {
        String::deserialize(deserializer)?
            .parse()
            .map_err(de::Error::custom)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_every_kind() {
        for kind in Kind::ALL {
            let id = Id::new(kind, 42);
            assert_eq!(id.to_string().parse(), Ok(id));
        }
    }

    #[test]
    fn accepts_lower_case_and_rejects_noise() {
        assert_eq!("p7".parse(), Ok(Id::new(Kind::Person, 7)));
        for bad in ["", "P", "X1", "P0", "P01", "P+1", "P1a", "12", "é1"] {
            assert!(bad.parse::<Id>().is_err(), "{bad}");
        }
    }
}
