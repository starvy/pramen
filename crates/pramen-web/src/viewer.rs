//! One page or picture over everything else, as close as one likes: it opens at the entry, the whole page is
//! around it, and what it says stands beside it.

use std::sync::Arc;

use leptos::{ev, html, prelude::*};
use pramen_core::{Id, Kind, Region};
use web_sys::HtmlImageElement;

use crate::{
    app::State,
    canvas::{Canvas, View},
    flight::{Flight, Pace, ease, play},
    icon::{Icon, icon},
    journey::{Fact, Skip, Stage, followed},
    model::{self, Sight, sized},
    record::{Picture, words},
    route::href,
    word,
};

/// Width of a page in units of the canvas, whatever its picture has in pixels.
const PAGE: f64 = 1000.0;
/// Screens narrower than this are held in the hand.
const PHONE: f64 = 720.0;
/// Paper left visible around an entry.
const MARGIN: f64 = 0.94;

/// What is open, among those one can go on to.
#[derive(Debug, Clone, PartialEq)]
pub struct Shown {
    pub all: Arc<Vec<Sight>>,
    pub at: usize,
    /// What somebody followed to get here.
    pub fact: Option<Fact>,
}

/// The entry of one of `all`, which opens in the viewer. The link stays a link for another tab.
#[component]
pub fn Close(all: Arc<Vec<Sight>>, at: usize, side: u32) -> impl IntoView {
    let state = expect_context::<State>();
    let sight = all.get(at).cloned();
    let open = move |e: ev::MouseEvent| {
        if e.ctrl_key() || e.meta_key() || e.shift_key() {
            return;
        }
        e.prevent_default();
        let all = Arc::clone(&all);
        state.shown.set(Some(Shown {
            all,
            at,
            fact: None,
        }));
    };
    sight.map(|sight| {
        view! {
            <a class="close-look" href=sized(&sight.page, 5000) title=word::look_closer() on:click=open>
                <Picture src=sized(&sight.entry, side) alt=format!("{} {}", sight.title, sight.label) />
            </a>
        }
    })
}

/// How the region, or the page if there is none, fills the frame.
fn fit(region: Region, ratio: f64, (width, height): (f64, f64)) -> View {
    let (w, h) = (region.w * PAGE, region.h * PAGE * ratio);
    let whole = (width / w).min(height / h) * MARGIN;
    // A line of writing would be too small to read across a phone.
    let scale = if region == Region::FULL || width >= PHONE {
        whole.min(4.0)
    } else {
        whole.max(height * 0.3 / h).min(4.0)
    };
    let place = |start: f64, length: f64, room: f64| {
        let spare = (room - length * scale) / 2.0;
        spare.max(room * (1.0 - MARGIN) / 2.0) - start * scale
    };
    View {
        x: place(region.x * PAGE, w, width),
        y: place(region.y * PAGE * ratio, h, height),
        scale,
    }
}

#[component]
pub fn Viewer() -> impl IntoView {
    let state = expect_context::<State>();
    let dialog = NodeRef::<html::Dialog>::new();
    let is_open = Memo::new(move |_| state.shown.with(Option::is_some));
    Effect::new(move |_| {
        let Some(dialog) = dialog.get() else { return };
        if is_open.get() {
            // Fails only for a dialog that is open already.
            let _ = dialog.show_modal();
        } else {
            dialog.close();
        }
    });
    let sight = Memo::new(move |_| {
        state
            .shown
            .with(|s| s.as_ref().and_then(|s| s.all.get(s.at).cloned()))
    });
    let count = Memo::new(move |_| {
        state
            .shown
            .with(|s| s.as_ref().map_or((0, 0), |s| (s.at, s.all.len())))
    });
    let step = move |by: isize| {
        state.shown.update(|shown| {
            if let Some(s) = shown
                && let Some(next) = s.at.checked_add_signed(by).filter(|n| *n < s.all.len())
            {
                s.at = next;
            }
        });
    };
    let reached = Memo::new(move |_| state.journey.with(|j| j.as_ref().map(|j| j.stage)));
    let on_key = move |e: ev::KeyboardEvent| {
        match e.key().as_str() {
            "PageUp" => step(-1),
            "PageDown" => step(1),
            _ => return,
        }
        e.prevent_default();
    };
    let arrow = move |by: isize,
                      label: &'static str,
                      class: &'static str,
                      there: fn((usize, usize)) -> bool| {
        view! {
            <button class=class title=label aria-label=label hidden=move || !there(count.get()) on:click=move |_| step(by)>
                {icon(Icon::Down)}
            </button>
        }
    };
    view! {
        <dialog
            class="viewer"
            node_ref=dialog
            class:rising=move || matches!(reached.get(), Some(Stage::Upstream | Stage::Rising(_)))
            class:closing=move || reached.get() == Some(Stage::Closing)
            on:close=move |_| {
                state.journey.set(None);
                state.shown.set(None);
            }
            on:keydown=on_key
        >
            {move || sight.get().map(|sight| view! { <Page sight dialog /> })}
            {arrow(-1, word::previous(), "step before", |(at, _)| at > 0)}
            {arrow(1, word::next_one(), "step after", |(at, all)| at + 1 < all)}
            <Skip />
        </dialog>
    }
}

