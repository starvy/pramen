//! Class names that depend on something.

/// `base` and the names that hold, as one attribute.
///
/// Leptos has `class:name=…` for this. Beside a `class=…` that is not a fixed text it goes wrong: when the list is
/// drawn again and an element gets another base, the whole attribute is replaced, and names that hold as before are
/// not put back. An uncertain line then looks certain.
pub fn class(base: &str, names: &[(&str, bool)]) -> String {
    let mut all = base.to_owned();
    for (name, _) in names.iter().filter(|(_, holds)| *holds) {
        all.push(' ');
        all.push_str(name);
    }
    all
}

#[cfg(test)]
mod tests {
    use super::class;

    #[test]
    fn only_what_holds_is_named() {
        assert_eq!(
            class("ink-2", &[("doubtful", false), ("dashed", true)]),
            "ink-2 dashed"
        );
        assert_eq!(class("card", &[]), "card");
    }

    /// Reads the sources, because what goes wrong shows only in a browser, and only sometimes.
    #[test]
    fn no_element_mixes_a_changing_class_with_single_names() {
        for file in std::fs::read_dir(concat!(env!("CARGO_MANIFEST_DIR"), "/src")).unwrap() {
            let path = file.unwrap().path();
            let text = std::fs::read_to_string(&path).unwrap();
            for tag in text.split("view!").flat_map(|v| v.split('<')) {
                let tag = tag.split("</").next().unwrap_or_default();
                let changing = tag.contains(" class=") && !tag.contains(" class=\"");
                assert!(
                    !(changing && tag.contains(" class:")),
                    "{}: <{tag}",
                    path.display()
                );
            }
        }
    }
}
