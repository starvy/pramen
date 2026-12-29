//! From a fact to the writing it rests on: a light runs up the line of the family to the person, the page
//! rises where it stops, and the eye goes down to the entry.
//!
//! Nothing here is only for show. The light passes over the lines as they are, so a broken one stays broken,
//! and it ends in the same close look at the page that a click on the picture opens.

use std::sync::Arc;

use leptos::prelude::*;
use pramen_core::{Id, model::Certainty};
use wasm_bindgen::{JsCast, closure::Closure};
use web_sys::HtmlImageElement;

use crate::{
    app::State,
    canvas::{Canvas, View},
    chart::{CARD, Card, Chart, Line},
    class::class,
    flight::{Flight, Pace, ease, is_still, play},
    icon::{Icon, icon},
    layout::Node,
    model::{ClaimView, PersonView, Relative, sized},
    record::Badge,
    route::Page,
    text,
    tree::{connector, person, stem},
    viewer::Shown,
    word,
};

/// From the left edge of a card to the middle of its face.
const RING: f64 = 24.0;
/// How near the light comes in the end.
const NEAR: f64 = 1.5;
/// The whole way is shown from the start, unless that takes a smaller scale.
const FAR: f64 = 0.4;
/// Length of the gleam that the light draws behind it.
const GLEAM: f64 = 90.0;

#[derive(Debug, Clone, PartialEq)]
pub struct Journey {
    person: Id,
    shown: Shown,
    pub stage: Stage,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Stage {
    /// The light is on its way through the tree.
    Upstream,
    /// The page comes up from this point of the window.
    Rising((f64, f64)),
    /// The eye goes to the entry.
    Closing,
}

/// The fact that somebody follows.
#[derive(Debug, Clone, PartialEq)]
pub struct Fact {
    who: Relative,
    what: &'static str,
    said: String,
    certainty: Certainty,
}

/// Where a fact leads, if one can see the writing it rests on.
fn destination(who: &Relative, c: &ClaimView) -> Option<Shown> {
    if c.certainty == Certainty::Refuted {
        return None;
    }
    let parts = c.records.iter().flat_map(|r| &r.parts);
    let all: Vec<_> = parts.filter_map(|part| part.page.clone()).collect();
    let marked = all.iter().position(|sight| sight.region.is_some());
    let said = [
        c.other.as_ref().map(|other| other.name.clone()),
        Some(c.value.clone()),
        c.date.map(text::date),
        c.place.as_ref().map(|place| place.name.clone()),
        Some(c.house.clone()),
    ];
    let said: Vec<String> = said
        .into_iter()
        .flatten()
        .filter(|s| !s.is_empty())
        .collect();
    (!all.is_empty()).then(|| Shown {
        all: Arc::new(all),
        at: marked.unwrap_or_default(),
        fact: Some(Fact {
            who: who.clone(),
            what: text::claim(c.kind),
            said: said.join(", "),
            certainty: c.certainty,
        }),
    })
}

/// The first fact about somebody that leads to a marked entry, or at least to a page.
fn best(p: &PersonView) -> Option<Shown> {
    let facts = || p.life.iter().chain(&p.parents).chain(&p.work);
    let mut shown: Vec<Shown> = facts().filter_map(|c| destination(&p.person, c)).collect();
    let marked = shown.iter().position(|s| s.all[s.at].region.is_some());
    (!shown.is_empty()).then(|| shown.swap_remove(marked.unwrap_or_default()))
}

/// Begins the journey for a fact. A quiet sign at its side; nothing where no page can be seen.
pub fn follow_fact(who: &Relative, c: &ClaimView) -> Option<impl IntoView + use<>> {
    let label = format!("{}: {}", word::to_the_source(), text::claim(c.kind));
    destination(who, c).map(|shown| start(who.id, shown, "follow", &label, false))
}

/// The same for a person, in words.
pub fn follow_person(p: &PersonView) -> Option<impl IntoView + use<>> {
    let label = word::to_the_source();
    best(p).map(|shown| start(p.person.id, shown, "plain-button", label, true))
}

fn start(
    person: Id,
    shown: Shown,
    class: &'static str,
    label: &str,
    worded: bool,
) -> impl IntoView + use<> {
    let state = expect_context::<State>();
    let go = move |e: leptos::ev::MouseEvent| {
        // The keyboard clicks without a place.
        let at = if e.detail() == 0 {
            let size =
                |length: Result<_, _>| length.ok().and_then(|l: wasm_bindgen::JsValue| l.as_f64());
            let (w, h) = (size(window().inner_width()), size(window().inner_height()));
            (w.unwrap_or(1200.0) / 2.0, h.unwrap_or(800.0) / 2.0)
        } else {
            (f64::from(e.client_x()), f64::from(e.client_y()))
        };
        state.travel(person, shown.clone(), at);
    };
    let label = label.to_owned();
    let words = worded.then(|| label.clone());
    view! {
        <button class=class title=(!worded).then(|| label.clone()) aria-label=label.clone() on:click=go>
            {icon(Icon::Source)}
            {words}
        </button>
    }
}

impl State {
    /// Follows a fact about `person` to its page. `from` is where in the window it was asked for.
    fn travel(self, person: Id, shown: Shown, from: (f64, f64)) {
        if is_still() {
            self.shown.set(Some(shown));
            return;
        }
        self.fetch(&sized(&shown.all[shown.at].page, 2000));
        self.hurry.set(false);
        let in_tree = matches!(self.page.get_untracked(), Page::Tree(_))
            && self
                .chart
                .with_untracked(|c| c.as_ref().is_some_and(|c| c.find(person).is_some()));
        self.journey.set(Some(Journey {
            person,
            shown: shown.clone(),
            stage: if in_tree {
                Stage::Upstream
            } else {
                Stage::Rising(from)
            },
        }));
        if !in_tree {
            self.shown.set(Some(shown));
        }
    }