#[component]
fn Page(sight: Sight, dialog: NodeRef<html::Dialog>) -> impl IntoView {
    let state = expect_context::<State>();
    let canvas = Canvas::new((0.1, 8.0));
    let Canvas { frame, view, .. } = canvas;
    // Height by width, known once the picture is there.
    let ratio = RwSignal::new(None::<f64>);
    let sharp = RwSignal::new(false);
    let entry = sight.region.unwrap_or(Region::FULL);
    let show = move |region: Region| {
        if let Some(ratio) = ratio.get_untracked() {
            view.set(fit(region, ratio, canvas.size()));
        }
    };
    let on_load = move |e: ev::Event| {
        let img: HtmlImageElement = event_target(&e);
        ratio.set(Some(
            f64::from(img.natural_height()) / f64::from(img.natural_width().max(1)),
        ));
        match state
            .journey
            .with_untracked(|j| j.as_ref().map(|j| j.stage))
        {
            Some(Stage::Rising(from)) => arrive(state, canvas, entry, ratio, from),
            _ => show(entry),
        }
    };
    let on_key = move |e: ev::KeyboardEvent| {
        match e.key().as_str() {
            "0" | "Home" => show(entry),
            key if canvas.on_key(key) => {}
            _ => return,
        }
        e.prevent_default();
    };
    let failed = RwSignal::new(false);
    let travelling = Memo::new(move |_| state.journey.with(Option::is_some));
    let fact = state.shown.with_untracked(|s| s.as_ref()?.fact.clone());
    let underline = fact.as_ref().map(Fact::underline);
    let beside = beside(state, sight.about, fact);
    let has_words = beside.is_some();
    let reading = RwSignal::new(true);
    let place = move || {
        let Region { x, y, w, h } = entry;
        let tall = PAGE * ratio.get().unwrap_or_default();
        format!(
            "left:{:.1}px;top:{:.1}px;width:{:.1}px;height:{:.1}px",
            x * PAGE,
            y * tall,
            w * PAGE,
            h * tall
        )
    };
    let tool = |class: &'static str, label: &'static str, what: Icon, act: Box<dyn Fn()>| {
        view! { <button class=class title=label aria-label=label on:click=move |_| act()>{icon(what)}</button> }
    };
    let close = move || {
        if let Some(dialog) = dialog.get_untracked() {
            dialog.close();
        }
    };
    view! {
        <header>
            <p>
                <a href=href(sight.about) on:click=move |_| close()>{sight.title.clone()}</a>
                <span>{sight.label}</span>
            </p>
            <div class="looks">
                {sight.region.is_some().then(|| view! {
                    <button class="words" on:click=move |_| show(entry)>{word::the_entry()}</button>
                    <button class="words" on:click=move |_| show(Region::FULL)>{word::whole_page()}</button>
                })}
                {tool("zoom", word::zoom_out(), Icon::Minus, Box::new(move || canvas.zoom(0.8)))}
                {tool("zoom", word::zoom_in(), Icon::Plus, Box::new(move || canvas.zoom(1.25)))}
                {has_words.then(|| view! {
                    <button
                        title=word::words_beside()
                        aria-label=word::words_beside()
                        aria-pressed=move || reading.get().to_string()
                        on:click=move |_| reading.update(|r| *r = !*r)
                    >
                        {icon(Icon::Text)}
                    </button>
                })}
                {tool("close", word::close(), Icon::Cross, Box::new(close))}
            </div>
        </header>
        <div
            class="stage"
            node_ref=frame
            tabindex="0"
            autofocus
            role="group"
            aria-label=word::page_label()
            on:pointerdown=move |e| canvas.on_down(&e)
            on:pointermove=move |e| canvas.on_move(&e)
            on:pointerup=move |e| canvas.on_up(&e)
            on:pointercancel=move |e| canvas.on_up(&e)
            on:wheel=move |e| canvas.on_wheel(&e)
            on:keydown=on_key
            on:dblclick=move |_| canvas.zoom(1.6)
            on:dragstart=|e| e.prevent_default()
        >
            <div class="paper" class:ready=move || ratio.get().is_some() style=move || view.get().transform()>
                <img src=sized(&sight.page, 2000) alt=sight.title on:load=on_load on:error=move |_| {
                    failed.set(true);
                    state.journey.set(None);
                } />
                // The same once more with all its pixels, for a close look.
                {move || (ratio.get().is_some() && !travelling.get()).then(|| view! {
                    <img class="sharp" class:there=sharp src=sized(&sight.page, 5000) alt="" on:load=move |_| sharp.set(true) />
                })}
                {sight.region.is_some().then(|| view! { <div class="entry-frame" style=place>{underline.map(|class| view! { <i class=class></i> })}</div> })}
            </div>
            {move || failed.get().then(|| view! { <p class="missing">{word::no_image()}</p> })}
        </div>
        {beside.map(|beside| view! { <div class="beside" hidden=move || !reading.get()>{beside}</div> })}
    }
}

