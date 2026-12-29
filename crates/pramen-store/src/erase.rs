//! Forgetting for good, for somebody who asks to be removed.

use std::collections::BTreeSet;

use pramen_core::{Entity, Id};
use rusqlite::params;
use serde_json::Value;

use crate::{Result, Store, StoreError, backup, now};

impl Store {
    /// Removes entities, which must be deleted already, from history, suggestions and local backups.
    ///
    /// Changes that mention them are cut from history as well, and lose their reason, which may name them.
    pub fn erase(&mut self, ids: &BTreeSet<Id>) -> Result<()> {
        // Set before anything is deleted, so that the old content is overwritten in the file too.
        self.db.pragma_update(None, "secure_delete", true)?;
        let tx = self.db.transaction()?;
        let rows: Vec<(u32, u32, String, [Option<String>; 2])> = tx
            .prepare("SELECT set_number, position, entity, before, after FROM change")?
            .query_map([], |r| {
                Ok((r.get(0)?, r.get(1)?, r.get(2)?, [r.get(3)?, r.get(4)?]))
            })?
            .collect::<rusqlite::Result<_>>()?;
        for (set, position, entity, bodies) in rows {
            let id: Id = entity.parse().map_err(|e: pramen_core::id::IdError| {
                StoreError::Corrupt(entity.clone(), e.to_string())
            })?;
            let mentions = |text: &String| {
                let body = serde_json::from_str::<Value>(text)
                    .and_then(|body| Entity::from_json(id.kind, body));
                // What cannot be read cannot be shown to be harmless.
                body.map_or(true, |e| e.references().iter().any(|r| ids.contains(&r.id)))
            };
            if ids.contains(&id) || bodies.iter().flatten().any(mentions) {
                tx.execute(
                    "DELETE FROM change WHERE set_number = ?1 AND position = ?2",
                    [set, position],
                )?;
                tx.execute(
                    "UPDATE change_set SET erased = 1, reason = '(erased)', reviewed_at = coalesce(reviewed_at, ?2) WHERE number = ?1",
                    params![set, now()],
                )?;
            }
        }
        // Suggestions are few and can be made again.
        for id in ids {
            tx.execute(
                "DELETE FROM suggestion WHERE ops LIKE ?1 OR ops LIKE ?2",
                [format!("%\"{id}\"%"), format!("%[%{id}%]%")],
            )?;
        }
        tx.commit()?;
        self.db
            .execute_batch("VACUUM; PRAGMA wal_checkpoint(TRUNCATE);")?;
        backup::clear(&self.dir)?;
        backup::copy(&self.db, &self.dir, "daily-", 1)
    }
}
