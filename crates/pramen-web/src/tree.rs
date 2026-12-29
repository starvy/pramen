//! The tree: names written along lines of ink, which can be dragged, zoomed and unfolded.

use std::collections::BTreeMap;

use leptos::{ev, prelude::*};
use pramen_core::{Id, model::Certainty};
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, KeyboardEvent, PointerEvent};

use crate::{
    app::State,
    canvas::{Canvas, View},
    chart::{Branch, Card, Chart, Fold, Gap, Line, ROW, Row, row_left, row_top},
    edit::Role,
    editor::What,
    layout::{Link, Node},
    presence::AtWork,
    route::{Page, Route, href},
    text,
    welcome::{FirstQuestion, Welcome},
    word,
};

const PHONE: f64 = 720.0;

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

/// The centre in the middle of the height; in the middle of the width too if the whole chart fits.
fn start(chart: &Chart, (width, height): (f64, f64)) -> View {
    let axis = places(chart).get("").map_or(0.0, |p| p.2);
    let phone = width < PHONE;
    let scale = if phone { 0.9 } else { 1.0 };
    let margin = if phone { 20.0 } else { 64.0 };
    let spare = (width - chart.layout.width * scale) / 2.0;
    View {
        x: spare.max(margin),
        y: height / 2.0 - axis * scale,
        scale,
    }
}

