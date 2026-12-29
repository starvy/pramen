//! The tree: cards with faces, joined by lines of ink, which can be dragged, zoomed and unfolded.

use std::collections::BTreeMap;

use leptos::{ev, prelude::*};
use pramen_core::{Id, model::Certainty};
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, KeyboardEvent, PointerEvent};

use crate::{
    app::State,
    canvas::{Canvas, View},
    chart::{
        Branch, CARD, Card, Chart, Detail, Doubt, Fold, GAP, Gap, ROW, Row, row_left, row_top,
    },
    class::class,
    edit::Role,
    editor::What,
    face::Face,
    icon::{Icon, icon},
    journey::Upstream,
    layout::{Link, Node},
    presence::AtWork,
    route::{Page, Route, href},
    text,
    welcome::{FirstQuestion, Welcome},
    word,
};

const PHONE: f64 = 720.0;
/// Below this scale a card shows its name only.
const FAR: f64 = 0.55;
/// The whole chart is shown at first if that takes no smaller scale than this.
const LEAST: f64 = 0.58;
/// Taken at the top by the names of the generations, and at the bottom by the tools.
const HEAD: f64 = 52.0;
const FOOT: f64 = 76.0;
/// Down to here nothing can be seen behind the names of the generations.
const HIDDEN: f64 = 24.0;

#[component]
pub fn Tree() -> impl IntoView {
    let state = expect_context::<State>();
    let known = Memo::new(move |_| state.chart.with(Option::is_some));
    let nobody = Memo::new(move |before| {
        // An agent may add people while somebody fills in the first form, which has to stay until it is saved.
        let typing = before == Some(&true) && state.typed.get();
        typing || state.with(|p| p.persons().next().is_none())
    });
    // Whom the first question is about to be asked for, right after the first people were entered.
    let asked = RwSignal::new(None::<Id>);
    move || match (nobody.get(), asked.get(), known.get()) {
        (true, ..) => view! { <Welcome asked /> }.into_any(),
        (false, Some(me), _) => view! { <FirstQuestion me asked /> }.into_any(),
        (false, None, true) => view! { <Drawing /> }.into_any(),
        (false, None, false) => view! {
            <div class="page empty"><h1>{word::no_root()}</h1><p>{word::no_root_help()}</p></div>
        }
        .into_any(),
    }
}

/// Where everybody stands, by position in the pedigree.
type Places = BTreeMap<String, (Id, f64, f64)>;

fn places(chart: &Chart) -> Places {
    let nodes = &chart.layout.nodes;
    nodes
        .iter()
        .map(|n| (n.key.clone(), (n.id, n.x, n.axis)))
        .collect()
}

/// The whole chart if it can be read that way, otherwise the centre and whoever fits beside it.
fn start(chart: &Chart, (width, height): (f64, f64)) -> View {
    let phone = width < PHONE;
    let margin = if phone { 16.0 } else { 40.0 };
    let (wide, high) = (width - 2.0 * margin, (height - HEAD - FOOT).max(CARD));
    let whole = (wide / chart.layout.width).min(high / chart.layout.height);
    if whole >= LEAST {
        let scale = whole.min(1.1);
        return View {
            x: (width - chart.layout.width * scale) / 2.0,
            y: HEAD + (high - chart.layout.height * scale) / 2.0,
            scale,
        };
    }
    // On a phone the parents fit beside their child, if they can be read that way.
    let scale = match chart.layout.columns.get(1) {
        Some((x, column)) if phone => (wide / (x + column)).clamp(0.7, 0.9),
        _ => 0.9,
    };
    let x = ((width - chart.layout.width * scale) / 2.0).max(margin);
    // Centred over what is seen of it, which may be less than the chart is high.
    let nodes = chart.layout.nodes.iter();
    let seen: Vec<_> = nodes
        .filter(|n| x + (n.x + n.width / 2.0) * scale < width)
        .collect();
    let (top, end) = seen.iter().fold((f64::INFINITY, 0.0_f64), |(top, end), n| {
        (top.min(n.y), end.max(n.y + n.height))
    });
    let axis = places(chart).get("").map_or(0.0, |p| p.2);
    let middle = HEAD + high / 2.0;
    let spare = high - (end - top) * scale;
    let mut y = if spare >= 0.0 {
        HEAD + spare / 2.0 - top * scale
    } else {
        (middle - axis * scale).clamp(HEAD + high - end * scale, HEAD - top * scale)
    };
    // Nobody looks out from under the names of the generations.
    let half_hidden = seen.iter().filter_map(|n| {
        let (top, end) = (n.y * scale + y, (n.y + n.height) * scale + y);
        (top < HEAD - 4.0 && end > HIDDEN).then_some(end - HIDDEN)
    });
    y -= half_hidden.filter(|by| *by < CARD).fold(0.0, f64::max);
    View { x, y, scale }
}

