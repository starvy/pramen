//! Citations in running text: `[R12]`, `[R12, S3]` and `[the miller's son](P4)`.

use std::ops::Range;

use crate::Id;

/// Every id cited in `text` with its position, in order.
pub fn citations(text: &str) -> Vec<(Range<usize>, Id)> {
    let mut found = Vec::new();
    for (open, _) in text.match_indices('[') {
        let start = open + 1;
        let Some(len) = until(&text[start..], ['[', ']']) else {
            continue;
        };
        let end = start + len;
        // All or nothing: `[Jan or P4?]` is an editor's remark, not a citation.
        if let Some(ids) = list(text, start..end) {
            found.extend(ids);
        } else if let Some(target) = text[end + 1..].strip_prefix('(') {
            let from = end + 2;
            if let Some(len) = until(target, ['(', ')']) {
                found.extend(list(text, from..from + len).unwrap_or_default());
            }
        }
    }
    found
}

/// Makes every citation of `from` cite `into`.
pub fn replace(text: &mut String, from: Id, into: Id) {
    for (range, id) in citations(text).into_iter().rev() {
        if id == from {
            text.replace_range(range, &into.to_string());
        }
    }
}

/// Takes citations of what is `gone` out of the text; the words of a link stay.
pub(crate) fn remove(text: &mut String, gone: impl Fn(Id) -> bool) {
    let brackets: Vec<_> = text.match_indices('[').map(|(open, _)| open).collect();
    for open in brackets.into_iter().rev() {
        let start = open + 1;
        let Some(end) = until(&text[start..], ['[', ']']).map(|len| start + len) else {
            continue;
        };
        let left = |ids: Vec<(Range<usize>, Id)>| {
            let left = ids.iter().filter(|(_, id)| !gone(*id));
            left.map(|(_, id)| id.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        if let Some(ids) = list(text, start..end) {
            let left = left(ids);
            if left.is_empty() {
                let before = text[..open].trim_end().len();
                text.replace_range(before..=end, "");
            } else {
                text.replace_range(start..end, &left);
            }
        } else if text[end + 1..].starts_with('(')
            && let Some(close) = until(&text[end + 2..], ['(', ')']).map(|len| end + 2 + len)
            && let Some(ids) = list(text, end + 2..close)
        {
            let left = left(ids);
            if left.is_empty() {
                text.replace_range(end..=close, "");
                text.remove(open);
            } else {
                text.replace_range(end + 2..close, &left);
            }
        }
    }
}

/// Length of the text up to the closing bracket. Another opening one comes first in a slip of the pen, and
/// looking on would take quadratic time.
fn until(text: &str, [open, close]: [char; 2]) -> Option<usize> {
    let len = text.find([open, close])?;
    text[len..].starts_with(close).then_some(len)
}

fn list(text: &str, range: Range<usize>) -> Option<Vec<(Range<usize>, Id)>> {
    let mut at = range.start;
    let mut ids = Vec::new();
    for part in text[range].split(',') {
        let id = part.trim();
        let start = at + (part.len() - part.trim_start().len());
        ids.push((start..start + id.len(), id.parse().ok()?));
        at += part.len() + 1;
    }
    Some(ids)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_citations_and_nothing_else() {
        let text = "Born in Lhota [R12, S3], son of [the miller](P4). [sic] [P4?] a[1] [open";
        let ids: Vec<String> = citations(text).iter().map(|c| c.1.to_string()).collect();
        assert_eq!(ids, ["R12", "S3", "P4"]);
        let slip = citations("[the miller [of Lhota](P4), [see [R12]");
        assert_eq!(slip.len(), 2);
    }

    #[test]
    fn removes_what_is_gone() {
        let mut text = "Born [R1], christened [R2, R1], [son](R1) of [Jan](P4) [sic].".to_owned();
        remove(&mut text, |id| id.to_string() == "R1");
        assert_eq!(text, "Born, christened [R2], son of [Jan](P4) [sic].");
    }

    #[test]
    fn replaces_whole_ids_only() {
        let mut text = "[P1] [P12, P1] [Jan](P1) P1".to_owned();
        replace(&mut text, "P1".parse().unwrap(), "P30".parse().unwrap());
        assert_eq!(text, "[P30] [P12, P30] [Jan](P30) P1");
    }
}
