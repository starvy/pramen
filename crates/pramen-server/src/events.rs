//! Tells browsers and programs about every change, whichever process made it, and which agents are at work.

use std::{convert::Infallible, time::Duration};

use axum::response::sse::{Event, KeepAlive, Sse};
use futures::{Stream, StreamExt as _, stream};
use pramen_engine::Presence;
use tokio::sync::watch;

use crate::App;

const POLL: Duration = Duration::from_millis(500);

pub fn stream(
    newest: watch::Receiver<u32>,
    mut working: watch::Receiver<Vec<Presence>>,
    mut stopped: watch::Receiver<bool>,
) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let updates = stream::unfold(newest, |mut newest| async move {
        newest.changed().await.ok()?;
        let number = *newest.borrow_and_update();
        Some((
            Ok(Event::default().event("change").data(number.to_string())),
            newest,
        ))
    });
    // Whoever opens the page later wants to know as well.
    working.mark_changed();
    let agents = stream::unfold(working, |mut working| async move {
        working.changed().await.ok()?;
        let event = Event::default().event("agents");
        let event = event.json_data(&*working.borrow_and_update()).ok()?;
        Some((Ok(event), working))
    });
    let updates = stream::select(updates, agents);
    let end = async move {
        let _ = stopped.wait_for(|stop| *stop).await;
    };
    Sse::new(updates.take_until(Box::pin(end))).keep_alive(KeepAlive::default())
}

/// Agents write to the project file from their own processes, so the file is what we have to watch.
pub async fn watch_changes(app: App, mut stopped: watch::Receiver<bool>) {
    let mut version = None;
    loop {
        tokio::select! {
            () = tokio::time::sleep(POLL) => {}
            _ = stopped.changed() => return,
        }
        let state = app
            .engine(|engine| {
                let changes = (engine.data_version()?, engine.last_change()?);
                Ok((changes, engine.working()))
            })
            .await;
        match state {
            Ok(((seen, newest), working)) => {
                app.working.send_if_modified(|old| {
                    let changed = *old != working;
                    *old = working;
                    changed
                });
                // The version also changes for things that are no change set, such as a suggestion.
                if version.replace(seen).is_some_and(|old| old != seen)
                    || *app.newest.borrow() != newest
                {
                    app.newest.send_replace(newest);
                }
            }
            Err(problem) => tracing::warn!("watching for changes: {}", problem.detail),
        }
    }
}