/// How far from the left edge of the frame the open panel begins.
fn free_width(width: f64) -> f64 {
    let panel = document().query_selector(".panel").ok().flatten();
    // Where it is going to be, however it slides in.
    panel
        .and_then(|el| el.dyn_into::<HtmlElement>().ok())
        .map_or(width, |el| f64::from(el.offset_left()))
}

#[component]
fn Drawing() -> impl IntoView {
    let state = expect_context::<State>();
    let canvas = Canvas::new((0.25, 2.5));
    let Canvas { frame, view, .. } = canvas;
    let placed = RwSignal::new(false);

    // The view nobody has moved yet.
    let opened = StoredValue::new(None::<View>);
    let reset = move || {
        state.chart.with_untracked(|c| {
            if let Some(chart) = c {
                let first = start(chart, canvas.size());
                opened.set_value(Some(first));
                view.set(first);
            }
        });
    };
    Effect::new(move |_| {
        if frame.get().is_some() && !placed.get_untracked() {
            reset();
            placed.set(true);
        }
    });
    // Who was unfolded last. The chart grows around them, or around the centre when data arrives.
    let held = StoredValue::new(None::<Id>);
    Effect::new(move |before: Option<(Places, Detail)>| {
        let (now, gaps) = state.chart.with(|c| {
            let chart = c.as_ref();
            (
                chart.map(places).unwrap_or_default(),
                chart.is_some_and(|c| !c.gaps.is_empty()),
            )
        });
        let detail = Detail {
            gaps,
            years: state.years.get(),
        };
        let Some((before, had)) = before else {
            return (now, detail);
        };
        let centre = |p: &Places| p.get("").map(|p| p.0);
        // Places for missing parents and longer dates push everybody apart, so the opening view is found anew.
        let grown = detail != had && opened.get_value() == Some(view.get_untracked());
        if centre(&before) == centre(&now) && !grown {
            let hold = |key: &String| Some((before.get(key)?, now.get(key)?));
            let held = held.get_value();
            let key = before
                .iter()
                .find(|(_, p)| Some(p.0) == held)
                .map(|(key, _)| key.clone());
            let kept = key.as_ref().and_then(hold).or_else(|| hold(&String::new()));
            if let Some(((_, old_x, old_y), (_, x, y))) = kept {
                view.update(|v| {
                    v.x -= (x - old_x) * v.scale;
                    v.y -= (y - old_y) * v.scale;
                });
            }
        } else {
            reset();
        }
        (now, detail)
    });
    let toggle = move |id: Id| {
        // A row is held by the card it is listed under.
        held.set_value(state.chart.with_untracked(|c| {
            let cards = &c.as_ref()?.cards;
            let card = cards.iter().find(|c| c.id == id);
            let around = || cards.iter().find(|c| c.rows.iter().any(|r| r.id == id));
            card.or_else(around).map(|c| c.id)
        }));
        state.unfolded.update(|unfolded| {
            if !unfolded.remove(&id) {
                unfolded.insert(id);
            }
        });
        // Rows move when others are inserted, and the keyboard goes with the person.
        request_animation_frame(move || {
            let button = document().query_selector(&format!("[data-fold='{id}']"));
            if let Some(button) = button
                .ok()
                .flatten()
                .and_then(|b| b.dyn_into::<HtmlElement>().ok())
            {
                let _ = button.focus();
            }
        });
    };

    let selected = Memo::new(move |_| match state.route.get() {
        Route::Panel(id) => Some(id),
        _ => None,
    });
    // Bring the selected person out from under the panel.
    Effect::new(move |_| {
        let Some(id) = selected.get() else { return };
        let Some((x, y, wide)) = state.chart.with_untracked(|c| c.as_ref()?.find(id)) else {
            return;
        };
        request_animation_frame(move || {
            let (width, height) = canvas.size();
            if width < PHONE {
                return;
            }
            view.update(|v| {
                let (left, right) = (x * v.scale + v.x, (x + wide) * v.scale + v.x);
                let free = free_width(width) - 32.0;
                if right > free {
                    v.x -= right - free;
                }
                if left.min(left - (right - free).max(0.0)) < 32.0 {
                    v.x = 32.0 - x * v.scale;
                }
                let half = CARD / 2.0 * v.scale;
                let y = y * v.scale + v.y;
                if y - half < HEAD || y + half > height - FOOT {
                    v.y += f64::midpoint(HEAD, height - FOOT) - y;
                }
            });
        });
    });

    let tip = RwSignal::new(None::<Tip>);
    let on_over = move |e: PointerEvent| {
        let target = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        let why = target
            .and_then(|t| t.closest("[data-why]").ok().flatten())
            .and_then(|t| Why::read(&t.get_attribute("data-why")?));
        let (x, y) = canvas.inside(e.client_x(), e.client_y());
        tip.set(why.map(|why| Tip { why, x, y }));
    };
    let far = Memo::new(move |_| view.with(|v| v.scale < FAR));
    let gaps = Memo::new(move |_| {
        state
            .chart
            .with(|c| c.as_ref().is_some_and(|c| !c.gaps.is_empty()))
    });
    let on_key = move |e: KeyboardEvent| {
        match e.key().as_str() {
            "0" | "Home" => reset(),
            key if canvas.on_key(key) => {}
            _ => return,
        }
        e.prevent_default();
    };
    // A click on empty paper closes the panel; the end of a drag does nothing.
    let on_click = move |e: ev::MouseEvent| {
        if canvas.was_dragged(&e) {
            e.prevent_default();
            return;
        }
        let target = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok());
        let inside = |what: &str| target.as_ref()?.closest(what).ok().flatten();
        if let Some(button) = inside("[data-fold]") {
            let id = button.get_attribute("data-fold");
            if let Some(id) = id.and_then(|id| id.parse().ok()) {
                toggle(id);
            }
        } else if let Some(button) = inside("[data-add]") {
            let child = button
                .get_attribute("data-add")
                .and_then(|id| id.parse().ok());
            let father = button.get_attribute("data-role").as_deref() == Some("father");
            let role = if father { Role::Father } else { Role::Mother };
            if let Some(child) = child {
                state.open_form(child, What::Relative(role));
            }
        } else if inside("a").is_none() && selected.get_untracked().is_some() {
            state.close_panel();
        }
    };

    view! {
        <div
            class="chart"
            node_ref=frame
            tabindex="0"
            role="group"
            aria-label=word::tree_label()
            on:pointerdown=move |e| canvas.on_down(&e)
            on:pointermove=move |e| canvas.on_move(&e)
            on:pointerover=on_over
            on:pointerleave=move |_| tip.set(None)
            on:pointerup=move |e| canvas.on_up(&e)
            on:pointercancel=move |e| canvas.on_up(&e)
            on:wheel=move |e| canvas.on_wheel(&e)
            on:keydown=on_key
            on:click=on_click
            on:dragstart=|e| e.prevent_default()
        >
            <div
                class="sheet"
                class:far=far
                style=move || view.get().transform()
            >
                {move || state.chart.with(|c| c.as_ref().map(|c| sheet(c, selected)))}
            </div>
            <Upstream canvas />
            <div class="generations" aria-hidden="true">
                {move || state.chart.with(|c| c.as_ref().map(|c| generations(c, view)))}
            </div>
            {move || tip.get().map(explain)}
        </div>
        <div class="bar">
        <div class="tools">
            <button title=word::zoom_in() aria-label=word::zoom_in() on:click=move |_| canvas.zoom(1.25)>
                <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 4v12M4 10h12" /></svg>
            </button>
            <button title=word::zoom_out() aria-label=word::zoom_out() on:click=move |_| canvas.zoom(0.8)>
                <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4 10h12" /></svg>
            </button>
            <button title=word::reset() aria-label=word::reset() on:click=move |_| reset()>
                <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M3 10h5c4 0 3-5 9-5M8 10c4 0 3 5 9 5" /><circle class="dot" cx="4" cy="10" r="2" /></svg>
            </button>
            <button
                hidden=move || !state.editing.get()
                title=word::show_gaps()
                aria-label=word::show_gaps()
                aria-pressed=move || gaps.get().to_string()
                on:click=move |_| state.gaps.set(Some(!gaps.get_untracked()))
            >
                <svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="8" cy="6.5" r="3" /><path d="M2.5 16.5c.5-3.5 2.6-5 5.5-5s5 1.5 5.5 5M15 4.5v6M12 7.5h6" /></svg>
            </button>
            <button
                title=word::exact_dates()
                aria-label=word::exact_dates()
                aria-pressed=move || (!state.years.get()).to_string()
                on:click=move |_| state.years.update(|years| *years = !*years)
            >
                <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M3.5 5.5h13v11h-13zM3.5 9h13M7 3.5v3M13 3.5v3" /></svg>
            </button>
            <a href=Page::Poster.href() title=word::poster() aria-label=word::poster()>{icon(Icon::Poster)}</a>
        </div>
            {move || elsewhere(state)}
            <AtWork pages=true />
        </div>
    }
}

