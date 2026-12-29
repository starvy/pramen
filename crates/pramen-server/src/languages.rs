//! Languages of the browser app that a project brings along, one file each.

use std::{collections::BTreeMap, fs, path::Path};

use axum::{Json, extract::State};
use serde_json::Value;

use crate::{App, api::Answer, auth::By};

/// Folder in the project.
pub const LANGUAGES: &str = "languages";

/// Whether this is a code such as `de` or `pt-br`, which is also the name of a file.
#[must_use]
pub fn is_language(code: &str) -> bool {
    let mut parts = code.split('-');
    let plain = |part: &str| {
        part.bytes()
            .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
    };
    parts
        .next()
        .is_some_and(|p| matches!(p.len(), 2 | 3) && plain(p))
        && parts.all(|p| matches!(p.len(), 2..=8) && plain(p))
}

pub async fn list(State(app): State<App>, By(by): By) -> Answer<BTreeMap<String, Value>> {
    app.run(by, |engine| Ok(Json(read(&engine.dir().join(LANGUAGES)))))
        .await
}

/// A file that cannot be read is left out: the app is there in English.
fn read(dir: &Path) -> BTreeMap<String, Value> {
    let Ok(files) = fs::read_dir(dir) else {
        return BTreeMap::new();
    };
    files
        .flatten()
        .filter_map(|file| {
            let name = file.file_name();
            let code = name.to_str()?.strip_suffix(".json")?;
            if !is_language(code) {
                return None;
            }
            let words = fs::read(file.path()).ok()?;
            match serde_json::from_slice(&words) {
                Ok(words) => Some((code.to_owned(), words)),
                Err(e) => {
                    tracing::warn!("languages/{code}.json: {e}");
                    None
                }
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_code_is_never_a_path() {
        assert!(
            ["de", "pt-br", "sr-latn", "gsw"]
                .into_iter()
                .all(is_language)
        );
        assert!(
            !["", "d", "DE", "../x", "de/", "de-", "de.json", "language"]
                .into_iter()
                .any(is_language)
        );
    }
}
