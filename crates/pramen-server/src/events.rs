//! Tells browsers and programs about every change, whichever process made it.

use std::{convert::Infallible, time::Duration};

use axum::response::sse::{Event, KeepAlive, Sse};
use futures::{Stream, StreamExt as _, stream};
use tokio::sync::watch;

use crate::App;

const POLL: Duration = Duration::from_millis(500);

pub fn stream(
    newest: watch::Receiver<u32>,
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
            .engine(|engine| Ok((engine.data_version()?, engine.last_change()?)))
            .await;
        match state {
            Ok((seen, newest)) => {
                // The version also changes for things that are no change set, such as a review.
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