/// Whose ancestors these are and the way back, when it is not the person the research starts from.
fn elsewhere(state: State) -> Option<impl IntoView> {
    let centre = state.chart.with(|c| c.as_ref().map(|c| c.centre))?;
    let (name, root) = state.with(|p| {
        let name = |id| crate::model::person_name(p, id);
        Some((
            name(centre),
            p.root.filter(|root| *root != centre).map(name),
        ))
    })?;
    root.map(|root| {
        view! {
            <p class="elsewhere">
                {text::centred_on(&name)}
                " "
                <a href=Page::Tree(None).href()>{text::back_to(&root)}</a>
            </p>
        }
    })
}

/// Nearer generations are drawn with a slightly broader pen.
const fn pen(generation: usize) -> f64 {
    match generation {
        0 => 8.0,
        1 => 7.0,
        2 => 6.0,
        3 => 5.0,
        4 => 4.0,
        _ => 3.0,
    }
}

/// A line that leaves one generation level and arrives level at the next.
fn curve((x1, y1): (f64, f64), (x2, y2): (f64, f64)) -> String {
    let middle = f64::midpoint(x1, x2);
    // A hair of overlap, so that no seam shows where it meets the lines through people.
    let (start, end) = (x1 - 0.6, x2 + 0.6);
    format!(
        "M{start:.1} {y1:.1}H{x1:.1}C{middle:.1} {y1:.1} {middle:.1} {y2:.1} {x2:.1} {y2:.1}H{end:.1}"
    )
}