    /// Fetches the page while the light is under way, so that nobody waits for it at the end.
    fn fetch(self, page: &str) {
        self.fetched.set(false);
        let Ok(image) = HtmlImageElement::new() else {
            return self.fetched.set(true);
        };
        // What went wrong is said where the page should be.
        let done = Closure::once_into_js(move || self.fetched.set(true));
        image.set_onload(Some(done.unchecked_ref()));
        image.set_onerror(Some(done.unchecked_ref()));
        image.set_src(page);
    }

    /// How a movement of the journey goes on.
    pub fn pace(self) -> Pace {
        match self.journey.with_untracked(Option::is_some) {
            false => Pace::Stop,
            true if self.hurry.get_untracked() => Pace::Skip,
            true => Pace::On,
        }
    }

    pub fn set_stage(self, stage: Stage) {
        self.journey.update(|journey| {
            if let Some(journey) = journey {
                journey.stage = stage;
            }
        });
    }
}

/// The line from the person in the centre to somebody, as the light goes along it.
#[derive(Debug, Clone, PartialEq)]
struct Way {
    /// Positions in the pedigree, from the centre on.
    keys: Vec<String>,
    /// Of the person it leads to.
    line: Line,
    /// Points close together, with the length of the way up to each.
    points: Vec<(f64, f64, f64)>,
    /// The length of the way up to each person.
    reached: Vec<f64>,
    /// Where it ends: the face, or the dot of a relative on the tray of the last person.
    end: (f64, f64),
}

impl Way {
    fn new(chart: &Chart, person: Id) -> Option<Self> {
        let people = || chart.layout.nodes.iter().zip(&chart.cards);
        let on_card = |card: &Card| card.id == person || card.rows.iter().any(|r| r.id == person);
        let (last, card) = people()
            .filter(|(_, card)| on_card(card))
            .min_by_key(|(node, card)| (card.id != person, node.key.len()))?;
        let keys: Vec<String> = (0..=last.key.len())
            .map(|n| last.key[..n].to_owned())
            .collect();
        let nodes: Vec<&Node> = keys
            .iter()
            .map(|key| people().map(|(n, _)| n).find(|n| n.key == *key))
            .collect::<Option<_>>()?;
        let first = nodes[0];
        let mut way = Self {
            points: vec![(0.0, first.x + RING, first.axis)],
            line: card.line,
            reached: vec![0.0],
            end: (last.x + RING, last.axis),
            keys,
        };
        for pair in nodes.windows(2) {
            let (child, parent) = (pair[0], pair[1]);
            way.curve((child.x + child.width, child.axis), (parent.x, parent.axis));
            way.line((parent.x + RING, parent.axis));
            way.reached.push(way.length());
        }
        if card.id != person {
            let (x, y, _) = chart.find(person)?;
            way.end = (x + 18.0, y);
        }
        Some(way)
    }

