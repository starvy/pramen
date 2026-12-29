//! Languages of the interface that a project brings along.

use std::{collections::BTreeMap, fmt::Write as _, fs, path::Path};

use anyhow::{Context as _, Result, bail};
use serde_json::Value;

const ENGLISH: &str = include_str!("../../pramen-web/locales/en.json");

/// Puts the English texts into the project to be translated, or says what a translation still lacks.
pub fn run(project: &Path, code: &str) -> Result<String> {
    if !pramen_server::is_language(code) {
        bail!("`{code}` is not the code of a language, such as `de` or `pt-br`");
    }
    let dir = project.join(pramen_server::LANGUAGES);
    let path = dir.join(format!("{code}.json"));
    let english: Value = serde_json::from_str(ENGLISH)?;
    if !path.exists() {
        fs::create_dir_all(&dir)?;
        fs::write(&path, ENGLISH)?;
        return Ok(format!(
            "wrote {path}\n\
             Translate the texts on the right side of each colon, and `code` and `language` to `{code}` and the \
             language's own name.\n\
             Leave the words in {{braces}} as they are, but put them where they belong. A number may need the \
             forms `few`, `many`, `two` or `zero` beside `one` and `other`.\n\
             Then run this command again to see what is missing.\n",
            path = path.display(),
        ));
    }
    let text = fs::read_to_string(&path)?;
    let translation = serde_json::from_str(&text)
        .with_context(|| format!("{} is not valid JSON", path.display()))?;
    Ok(report(code, &english, &translation))
}

fn report(code: &str, english: &Value, translation: &Value) -> String {
    let (mut wanted, mut there) = (BTreeMap::new(), BTreeMap::new());
    texts(english, "", &mut wanted);
    texts(translation, "", &mut there);
    let mut out = String::new();
    let mut same = 0;
    for (path, text) in &wanted {
        match there.get(path) {
            None => _ = writeln!(out, "missing: {path}: {text}"),
            Some(own) if !path.starts_with("dates.") && gaps(own) != gaps(text) => {
                _ = writeln!(out, "other words in braces than in English: {path}: {own}");
            }
            Some(own) => same += usize::from(own == text),
        }
    }
    if translation.get("code").and_then(Value::as_str) != Some(code) {
        _ = writeln!(out, "`code` should be `{code}`");
    }
    if out.is_empty() {
        out.push_str("nothing is missing\n");
    }
    _ = writeln!(
        out,
        "{same} of {} texts are the same as in English",
        wanted.len()
    );
    out
}

/// Every text by its path. Of the forms for numbers, only the general one, as languages differ in the others.
fn texts<'a>(value: &'a Value, path: &str, out: &mut BTreeMap<String, &'a str>) {
    let mut each = |key: &str, value: &'a Value| {
        let path = if path.is_empty() {
            key.to_owned()
        } else {
            format!("{path}.{key}")
        };
        texts(value, &path, out);
    };
    match value {
        Value::Object(map) if map.contains_key("one") && map.contains_key("other") => {
            each("other", &map["other"]);
        }
        Value::Object(map) => map.iter().for_each(|(key, value)| each(key, value)),
        Value::String(text) if !text.is_empty() => {
            out.insert(path.to_owned(), text);
        }
        _ => {}
    }
}

fn gaps(text: &str) -> Vec<&str> {
    let parts = text.split('{').skip(1);
    let mut gaps: Vec<_> = parts.filter_map(|p| Some(p.split_once('}')?.0)).collect();
    gaps.sort_unstable();
    gaps
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;

    #[test]
    fn says_what_a_translation_lacks() {
        let english =
            json!({"a": "{who} is here", "b": {"one": "one", "other": "{n} many"}, "c": "Map"});
        let german = json!({"code": "de", "a": "hier", "b": {"one": "eins", "other": "{n} viele"}});
        let report = report("de", &english, &german);
        assert_eq!(
            report,
            "other words in braces than in English: a: hier\nmissing: c: Map\n0 of 3 texts are the same as in English\n"
        );
    }
}