/// The page comes up from a point of the window, stays for a moment, and the eye goes down to the entry.
fn arrive(
    state: State,
    canvas: Canvas,
    entry: Region,
    ratio: RwSignal<Option<f64>>,
    (x, y): (f64, f64),
) {
    /// Width of the page when it appears, in pixels.
    const SMALL: f64 = 40.0;
    let (view, frame) = (canvas.view, canvas.size());
    let ratio = ratio.get_untracked().unwrap_or(1.0);
    let (x, y) = canvas.inside(x, y);
    let point = View {
        x: x - SMALL / 2.0,
        y: y - SMALL * ratio / 2.0,
        scale: SMALL / PAGE,
    };
    let whole = fit(Region::FULL, ratio, frame);
    let near = fit(entry, ratio, frame);
    let pace = move || {
        if view.is_disposed() {
            Pace::Stop
        } else {
            state.pace()
        }
    };
    let up = Flight::new(point, whole, frame);
    let down = Flight::new(whole, near, frame);
    let seconds = down.length().mul_add(0.5, 0.9).clamp(1.2, 2.2);
    let end = move || state.journey.set(None);
    let close = move || {
        state.set_stage(Stage::Closing);
        play(seconds, pace, move |t| view.set(down.at(ease(t))), end);
    };
    let look = move || play(0.45, pace, |_| (), close);
    view.set(point);
    // Out of the water at once, and slower and slower.
    let rise = |t: f64| 1.0 - (1.0 - t).powi(3);
    play(1.1, pace, move |t| view.set(up.at(rise(t))), look);
}

/// What was followed here, and what a record says, if anything of it was read.
fn beside(state: State, about: Id, fact: Option<Fact>) -> Option<AnyView> {
    let says = says(state, about);
    if says.is_none() && fact.is_none() {
        return None;
    }
    Some(view! { {fact.map(followed)}{says} }.into_any())
}

fn says(state: State, about: Id) -> Option<AnyView> {
    if about.kind != Kind::Record {
        return None;
    }
    let record = state.with_untracked(|p| {
        state
            .lines
            .with_untracked(|lines| model::record(p, lines, about))
    })?;
    let silent = record.transcription.is_empty() && record.summary.is_empty();
    (!silent).then(|| words(&record).into_any())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_entry_fills_the_frame_and_stays_readable_on_a_phone() {
        let line = Region::new(0.1, 0.5, 0.8, 0.05).unwrap();
        let wide = fit(line, 1.5, (1600.0, 900.0));
        let (left, right) = (100.0 * wide.scale + wide.x, 900.0 * wide.scale + wide.x);
        assert!(left > 0.0 && right < 1600.0 && right - left > 1450.0);
        let phone = fit(line, 1.5, (390.0, 800.0));
        assert!(75.0 * phone.scale >= 239.0);
        // It starts at the beginning of the line.
        assert!((0.0..20.0).contains(&(100.0 * phone.scale + phone.x)));
        let page = fit(Region::FULL, 1.5, (390.0, 800.0));
        assert!(PAGE * page.scale < 390.0);
    }
}