/// What a dashed line or a dashed ring stands for. Travels through the page as an attribute.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Why {
    Link(Certainty),
    Card(Doubt),
}

impl Why {
    const ALL: [Self; 5] = [
        Self::Link(Certainty::Probable),
        Self::Link(Certainty::Possible),
        Self::Link(Certainty::Refuted),
        Self::Card(Doubt::Line),
        Self::Card(Doubt::Birth),
    ];

    /// Nothing, if a link is certain.
    fn link(certainty: Certainty) -> Option<Self> {
        (certainty != Certainty::Certain).then_some(Self::Link(certainty))
    }

    const fn name(self) -> &'static str {
        match self {
            Self::Link(certainty) => certainty.as_str(),
            Self::Card(Doubt::Line) => "line",
            Self::Card(Doubt::Birth) => "birth",
        }
    }

    fn read(name: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|why| why.name() == name)
    }
}

/// What the pointer is on, and where it came upon it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Tip {
    why: Why,
    x: f64,
    y: f64,
}

fn explain(tip: Tip) -> impl IntoView {
    let (what, help) = match tip.why {
        Why::Link(c) => (text::uncertain_link(c), text::certainty_help(c)),
        Why::Card(Doubt::Line) => (word::doubt_line().to_owned(), word::doubt_line_help()),
        Why::Card(Doubt::Birth) => (word::doubt_birth().to_owned(), word::doubt_birth_help()),
    };
    // Below the pointer where there is no room above it.
    let class = if tip.y < 110.0 { "tip below" } else { "tip" };
    view! {
        <p class=class style=format!("left:{:.0}px;top:{:.0}px", tip.x, tip.y)>
            <b>{what}</b>
            {help}
        </p>
    }
}

