//! Tags of GEDCOM that pramen keeps as an `event` or `partner` claim, with the words that stand for them.

/// `(tag, words, whether the tag needs a text)`; the first tag with some words is the one to write.
const PERSON: [(&str, &str, bool); 32] = [
    ("ADOP", "Adoption", false),
    ("BARM", "Bar mitzvah", false),
    ("BASM", "Bat mitzvah", false),
    ("BLES", "Blessing", false),
    ("CENS", "Census", false),
    ("CHRA", "Adult christening", false),
    ("CONF", "Confirmation", false),
    ("CREM", "Cremation", false),
    ("EMIG", "Emigration", false),
    ("FCOM", "First communion", false),
    ("GRAD", "Graduation", false),
    ("IMMI", "Immigration", false),
    ("NATU", "Naturalisation", false),
    ("ORDN", "Ordination", false),
    ("PROB", "Probate", false),
    ("RETI", "Retirement", false),
    ("WILL", "Will", false),
    ("CAST", "Caste", true),
    ("DSCR", "Appearance", true),
    ("EDUC", "Education", true),
    ("IDNO", "Identity number", true),
    ("NATI", "Nationality", true),
    ("NCHI", "Number of children", true),
    ("NMR", "Number of marriages", true),
    ("PROP", "Property", true),
    ("RELI", "Religion", true),
    ("SSN", "Social security number", true),
    ("TITL", "Title", true),
    // Not in the standard, but common.
    ("_DEG", "Degree", true),
    ("_FUN", "Funeral", false),
    ("_FNRL", "Funeral", false),
    ("_ELEC", "Election", false),
];

const FAMILY: [(&str, &str, bool); 9] = [
    ("ENGA", "Engagement", false),
    ("MARB", "Marriage banns", false),
    ("MARC", "Marriage contract", false),
    ("MARL", "Marriage licence", false),
    ("MARS", "Marriage settlement", false),
    ("DIVF", "Divorce filed", false),
    ("CENS", "Census", false),
    ("RESI", "Residence", false),
    ("NCHI", "Number of children", true),
];

const fn table(family: bool) -> &'static [(&'static str, &'static str, bool)] {
    if family { &FAMILY } else { &PERSON }
}

pub fn words(tag: &str, family: bool) -> Option<&'static str> {
    let mut entries = table(family).iter();
    entries
        .find(|(t, _, _)| *t == tag)
        .map(|(_, words, _)| *words)
}

/// The tag for the value of a claim and what is left to say: `Education: miller` is `EDUC miller`.
pub fn tag(value: &str, family: bool) -> Option<(&'static str, &str)> {
    table(family)
        .iter()
        // IDNO would need a type, which nobody has recorded.
        .filter(|(tag, _, _)| !tag.starts_with('_') && *tag != "IDNO")
        .find_map(|(tag, words, needs_text)| {
            let rest = value.strip_prefix(words)?;
            let text = match rest.strip_prefix(": ") {
                Some(text) => text.trim(),
                None if rest.is_empty() => "",
                None => return None,
            };
            // An event has no text of its own, and an attribute is nothing without it.
            (*needs_text != text.is_empty()).then_some((*tag, text))
        })
}
