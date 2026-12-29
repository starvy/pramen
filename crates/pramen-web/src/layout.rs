//! Geometry of the ancestor chart. Pure: no DOM, no colours, no names.
//!
//! Generations are columns with the root at the left. A father continues his child's stem in a straight
//! line, so the oldest line becomes the trunk. The mother's subtree is moved aside until it clears the
//! father's in every generation they share, which is why cards cannot overlap and lines cannot cross.
//! The father's side grows upwards and the mother's downwards, which keeps both parents near the root.

use std::collections::BTreeMap;

use pramen_core::Id;

/// Space one person needs: the width, and the height above and below the stem.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Size {
    pub width: f64,
    pub above: f64,
    pub below: f64,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct Parents {
    pub father: Option<Id>,
    pub mother: Option<Id>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Gaps {
    /// Between two people of one generation.
    pub between: f64,
    /// Between two generations, where the connectors run.
    pub depth: f64,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Node {
    /// Position in the pedigree: empty for the root, `f` father, `fm` father's mother.
    pub key: String,
    pub id: Id,
    pub generation: usize,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Height of the stem.
    pub axis: f64,
    /// Where the stem ends: the edge of the column, or of the text if no parents are known.
    pub stem_end: f64,
}

/// From a child's stem to a parent's.
#[derive(Debug, Clone, PartialEq)]
pub struct Link {
    /// Key of the parent; the child's is one letter shorter.
    pub parent: String,
    pub from: (f64, f64),
    pub to: (f64, f64),
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Layout {
    pub nodes: Vec<Node>,
    pub links: Vec<Link>,
    /// Left edge and width of every generation.
    pub columns: Vec<(f64, f64)>,
    pub width: f64,
    pub height: f64,
}

/// Deeper than any real pedigree; stops data that goes in a circle.
pub const MAX_GENERATIONS: usize = 60;

struct Placed {
    key: String,
    id: Id,
    generation: usize,
    axis: f64,
    size: Size,
    open: bool,
}

struct Join {
    parent: String,
    generation: usize,
    from: f64,
    to: f64,
}

#[derive(Default)]
struct Block {
    axis: f64,
    people: Vec<Placed>,
    joins: Vec<Join>,
    /// Occupied range per generation.
    extent: BTreeMap<usize, (f64, f64)>,
}

impl Block {
    fn shift(&mut self, by: f64) {
        self.axis += by;
        for p in &mut self.people {
            p.axis += by;
        }
        for j in &mut self.joins {
            j.from += by;
            j.to += by;
        }
        for (start, end) in self.extent.values_mut() {
            *start += by;
            *end += by;
        }
    }

    fn absorb(&mut self, other: Self) {
        self.people.extend(other.people);
        self.joins.extend(other.joins);
        for (generation, (start, end)) in other.extent {
            let range = self.extent.entry(generation).or_insert((start, end));
            *range = (range.0.min(start), range.1.max(end));
        }
    }
}

struct Builder<P, S> {
    parents: P,
    size: S,
    gap: f64,
}

impl<P: Fn(Id) -> Parents, S: Fn(&str, Id) -> Size> Builder<P, S> {
    /// `side` is where mothers go: 1 below the father, -1 above him.
    fn build(&self, id: Id, generation: usize, key: &str, side: f64) -> Block {
        let Parents { father, mother } = if generation < MAX_GENERATIONS {
            (self.parents)(id)
        } else {
            Parents::default()
        };
        let is_root = generation == 0;
        let mut block = father.map_or_else(Block::default, |father| {
            let up = if is_root { -1.0 } else { side };
            self.build(father, generation + 1, &format!("{key}f"), up)
        });
        let axis = block.axis;
        if father.is_some() {
            block.joins.push(Join {
                parent: format!("{key}f"),
                generation,
                from: axis,
                to: axis,
            });
        }
        if let Some(mother) = mother {
            let down = if is_root { 1.0 } else { side };
            let mut other = self.build(mother, generation + 1, &format!("{key}m"), down);
            let clear = other
                .extent
                .iter()
                .filter_map(|(g, (start, end))| {
                    let taken = block.extent.get(g)?;
                    Some(if down > 0.0 {
                        taken.1 + self.gap - start
                    } else {
                        end - (taken.0 - self.gap)
                    })
                })
                .reduce(f64::max);
            other.shift(clear.map_or(axis - other.axis, |by| by * down));
            block.joins.push(Join {
                parent: format!("{key}m"),
                generation,
                from: axis,
                to: other.axis,
            });
            block.absorb(other);
        }
        let space = (self.size)(key, id);
        block.people.push(Placed {
            key: key.to_owned(),
            id,
            generation,
            axis,
            size: space,
            open: father.is_none() && mother.is_none(),
        });
        block
            .extent
            .insert(generation, (axis - space.above, axis + space.below));
        block
    }
}

pub fn layout(
    root: Id,
    gaps: Gaps,
    parents: impl Fn(Id) -> Parents,
    size: impl Fn(&str, Id) -> Size,
) -> Layout {
    let builder = Builder {
        parents,
        size,
        gap: gaps.between,
    };
    let mut all = builder.build(root, 0, "", 1.0);
    let top = all
        .extent
        .values()
        .map(|e| e.0)
        .fold(f64::INFINITY, f64::min);
    all.shift(-top);
    let height = all.extent.values().map(|e| e.1).fold(0.0, f64::max);

    let mut columns: Vec<(f64, f64)> = vec![(0.0, 0.0); all.extent.len()];
    for p in &all.people {
        columns[p.generation].1 = columns[p.generation].1.max(p.size.width);
    }
    let mut x = 0.0;
    for column in &mut columns {
        column.0 = x;
        x += column.1 + gaps.depth;
    }

    let nodes = all
        .people
        .into_iter()
        .map(|p| {
            let (start, width) = columns[p.generation];
            Node {
                key: p.key,
                id: p.id,
                generation: p.generation,
                x: start,
                y: p.axis - p.size.above,
                width: p.size.width,
                height: p.size.above + p.size.below,
                axis: p.axis,
                stem_end: start + if p.open { p.size.width } else { width },
            }
        })
        .collect();
    let links = all
        .joins
        .into_iter()
        .map(|j| Link {
            parent: j.parent,
            from: (columns[j.generation].0 + columns[j.generation].1, j.from),
            to: (columns[j.generation + 1].0, j.to),
        })
        .collect();
    Layout {
        nodes,
        links,
        columns,
        width: x - gaps.depth,
        height,
    }
}

#[cfg(test)]
mod tests {
    use pramen_core::Kind;

    use super::*;

    const GAPS: Gaps = Gaps {
        between: 10.0,
        depth: 40.0,
    };

    fn person(n: u32) -> Id {
        Id::new(Kind::Person, n)
    }

    /// Ahnentafel numbering: the father of n is 2n, the mother 2n + 1.
    fn tree(known: &[u32]) -> Layout {
        let find = |n: u32| known.contains(&n).then(|| person(n));
        layout(
            person(1),
            GAPS,
            |id| Parents {
                father: find(id.number * 2),
                mother: find(id.number * 2 + 1),
            },
            |_, id| Size {
                width: 80.0 + f64::from(id.number % 7) * 9.0,
                above: 30.0,
                below: 20.0,
            },
        )
    }

    fn node<'a>(tree: &'a Layout, key: &str) -> &'a Node {
        tree.nodes.iter().find(|n| n.key == key).unwrap()
    }

    fn overlaps(tree: &Layout) -> usize {
        let hit = |a: &Node, b: &Node| {
            a.x < b.x + b.width
                && b.x < a.x + a.width
                && a.y < b.y + b.height
                && b.y < a.y + a.height
        };
        let nodes = &tree.nodes;
        (0..nodes.len())
            .map(|i| nodes[i + 1..].iter().filter(|b| hit(&nodes[i], b)).count())
            .sum()
    }

    #[test]
    fn nobody_overlaps_in_full_and_lopsided_trees() {
        let full: Vec<u32> = (1..128).collect();
        for known in [
            &full[..],
            &[1],
            &[1, 2, 4, 8, 16, 32],
            &[1, 3, 7, 15, 31],
            &[1, 2, 3, 5, 6, 11, 12, 13, 22, 23, 25, 26, 27],
        ] {
            let tree = tree(known);
            assert_eq!(tree.nodes.len(), known.len());
            assert_eq!(tree.links.len(), known.len() - 1);
            assert_eq!(overlaps(&tree), 0, "{known:?}");
        }
    }

    #[test]
    fn fathers_run_straight_and_the_two_sides_part() {
        let tree = tree(&(1..32).collect::<Vec<_>>());
        let axis = |key: &str| node(&tree, key).axis;
        assert!((axis("") - axis("ffff")).abs() < f64::EPSILON);
        assert!(axis("fm") < axis("f") && axis("f") < axis("m") && axis("m") < axis("mm"));
    }

    #[test]
    fn everything_lies_inside_the_reported_size() {
        let tree = tree(&(1..64).collect::<Vec<_>>());
        for n in &tree.nodes {
            assert!(n.x >= 0.0 && n.x + n.width <= tree.width, "{}", n.key);
            assert!(n.y >= 0.0 && n.y + n.height <= tree.height, "{}", n.key);
        }
    }

    #[test]
    fn a_mother_alone_continues_the_stem() {
        let tree = tree(&[1, 3]);
        assert!((node(&tree, "m").axis - node(&tree, "").axis).abs() < f64::EPSILON);
    }

    #[test]
    fn a_circle_in_the_data_ends() {
        let loops = layout(
            person(1),
            GAPS,
            |_| Parents {
                father: Some(person(1)),
                mother: None,
            },
            |_, _| Size {
                width: 1.0,
                above: 1.0,
                below: 1.0,
            },
        );
        assert_eq!(loops.nodes.len(), MAX_GENERATIONS + 1);
    }
}