    fn length(&self) -> f64 {
        self.points.last().map_or(0.0, |p| p.0)
    }

    fn path(&self) -> String {
        let points = self.points.iter();
        let points: Vec<_> = points.map(|(_, x, y)| format!("{x:.1} {y:.1}")).collect();
        format!("M{}", points.join("L"))
    }

    fn line(&mut self, (x, y): (f64, f64)) {
        let (gone, old_x, old_y) = *self.points.last().expect("it starts with a point");
        self.points
            .push((gone + (x - old_x).hypot(y - old_y), x, y));
    }

    /// As the lines of the tree run.
    fn curve(&mut self, (x1, y1): (f64, f64), (x2, y2): (f64, f64)) {
        const STEPS: u32 = 24;
        self.line((x1, y1));
        let middle = f64::midpoint(x1, x2);
        for n in 1..=STEPS {
            let t = f64::from(n) / f64::from(STEPS);
            let s = 1.0 - t;
            let mix = |a: f64, b: f64, c: f64, d: f64| {
                s * s * s * a + 3.0 * s * s * t * b + 3.0 * s * t * t * c + t * t * t * d
            };
            self.line((mix(x1, middle, middle, x2), mix(y1, y1, y2, y2)));
        }
    }

    /// The point after this length of the way.
    fn at(&self, gone: f64) -> (f64, f64) {
        let next = self.points.partition_point(|p| p.0 < gone);
        let Some(&(end, x, y)) = self.points.get(next) else {
            return self.points.last().map_or((0.0, 0.0), |p| (p.1, p.2));
        };
        let Some(&(start, from_x, from_y)) = next.checked_sub(1).map(|n| &self.points[n]) else {
            return (x, y);
        };
        let part = (gone - start) / (end - start);
        (from_x + (x - from_x) * part, from_y + (y - from_y) * part)
    }

    /// All of it in the frame, or its beginning if it is too long for that.
    fn overview(&self, now: View, (width, height): (f64, f64)) -> View {
        let bounds = self.points.iter().fold(
            (
                f64::INFINITY,
                f64::NEG_INFINITY,
                f64::INFINITY,
                f64::NEG_INFINITY,
            ),
            |(l, r, t, b), (_, x, y)| (l.min(*x), r.max(*x), t.min(*y), b.max(*y)),
        );
        let (left, right) = (bounds.0 - RING, bounds.1 + 200.0);
        let (top, bottom) = (bounds.2 - CARD, bounds.3 + CARD);
        let whole = (width * 0.86 / (right - left)).min(height * 0.72 / (bottom - top));
        let is_whole = whole >= FAR;
        let scale = if is_whole {
            // Nobody who sees all of it already is taken further away or nearer.
            now.scale.clamp(whole.min(0.8), whole)
        } else {
            0.7
        };
        let x = if is_whole {
            (width - (left + right) * scale) / 2.0
        } else {
            width * 0.12 - left * scale
        };
        let y = if is_whole {
            (height - (top + bottom) * scale) / 2.0
        } else {
            height / 2.0 - self.points[0].2 * scale
        };
        View { x, y, scale }
    }

