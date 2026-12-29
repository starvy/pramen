//! A story cut into chapters, each with the pictures of what it tells about. Pure: no DOM.

use std::collections::BTreeSet;

use pramen_core::{Id, Kind};

use crate::markdown::{Piece, Shape, cited, plain};

/// Pictures that come into a chapter by themselves. More would interrupt the reading.
const MOST: usize = 2;

#[derive(Debug, Clone, PartialEq)]
pub struct Chapter {
    /// Empty for what stands before the first heading.
    pub title: String,
    pub blocks: Vec<Block>,
}

impl Chapter {
    /// Records whose image is in it, in the order of the text.
    pub fn images(&self) -> impl Iterator<Item = Id> + '_ {
        self.blocks.iter().flat_map(|block| {
            let mut found = Vec::new();
            pictures(&block.piece, &mut found);
            found.retain(|id| id.kind == Kind::Record);
            found.extend(block.image);
            found
        })
    }
}

/// A paragraph, list or table, and the record whose image follows it.
#[derive(Debug, Clone, PartialEq)]
pub struct Block {
    pub piece: Piece,
    pub image: Option<Id>,
}

/// Cuts `text` at its headings. `rank` says how much the image of a record tells, the least number the most;
/// nothing if it has none.
///
/// A record is shown once in a story, after the paragraph that names it first. Whoever placed a picture in a
/// chapter has chosen, so nothing is added there.
pub fn chapters(text: Vec<Piece>, rank: impl Fn(Id) -> Option<u8>) -> Vec<Chapter> {
    let mut chapters: Vec<Chapter> = Vec::new();
    for piece in text {
        if let Piece::Part(Shape::Heading, inside) = &piece {
            chapters.push(Chapter {
                title: plain(inside).trim().to_owned(),
                blocks: Vec::new(),
            });
            continue;
        }
        if chapters.is_empty() {
            chapters.push(Chapter {
                title: String::new(),
                blocks: Vec::new(),
            });
        }
        if let Some(chapter) = chapters.last_mut() {
            chapter.blocks.push(Block { piece, image: None });
        }
    }
    let mut shown = BTreeSet::new();
    for chapter in &chapters {
        let mut placed = Vec::new();
        chapter
            .blocks
            .iter()
            .for_each(|b| pictures(&b.piece, &mut placed));
        shown.extend(placed);
    }
    for chapter in &mut chapters {
        illustrate(chapter, &rank, &mut shown);
    }
    chapters
}

fn illustrate(chapter: &mut Chapter, rank: impl Fn(Id) -> Option<u8>, shown: &mut BTreeSet<Id>) {
    let mut placed = Vec::new();
    for block in &chapter.blocks {
        pictures(&block.piece, &mut placed);
    }
    if !placed.is_empty() {
        return;
    }
    let mut candidates = Vec::new();
    for (at, block) in chapter.blocks.iter().enumerate() {
        // A list or table goes on after its citations.
        if !matches!(block.piece, Piece::Part(Shape::Paragraph, _)) {
            continue;
        }
        for id in cited(std::slice::from_ref(&block.piece)) {
            let known = shown.contains(&id) || candidates.iter().any(|(_, _, seen)| *seen == id);
            if id.kind == Kind::Record
                && !known
                && let Some(rank) = rank(id)
            {
                candidates.push((rank, at, id));
            }
        }
    }
    candidates.sort_unstable();
    let mut count = 0;
    for (_, at, id) in candidates {
        let image = &mut chapter.blocks[at].image;
        if count < MOST && image.is_none() {
            *image = Some(id);
            shown.insert(id);
            count += 1;
        }
    }
}

/// What the author placed as a picture.
pub fn pictures(piece: &Piece, found: &mut Vec<Id>) {
    match piece {
        Piece::Picture(id, _) => found.push(*id),
        Piece::Part(_, inside) => inside.iter().for_each(|p| pictures(p, found)),
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{fixture::id, markdown::parse};

    fn images(text: &str) -> Vec<(String, Vec<Option<Id>>)> {
        let rank = |id: Id| match id.to_string().as_str() {
            "R1" => Some(1),
            "R2" => Some(0),
            "R3" => Some(2),
            _ => None,
        };
        chapters(parse(text), rank)
            .into_iter()
            .map(|c| (c.title, c.blocks.into_iter().map(|b| b.image).collect()))
            .collect()
    }

    #[test]
    fn a_record_is_shown_once_after_the_paragraph_that_names_it() {
        let text = "Before.\n\n## One\n\nBorn [R1], and [R9].\n\nAgain [R1], wed [R2].\n\n- [R3]\n\n## Two\n\n[R1] and [R3].";
        assert_eq!(
            images(text),
            [
                (String::new(), vec![None]),
                ("One".into(), vec![Some(id("R1")), Some(id("R2")), None]),
                ("Two".into(), vec![Some(id("R3"))]),
            ]
        );
    }

    #[test]
    fn the_author_chooses_the_pictures_of_a_chapter() {
        let text = "## One\n\nBorn [R1].\n\n![The entry](R2)\n\n## Two\n\nWed [R2], died [R3].";
        assert_eq!(
            images(text),
            [
                ("One".into(), vec![None, None]),
                ("Two".into(), vec![Some(id("R3"))]),
            ]
        );
    }
}
