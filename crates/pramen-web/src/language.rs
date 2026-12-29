//! The language of the interface: a JSON file with every word it says.
//!
//! English and Czech come with the program. Another one is a file in the folder `languages` of the project,
//! which the server hands out. What a file does not say is said in English.

use std::{cell::Cell, collections::BTreeMap, fmt::Display, sync::LazyLock};

use leptos::prelude::{document, window};
use serde::Serialize;
use serde_json::Value;

/// Code, name and texts of the languages that are always there.
const BUILT_IN: [(&str, &str, &str); 2] = [
    ("en", "English", include_str!("../locales/en.json")),
    ("cs", "Čeština", include_str!("../locales/cs.json")),
];

static ENGLISH: LazyLock<Value> = LazyLock::new(|| read(BUILT_IN[0].2).unwrap_or_default());

thread_local! {
    /// Set once before anything is shown. To change the language, the page is loaded again.
    static CURRENT: Cell<&'static Value> = Cell::new(&*ENGLISH);
}

fn read(text: &str) -> Option<Value> {
    serde_json::from_str(text).ok().filter(Value::is_object)
}

/// The texts of a language that comes with the program.
pub fn known(code: &str) -> Option<Value> {
    let (.., text) = BUILT_IN.iter().find(|(known, ..)| *known == code)?;
    read(text)
}

pub fn speak(words: Value) {
    // There is one language in the life of a page.
    CURRENT.set(Box::leak(Box::new(words)));
}

/// Where the browser keeps the language somebody chose.
const CHOSEN: &str = "pramen.language";

/// A language to choose: its code and what it calls itself.
pub type Choice = (String, String);

/// Speaks the language that was chosen here before, or else the first one the browser asks for. Says which
/// there are; a file of the project replaces a language of the program.
pub fn choose(mut project: BTreeMap<String, Value>) -> Vec<Choice> {
    project.retain(|_, words| words.is_object());
    let mut choices: BTreeMap<String, String> = BUILT_IN
        .iter()
        .map(|(code, name, _)| ((*code).to_owned(), (*name).to_owned()))
        .collect();
    for (code, words) in &project {
        let name = words.get("language").and_then(Value::as_str);
        choices.insert(code.clone(), name.unwrap_or(code).to_owned());
    }
    let storage = window().local_storage().ok().flatten();
    let chosen = storage.and_then(|s| s.get_item(CHOSEN).ok()?);
    let asked = window().navigator().languages();
    let wanted: Vec<String> = chosen
        .into_iter()
        .chain(asked.iter().filter_map(|code| code.as_string()))
        .collect();
    if let Some(code) = first(&wanted, |code| choices.contains_key(code)) {
        if let Some(words) = project.remove(&code).or_else(|| known(&code)) {
            speak(words);
        }
        if let Some(page) = document().document_element() {
            let _ = page.set_attribute("lang", &code);
        }
    }
    choices.into_iter().collect()
}

/// Loads the page again in another language.
pub fn switch(code: &str) {
    if let Ok(Some(storage)) = window().local_storage() {
        let _ = storage.set_item(CHOSEN, code);
    }
    let _ = window().location().reload();
}

/// What a language says at a path such as `words.save`.
fn at(language: &'static Value, path: &str) -> Option<&'static Value> {
    path.split('.')
        .try_fold(language, |value, key| value.get(key))
}

fn find<T>(path: &str, read: impl Fn(&'static Value) -> Option<T>) -> Option<T> {
    at(CURRENT.get(), path)
        .and_then(&read)
        .or_else(|| at(&ENGLISH, path).and_then(&read))
}

/// A text as it is; empty if there is none, which a test finds.
pub fn get(path: &str) -> &'static str {
    find(path, Value::as_str).unwrap_or_default()
}

/// The text for one of the values of an enum, under the name that it has in the data.
pub fn of(group: &str, value: impl Serialize) -> &'static str {
    get(&format!("{group}.{}", code(value)))
}

pub fn code(value: impl Serialize) -> String {
    match serde_json::to_value(value) {
        Ok(Value::String(code)) => code,
        _ => String::new(),
    }
}

/// A translation of something that may not be known, such as the role of a witness in a record.
pub fn lookup(group: &str, word: &str) -> Option<&'static str> {
    let words = find(group, Value::as_object)?;
    words.get(word)?.as_str()
}

pub fn list(path: &str) -> impl DoubleEndedIterator<Item = &'static str> + ExactSizeIterator {
    let list = find(path, Value::as_array).map_or(&[][..], Vec::as_slice);
    list.iter().map(|v| v.as_str().unwrap_or_default())
}

/// The same list in the current language and then in English, in which everybody may write.
pub fn both(path: &str) -> impl Iterator<Item = &'static str> {
    [CURRENT.get(), &*ENGLISH]
        .into_iter()
        .filter_map(|language| at(language, path)?.as_array())
        .flatten()
        .filter_map(Value::as_str)
}

/// A text with its `{gaps}` filled.
pub fn fill(path: &str, gaps: &[(&str, &dyn Display)]) -> String {
    filled(get(path), gaps)
}