    /// What is seen when the light has gone this part of its time from `first`, and where the light is.
    fn seen(&self, first: View, part: f64, (width, height): (f64, f64)) -> (View, f64) {
        let gone = self.length() * part * part * (3.0 - 2.0 * part);
        let (x, y) = self.at(gone);
        let (x, y) = if part >= 1.0 { self.end } else { (x, y) };
        // From looking at the whole to looking at the light.
        let on_light = ease((part / 0.75).min(1.0));
        let middle = (
            (width / 2.0 - first.x) / first.scale,
            (height / 2.0 - first.y) / first.scale,
        );
        let eye = (
            middle.0 + (x - middle.0) * on_light,
            middle.1 + (y - middle.1) * on_light,
        );
        let scale = first.scale * (NEAR / first.scale).powf(ease(part));
        let view = View {
            x: width / 2.0 - eye.0 * scale,
            y: height / 2.0 - eye.1 * scale,
            scale,
        };
        (view, gone)
    }
}

/// Lies over the tree while the light is under way: a mist, and the line it follows clear above it.
#[component]
pub fn Upstream(canvas: Canvas) -> impl IntoView {
    let state = expect_context::<State>();
    let person = Memo::new(move |_| state.journey.with(|j| j.as_ref().map(|j| j.person)));
    let gone = RwSignal::new(0.0_f64);
    let arrived = RwSignal::new(false);
    let before = StoredValue::new(None::<View>);
    let way = Memo::new(move |_| {
        let person = person.get()?;
        // Nothing moves while it is under way, even if an agent adds somebody.
        state
            .chart
            .with_untracked(|c| Way::new(c.as_ref()?, person))
    });
    Effect::new(move |_| {
        let Some(way) = way.get() else {
            if let Some(before) = before.try_update_value(Option::take).flatten() {
                back(canvas, before);
            }
            return;
        };
        gone.set(0.0);
        arrived.set(false);
        let now = canvas.view.get_untracked();
        before.set_value(Some(now));
        run(state, canvas, way, gone, arrived);
    });
    move || {
        let way = way.get()?;
        let drawing = state
            .chart
            .with_untracked(|c| c.as_ref().map(|c| drawing(c, &way, gone)))?;
        let (x, y) = way.end;
        let look = format!("sheet way {}", way.line.class());
        let place = move || {
            let (x, y) = way.at(gone.get());
            format!("transform: translate({x:.1}px, {y:.1}px)")
        };
        Some(view! {
            <div class="mist"></div>
            <div class=look inert style=move || canvas.view.get().transform()>
                {drawing}
                <i class="light" class:out=arrived style=place></i>
                {move || arrived.get().then(|| view! {
                    <i class="spring" style=format!("left:{x:.1}px;top:{y:.1}px")><b></b><b></b><b></b></i>
                })}
            </div>
        })
    }
}

/// The tree lies again as it was left.
fn back(canvas: Canvas, before: View) {
    let flight = Flight::new(canvas.view.get_untracked(), before, canvas.size());
    let view = canvas.view;
    let pace = move || {
        if view.is_disposed() {
            Pace::Stop
        } else {
            Pace::On
        }
    };
    play(0.45, pace, move |t| view.set(flight.at(ease(t))), || ());
}

fn once_fetched(state: State, pace: impl Fn() -> Pace + 'static, then: impl FnOnce() + 'static) {
    if state.fetched.get_untracked() {
        then();
    } else if pace() != Pace::Stop {
        request_animation_frame(move || once_fetched(state, pace, then));
    }
}

fn run(state: State, canvas: Canvas, way: Way, gone: RwSignal<f64>, arrived: RwSignal<bool>) {
    #[allow(clippy::cast_precision_loss)] // a handful of generations
    let generations = (way.keys.len() - 1) as f64;
    let frame = canvas.size();
    let view = canvas.view;
    let pace = move || {
        if view.is_disposed() {
            Pace::Stop
        } else {
            state.pace()
        }
    };
    let first = way.overview(view.get_untracked(), frame);
    let to_start = Flight::new(view.get_untracked(), first, frame);
    let seconds = (to_start.length() * 0.6).clamp(0.35, 0.9);
    let rise = {
        let end = way.end;
        move || {
            arrived.set(true);
            // The rings open before the page comes out of them, and go on until it can.
            let open = move || {
                state.set_stage(Stage::Rising(canvas.outside(end)));
                let shown = |j: &Option<Journey>| j.as_ref().map(|j| j.shown.clone());
                state.shown.set(state.journey.with_untracked(shown));
            };
            play(0.45, pace, |_| (), move || once_fetched(state, pace, open));
        }
    };
    let up = move || {
        let seconds = generations.mul_add(0.34, 0.9).min(3.2);
        let frames = move |t: f64| {
            let (seen, at) = way.seen(first, t, frame);
            view.set(seen);
            gone.set(at);
        };
        play(seconds, pace, frames, rise);
    };
    play(seconds, pace, move |t| view.set(to_start.at(ease(t))), up);
}

/// The people and lines of the way, which light up one after the other.
fn drawing(chart: &Chart, way: &Way, gone: RwSignal<f64>) -> impl IntoView + use<> {
    let nobody = Memo::new(|_| None);
    let proven = |key: &str| {
        let mut links = chart.layout.links.iter().zip(&chart.links);
        links
            .find(|(link, _)| link.parent == key)
            .is_none_or(|(_, branch)| branch.proven)
    };
    let lit = move |at: f64| Memo::new(move |_| gone.get() >= at);
    let mut drawn = Vec::new();
    let mut people = Vec::new();
    for (n, key) in way.keys.iter().enumerate() {
        let mut nodes = chart.layout.nodes.iter().zip(&chart.cards);
        let Some((node, card)) = nodes.find(|(node, _)| node.key == *key) else {
            continue;
        };
        let here = lit(way.reached[n] - RING);
        // The line to them starts to show as soon as the light has left their child.
        let from = n.checked_sub(1).map_or(0.0, |n| way.reached[n] + 1.0);
        let coming = lit(from);
        let mut links = chart.layout.links.iter().zip(&chart.links);
        let link = links
            .find(|(link, _)| link.parent == *key)
            .map(|(link, branch)| connector(link, *branch));
        drawn.push(view! {
            <g class:lit=coming>{link}</g>
            <g class:lit=here>{stem(node, card, proven(key))}</g>
        });
        people.push(view! { <div class="stop" class:lit=here>{person(node, card, nobody)}</div> });
    }
    let (length, path) = (way.length(), way.path());
    view! {
        <svg class="lines" width=chart.layout.width height=chart.layout.height aria-hidden="true">
            {drawn}
            {[GLEAM, GLEAM / 2.0, GLEAM / 5.0].map(|long| view! {
                <path
                    class="gleam"
                    d=path.clone()
                    stroke-dasharray=format!("{long} {:.0}", length + 2.0 * GLEAM)
                    style=move || format!("stroke-dashoffset: {:.1}", long - gone.get())
                />
            })}
        </svg>
        {people}
    }
}

/// Takes every click while the journey lasts and goes straight to its end.
#[component]
pub fn Skip() -> impl IntoView {
    let state = expect_context::<State>();
    let on = Memo::new(move |_| state.journey.with(Option::is_some));
    let skip = move || state.hurry.set(true);
    move || {
        on.get().then(|| {
            view! {
                <div class="skip" on:pointerdown=move |_| skip() on:wheel=move |_| skip()>
                    <button on:click=move |_| skip()>{word::skip()}</button>
                </div>
            }
        })
    }
}

impl Fact {
    /// How the line of the family is drawn under the entry: broken, if the fact is not certain.
    pub fn underline(&self) -> String {
        let sure = self.certainty == Certainty::Certain;
        class(
            "underline",
            &[(self.who.line.class(), true), ("dashed", !sure)],
        )
    }
}

/// What somebody followed here, above the words that say it.
pub fn followed(fact: Fact) -> impl IntoView {
    let Fact {
        who,
        what,
        said,
        certainty,
    } = fact;
    view! {
        <div class=format!("followed {}", who.line.class())>
            <p class="what">{who.name}", "{what.to_lowercase()}</p>
            <p class="said">{said}</p>
            {(certainty != Certainty::Certain).then(|| view! { <Badge certainty /> })}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn way() -> Way {
        let mut way = Way {
            keys: vec![String::new(), "f".into()],
            points: vec![(0.0, 24.0, 100.0)],
            line: Line::Root,
            reached: vec![0.0],
            end: (324.0, 40.0),
        };
        way.curve((200.0, 100.0), (300.0, 40.0));
        way.line((324.0, 40.0));
        way.reached.push(way.length());
        way
    }

    #[test]
    fn the_light_goes_from_one_end_to_the_other() {
        let way = way();
        assert_eq!(way.at(0.0), (24.0, 100.0));
        assert_eq!(way.at(way.length() + 5.0), (324.0, 40.0));
        assert!(way.length() > 316.0 && way.length() < 340.0);
        let points: Vec<f64> = (0..50).map(|n| way.at(f64::from(n) * 6.0).0).collect();
        assert!(points.is_sorted());
    }

    #[test]
    fn it_is_in_sight_all_the_way_and_in_the_middle_at_the_end() {
        let way = way();
        let frame = (1200.0, 800.0);
        let now = View {
            x: 0.0,
            y: 0.0,
            scale: 0.9,
        };
        let first = way.overview(now, frame);
        for n in 0..=20 {
            let (view, gone) = way.seen(first, f64::from(n) / 20.0, frame);
            let (x, y) = way.at(gone);
            let (x, y) = (x * view.scale + view.x, y * view.scale + view.y);
            assert!(
                x > 60.0 && x < 1140.0 && y > 60.0 && y < 740.0,
                "{n}: {x} {y}"
            );
        }
        let (view, _) = way.seen(first, 1.0, frame);
        let end = way.end.0 * view.scale + view.x;
        assert!((end - 600.0).abs() < 0.01);
    }
}
