//! Entities as data, for programs. Agents read the same as text, which costs them less.

use pramen_core::{Finding, Id, Kind, Project, check};
use serde::Serialize;
use serde_json::Value;

use crate::{Act, Engine, EngineError, Look, Result, find, render};

/// An entity with what somebody needs to change it.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Entry {
    pub id: Id,
    /// How often it was changed. Send it back with an edit, so that nobody's work is overwritten.
    pub rev: u32,
    /// The change set that last touched it.
    pub changed: u32,
    /// One line that says what it is.
    pub label: String,
    pub data: Value,
}

fn entry(project: &Project, id: Id) -> Option<Entry> {
    let stored = project.stored(id)?;
    Some(Entry {
        id,
        rev: stored.rev,
        changed: stored.changed,
        label: render::line(project, id),
        data: stored.entity.to_json(),
    })
}

impl Engine {
    pub fn entry(&mut self, id: Id) -> Result<Entry> {
        let entry = entry(&*self.project()?, id).ok_or(EngineError::Missing(id))?;
        self.note(Act::Reading, &[id], Look::default());
        Ok(entry)
    }

    /// Entities that match `query`, best first, or all by id if it is empty. Gives the number of all matches
    /// and those from `offset` on.
    pub fn entries(
        &mut self,
        query: &str,
        kind: Option<Kind>,
        offset: usize,
        limit: usize,
    ) -> Result<(usize, Vec<Entry>)> {
        self.note(Act::Searching, &[], Look::default());
        let project = self.project()?;
        let ids: Vec<Id> = if query.trim().is_empty() {
            let all = project.iter().map(|(id, _)| id);
            all.filter(|id| kind.is_none_or(|k| k == id.kind)).collect()
        } else {
            find::find(&project, query, kind)
        };
        let page = ids.iter().skip(offset).take(limit);
        Ok((
            ids.len(),
            page.filter_map(|id| entry(&project, *id)).collect(),
        ))
    }

    pub fn findings(&mut self) -> Result<Vec<Finding>> {
        Ok(check::check(&*self.project()?))
    }
}