/// The line through a person: their face sits on its beginning, the name above it and the years below.
pub fn stem(node: &Node, card: &Card, proven: bool) -> impl IntoView + use<> {
    view! {
        <path
            class=class(card.line.class(), &[("doubtful", !proven)])
            stroke-width=pen(node.generation)
            d=format!("M{:.1} {:.1}h{:.1}", node.x, node.axis, node.width)
        />
    }
}

pub fn connector(link: &Link, branch: Branch) -> impl IntoView + use<> {
    let d = curve(link.from, link.to);
    let why = Why::link(branch.certainty);
    let look = [("doubtful", !branch.proven), ("dashed", why.is_some())];
    view! {
        <path
            class=class(branch.line.class(), &look)
            stroke-width=pen(link.parent.len())
            d=d.clone()
        />
        // Wider than the line, so that the pointer finds it.
        {why.map(|why| view! { <path class="hit" data-why=why.name() d=d /> })}
    }
}

/// Unfolds relatives. The click is handled by the chart, which knows a click from the end of a drag.
fn fold_button(id: Id, name: &str, fold: Fold) -> Option<impl IntoView + use<>> {
    (fold.inside > 0).then(|| {
        let label = text::unfold(fold.open, fold.inside, name);
        view! {
            <button class="fold" data-fold=id.to_string() aria-expanded=fold.open.to_string() aria-label=label.clone() title=label>
                {if fold.open { "−".to_owned() } else { format!("+{}", fold.inside) }}
            </button>
        }
    })
}

pub fn person(node: &Node, card: &Card, selected: Memo<Option<Id>>) -> impl IntoView + use<> {
    let id = card.id;
    let state = expect_context::<State>();
    let title = [card.name.as_str(), card.lifespan.as_str()].join("\n");
    let line = card.line;
    view! {
        <div
            class=move || {
                let arrived = state.arrived.with_untracked(|a| a.contains(&id));
                let concerned = state.concerned.with(|c| c.contains(&id));
                class("card", &[(line.class(), true), ("arrived", arrived), ("concerned", concerned)])
            }
            style=format!("left:{:.1}px;top:{:.1}px;width:{:.1}px", node.x, node.y, node.width)
        >
            {(!card.rows.is_empty()).then(|| view! {
                <div class="tray" style=format!("height:{:.1}px", node.height - CARD - 4.0)></div>
            })}
            <a href=href(id) aria-current=move || (selected.get() == Some(id)).then_some("true")>
                <span class="ring" class:dashed=card.doubt.is_some() data-why=card.doubt.map(|d| Why::Card(d).name())>
                    <Face person=id line />
                </span>
                <span class="words" title=title.trim_end().to_owned()>
                    <span class="name">{card.name.clone()}</span>
                    <span class="dates">{card.dates.clone()}</span>
                </span>
            </a>
            {fold_button(id, &card.name, card.fold)}
        </div>
        {(0..card.rows.len()).map(|n| row(node, card, n, selected)).collect_view()}
    }
}