/// The text for a number, which it can name as `{n}`: `1 record`, `2 records`, or as many forms as a language
/// has.
pub fn count(path: &str, n: usize, gaps: &[(&str, &dyn Display)]) -> String {
    let form = |form: &str| find(&format!("{path}.{form}"), Value::as_str);
    let text = form(plural(n)).or_else(|| form("other"));
    let gaps: Vec<_> = gaps
        .iter()
        .copied()
        .chain([("n", &n as &dyn Display)])
        .collect();
    filled(text.unwrap_or_default(), &gaps)
}

/// Goes through the text once, so that braces in what is filled in stay as they are.
pub fn filled(mut text: &str, gaps: &[(&str, &dyn Display)]) -> String {
    let mut out = String::with_capacity(text.len() + 32);
    while let Some((before, rest)) = text.split_once('{') {
        out.push_str(before);
        let Some((name, after)) = rest.split_once('}') else {
            text = rest;
            break;
        };
        if let Some((_, value)) = gaps.iter().find(|(gap, _)| *gap == name) {
            out.push_str(&value.to_string());
        }
        text = after;
    }
    out + text
}

/// The browser knows the rules of all languages.
#[cfg(target_arch = "wasm32")]
fn plural(n: usize) -> &'static str {
    use leptos::wasm_bindgen::JsValue;

    let locales = js_sys::Array::of1(&JsValue::from_str(get("code")));
    let rules = js_sys::Intl::PluralRules::new(&locales, &js_sys::Object::new());
    let n = u32::try_from(n).unwrap_or(u32::MAX);
    let form = rules.select(f64::from(n)).as_string();
    let form = form.unwrap_or_default();
    ["zero", "one", "two", "few", "many"]
        .into_iter()
        .find(|known| *known == form)
        .unwrap_or("other")
}

#[cfg(not(target_arch = "wasm32"))]
fn plural(n: usize) -> &'static str {
    if n == 1 { "one" } else { "other" }
}

/// The first language of `wanted` that is there; codes such as `de-AT` stand for `de` too.
pub fn first(wanted: &[String], there: impl Fn(&str) -> bool) -> Option<String> {
    wanted.iter().find_map(|code| {
        let code = code.to_lowercase();
        let short = code.split('-').next().unwrap_or_default();
        [code.as_str(), short]
            .into_iter()
            .find(|c| there(c))
            .map(str::to_owned)
    })
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::*;

    /// Every text with its path, and those of numbers as one.
    fn texts(value: &Value, path: &str, out: &mut Vec<(String, String)>) {
        match value {
            Value::Object(map) if map.contains_key("other") && map.contains_key("one") => {
                out.push((path.to_owned(), map["other"].to_string()));
            }
            Value::Object(map) => {
                for (key, value) in map {
                    texts(value, &format!("{path}.{key}"), out);
                }
            }
            Value::String(text) => out.push((path.to_owned(), text.clone())),
            _ => {}
        }
    }

    fn gaps(text: &str) -> BTreeSet<&str> {
        let parts = text.split('{').skip(1);
        parts.filter_map(|p| Some(p.split_once('}')?.0)).collect()
    }

    #[test]
    fn both_languages_say_everything() {
        let mut lists = [Vec::new(), Vec::new()];
        for (out, (.., text)) in lists.iter_mut().zip(BUILT_IN) {
            texts(&read(text).expect("valid JSON"), "", out);
        }
        let [english, czech] = lists.map(|list| {
            list.into_iter()
                .collect::<std::collections::BTreeMap<_, _>>()
        });
        for (path, text) in &english {
            // Only a language with other words for them has a list of roles.
            let there = czech
                .get(path)
                .unwrap_or_else(|| panic!("no Czech for {path}"));
            assert!(!there.is_empty() || text.is_empty(), "{path}");
            // Dates may use other parts of a day.
            if !path.starts_with(".dates") {
                assert_eq!(gaps(text), gaps(there), "{path}");
            }
        }
        let unknown = czech
            .keys()
            .filter(|p| !english.contains_key(*p) && !p.starts_with(".roles"));
        assert_eq!(unknown.collect::<Vec<_>>(), Vec::<&String>::new());
    }

    #[test]
    fn every_word_of_the_code_is_in_the_file() {
        for word in crate::word::ALL {
            assert!(!get(&format!("words.{word}")).is_empty(), "{word}");
        }
        let words = at(&ENGLISH, "words").and_then(Value::as_object).unwrap();
        assert_eq!(words.len(), crate::word::ALL.len());
    }

    #[test]
    fn gaps_are_filled_once_and_missing_texts_are_english() {
        assert_eq!(
            filled("{a} and {b}{c}", &[("a", &"{b}"), ("b", &2)]),
            "{b} and 2"
        );
        speak(serde_json::json!({"words": {"save": "Speichern"}}));
        assert_eq!(
            (get("words.save"), get("words.cancel")),
            ("Speichern", "Cancel")
        );
    }

    #[test]
    fn the_first_language_that_is_there_is_taken() {
        let wanted = ["de-AT", "cs-CZ", "en"].map(str::to_owned);
        assert_eq!(
            first(&wanted, |c| known(c).is_some()).as_deref(),
            Some("cs")
        );
        assert_eq!(first(&wanted, |c| c == "de").as_deref(), Some("de"));
        assert_eq!(first(&wanted, |_| false), None);
    }
}