#[component]
fn Drawing() -> impl IntoView {
    let state = expect_context::<State>();
    let canvas = Canvas::new((0.25, 2.5));
    let Canvas { frame, view, .. } = canvas;
    let placed = RwSignal::new(false);

    let reset = move || {
        state.chart.with_untracked(|c| {
            if let Some(chart) = c {
                view.set(start(chart, canvas.size()));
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
    Effect::new(move |before: Option<Places>| {
        let now = state
            .chart
            .with(|c| c.as_ref().map(places).unwrap_or_default());
        let Some(before) = before else { return now };
        let centre = |p: &Places| p.get("").map(|p| p.0);
        if centre(&before) == centre(&now) {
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
        now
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
            let covered = document()
                .query_selector(".panel")
                .ok()
                .flatten()
                .map_or(0.0, |el| el.get_bounding_client_rect().width());
            if width < PHONE {
                return;
            }
            view.update(|v| {
                let (left, right) = (x * v.scale + v.x, (x + wide) * v.scale + v.x);
                let free = width - covered - 40.0;
                if right > free {
                    v.x -= right - free;
                } else if left < 40.0 {
                    v.x += 40.0 - left;
                }
                let y = y * v.scale + v.y;
                if y < 80.0 || y > height - 60.0 {
                    v.y += height / 2.0 - y;
                }
            });
        });
    });

    let tip = RwSignal::new(None::<Tip>);
    let on_over = move |e: PointerEvent| {
        let line = e
            .target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .and_then(|line| line.get_attribute("data-certainty"));
        let doubtful = [Certainty::Probable, Certainty::Possible, Certainty::Refuted];
        let certainty = line.and_then(|c| doubtful.into_iter().find(|d| d.as_str() == c));
        let (x, y) = canvas.inside(e.client_x(), e.client_y());
        tip.set(certainty.map(|certainty| Tip { certainty, x, y }));
    };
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
                style=move || view.get().transform()
            >
                {move || state.chart.with(|c| c.as_ref().map(|c| sheet(c, selected)))}
            </div>
            <div class="generations" aria-hidden="true">
                {move || state.chart.with(|c| c.as_ref().map(|c| generations(c, view)))}
            </div>
            {move || tip.get().map(explain)}
        </div>
        <div class="bar">
        <AtWork />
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
        </div>
            {move || elsewhere(state)}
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

/// Older generations are drawn with a finer pen.
fn pen(generation: usize) -> f64 {
    match generation {
        0 => 7.0,
        1 => 6.0,
        2 => 5.0,
        3 => 4.0,
        4 => 3.0,
        _ => 2.25,
    }
}

fn ink(line: Line, proven: bool) -> String {
    format!("{}{}", line.class(), if proven { "" } else { " doubtful" })
}

fn stem(node: &Node, card: &Card) -> impl IntoView + use<> {
    view! {
        <path
            class=ink(card.line, card.proven)
            stroke-width=pen(node.generation)
            d=format!("M{:.1} {:.1}H{:.1}", node.x, node.axis, node.stem_end)
        />
    }
}

fn curve((x1, y1): (f64, f64), (x2, y2): (f64, f64)) -> String {
    let middle = f64::midpoint(x1, x2);
    // A hair of overlap, so that no seam shows between connector and stems.
    let (start, end) = (x1 - 0.6, x2 + 0.6);
    format!(
        "M{start:.1} {y1:.1}H{x1:.1}C{middle:.1} {y1:.1} {middle:.1} {y2:.1} {x2:.1} {y2:.1}H{end:.1}"
    )
}

const fn dashed(certainty: Certainty) -> &'static str {
    match certainty {
        Certainty::Certain => "",
        _ => " dashed",
    }
}

/// Wider than a line that is not certain, so that the pointer finds it and [`Tip`] explains it.
fn tip(certainty: Certainty, d: String) -> Option<impl IntoView> {
    (certainty != Certainty::Certain)
        .then(|| view! { <path class="hit" data-certainty=certainty.as_str() d=d /> })
}

/// What the pointer is on, and where it came upon it.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Tip {
    certainty: Certainty,
    x: f64,
    y: f64,
}

fn explain(tip: Tip) -> impl IntoView {
    view! {
        <p class="tip" style=format!("left:{:.0}px;top:{:.0}px", tip.x, tip.y)>
            <b>{text::uncertain_link(tip.certainty)}</b>
            {text::certainty_help(tip.certainty)}
        </p>
    }
}

fn connector(link: &Link, branch: Branch) -> impl IntoView + use<> {
    let class = ink(branch.line, branch.proven);
    let d = curve(link.from, link.to);
    view! {
        <path class=format!("{class}{}", dashed(branch.certainty)) stroke-width=pen(link.parent.len()) d=d.clone() />
        {tip(branch.certainty, d)}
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

fn person(node: &Node, card: &Card, selected: Memo<Option<Id>>) -> impl IntoView + use<> {
    let id = card.id;
    let state = expect_context::<State>();
    view! {
        <div
            class=format!("card {}", card.line.class())
            class:arrived=state.arrived.with_untracked(|a| a.contains(&id))
            class:concerned=move || state.concerned.with(|c| c.contains(&id))
            class:root=node.key.is_empty()
            style=format!("left:{:.1}px;top:{:.1}px;width:{:.1}px", node.x, node.y, node.width)
        >
            <a href=href(id) aria-current=move || (selected.get() == Some(id)).then_some("true")>
                <span class="name">{card.name.clone()}</span>
                <span class="dates">{card.dates.clone()}</span>
            </a>
            {fold_button(id, &card.name, card.fold)}
        </div>
        {card.rows.iter().enumerate().map(|(n, r)| row(node, n, r, selected)).collect_view()}
    }
}

fn row(node: &Node, n: usize, row: &Row, selected: Memo<Option<Id>>) -> impl IntoView + use<> {
    let id = row.id;
    let state = expect_context::<State>();
    view! {
        <div
            class=format!("row {}", row.line.class())
            class:arrived=state.arrived.with_untracked(|a| a.contains(&id))
            class:concerned=move || state.concerned.with(|c| c.contains(&id))
            style=format!("left:{:.1}px;top:{:.1}px;height:{ROW}px", node.x + row_left(row.depth), node.y + row_top(n))
        >
            <span class="relation">{row.relation.clone()}</span>
            <a href=href(id) aria-current=move || (selected.get() == Some(id)).then_some("true")>
                <span class="name">{row.name.clone()}</span>
                <span class="dates">{row.dates.clone()}</span>
            </a>
            {fold_button(id, &row.name, row.fold)}
        </div>
    }
}

/// From somebody down to a relative listed under them.
fn twig(node: &Node, card: &Card, n: usize) -> impl IntoView + use<> {
    let row = &card.rows[n];
    let x = node.x + row_left(row.depth) - 14.0;
    let y = node.y + row_top(n) + ROW / 2.0;
    let from = row
        .parent
        .map_or(row_top(0) - 6.0, |parent| row_top(parent) + ROW - 5.0);
    let line = if row.line == Line::Outside {
        Line::Outside
    } else {
        card.line
    };
    let d = format!("M{x:.1} {:.1}V{y:.1}h10", node.y + from);
    view! {
        <path class=format!("twig {}{}", line.class(), dashed(row.certainty)) d=d.clone() />
        {tip(row.certainty, d)}
    }
}

fn sheet(chart: &Chart, selected: Memo<Option<Id>>) -> impl IntoView + use<> {
    let layout = &chart.layout;
    let links = layout.links.iter().zip(&chart.links);
    let mut people: Vec<_> = layout.nodes.iter().zip(&chart.cards).collect();
    let twigs = people
        .iter()
        .flat_map(|(node, card)| (0..card.rows.len()).map(|n| twig(node, card, n)))
        .collect_view();
    let stems = people.iter().map(|(n, c)| stem(n, c)).collect_view();
    // Nearest first, so the keyboard walks from the centre into the past.
    people.sort_by(|(a, _), (b, _)| a.generation.cmp(&b.generation).then(a.y.total_cmp(&b.y)));
    view! {
        <svg class="lines" width=layout.width height=layout.height aria-hidden="true">
            {twigs}
            {links.map(|(l, b)| connector(l, *b)).collect_view()}
            {chart.gaps.iter().map(|gap| view! {
                <path class=format!("missing-link {}", gap.line.class()) d=curve(gap.from, gap.to) />
            }).collect_view()}
            {stems}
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
            style=format!("left:{:.1}px;top:{:.1}px", gap.to.0, gap.to.1)
            aria-label=text::add_relative(role, &name)
            data-add=child.to_string()
            data-role=if role == Role::Father { "father" } else { "mother" }
        >
            <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 4v12M4 10h12" /></svg>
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
                    (width + 60.0) * v.scale
                )
            };
            view! { <span style=place>{text::generation(n)}</span> }
        })
        .collect_view()
}