/// A relative on the tray. An arm leads to the one they are listed under, unless that is the card itself.
fn row(node: &Node, card: &Card, n: usize, selected: Memo<Option<Id>>) -> impl IntoView + use<> {
    let row: &Row = &card.rows[n];
    let id = row.id;
    let line = row.line;
    let state = expect_context::<State>();
    let left = row_left(row.depth);
    let arm = row
        .parent
        .map(|parent| row_top(n) - row_top(parent) - ROW / 2.0);
    let why = Why::link(row.certainty);
    let below = [row.relation.as_str(), row.dates.as_str()];
    let below = below.into_iter().filter(|s| !s.is_empty());
    view! {
        <div
            class=move || {
                let arrived = state.arrived.with_untracked(|a| a.contains(&id));
                let concerned = state.concerned.with(|c| c.contains(&id));
                class("row", &[(line.class(), true), ("arrived", arrived), ("concerned", concerned)])
            }
            style=format!(
                "left:{:.1}px;top:{:.1}px;width:{:.1}px;height:{ROW}px",
                node.x + left,
                node.y + row_top(n),
                node.width - left - 8.0
            )
        >
            {arm.map(|arm| view! { <i class="arm" style=format!("height:{arm:.1}px")></i> })}
            <a href=href(id) aria-current=move || (selected.get() == Some(id)).then_some("true")>
                <span class="ring" class:dashed=why.is_some() data-why=why.map(Why::name)>
                    <Face person=id line side=64 />
                </span>
                <span class="words">
                    <span class="name" title=row.name.clone()>{row.name.clone()}</span>
                    <span class="dates">{below.collect::<Vec<_>>().join(", ")}</span>
                </span>
            </a>
            {fold_button(id, &row.name, row.fold)}
        </div>
    }
}

fn sheet(chart: &Chart, selected: Memo<Option<Id>>) -> impl IntoView + use<> {
    let layout = &chart.layout;
    // Both parents leave a card along the same line: the straight one to the father lies on top.
    let mut links: Vec<_> = layout.links.iter().zip(&chart.links).collect();
    links.sort_by_key(|(link, _)| link.parent.ends_with('f'));
    let proven = |key: &str| {
        let mut links = layout.links.iter().zip(&chart.links);
        links
            .find(|(link, _)| link.parent == key)
            .is_none_or(|(_, branch)| branch.proven)
    };
    let mut people: Vec<_> = layout.nodes.iter().zip(&chart.cards).collect();
    // Nearest first, so the keyboard walks from the centre into the past.
    people.sort_by(|(a, _), (b, _)| a.generation.cmp(&b.generation).then(a.y.total_cmp(&b.y)));
    view! {
        <svg class="lines" width=layout.width height=layout.height aria-hidden="true">
            {chart.gaps.iter().map(|gap| view! {
                <path class=format!("missing-link {}", gap.line.class()) d=curve(gap.from, gap.to) />
            }).collect_view()}
            {links.into_iter().map(|(l, b)| connector(l, *b)).collect_view()}
            {people.iter().map(|(n, c)| stem(n, c, proven(&n.key))).collect_view()}
        </svg>
        {people.into_iter().map(|(n, c)| person(n, c, selected)).collect_view()}
        {chart.gaps.iter().map(missing).collect_view()}
    }
}

/// Where a parent is missing: a button that adds them.
fn missing(gap: &Gap) -> impl IntoView + use<> {
    let state = expect_context::<State>();
    let Gap { child, role, .. } = *gap;
    let name = state.with_untracked(|p| crate::model::person_name(p, child));
    view! {
        <button
            class=format!("gap {}", gap.line.class())
            style=format!("left:{:.1}px;top:{:.1}px;height:{GAP}px", gap.to.0, gap.to.1 - GAP / 2.0)
            aria-label=text::add_relative(role, &name)
            data-add=child.to_string()
            data-role=if role == Role::Father { "father" } else { "mother" }
        >
            <span class="place"><svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 4v12M4 10h12" /></svg></span>
            {text::add_role(role)}
        </button>
    }
}

/// Headings that stay at the top edge while the chart moves.
fn generations(chart: &Chart, view: RwSignal<View>) -> impl IntoView + use<> {
    chart
        .layout
        .columns
        .iter()
        .enumerate()
        .skip(1)
        .map(|(n, (x, width))| {
            let (x, width) = (*x, *width);
            let place = move || {
                let v = view.get();
                format!(
                    "transform: translateX({:.1}px); max-width: {:.0}px",
                    x * v.scale + v.x,
                    width.mul_add(v.scale, 40.0 * v.scale)
                )
            };
            view! { <span style=place>{text::generation(n)}</span> }
        })
        .collect_view()
}
