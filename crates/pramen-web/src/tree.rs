//! The tree: names written along lines of ink, which can be dragged, zoomed and unfolded.

use std::collections::BTreeMap;

use leptos::{ev, html, prelude::*};
use pramen_core::{Id, model::Certainty};
use wasm_bindgen::JsCast;
use web_sys::{HtmlElement, KeyboardEvent, PointerEvent, WheelEvent};

use crate::{
    app::State,
    chart::{Branch, Card, Chart, Fold, Gap, Line, ROW, Row, row_left, row_top},
    edit::Role,
    editor::What,
    layout::{Link, Node},
    model::Relative,
    presence::AtWork,
    record::PersonLink,
    route::{Page, Route, href},
    text,
    welcome::{FirstQuestion, Welcome},
};

/// Where the chart lies in the window: `screen = chart * scale + offset`.
#[derive(Debug, Clone, Copy, PartialEq)]
struct View {
    x: f64,
    y: f64,
    scale: f64,
}

impl View {
    fn zoom(&mut self, factor: f64, (x, y): (f64, f64)) {
        let scale = (self.scale * factor).clamp(0.25, 2.5);
        let ratio = scale / self.scale;
        self.x = x - (x - self.x) * ratio;
        self.y = y - (y - self.y) * ratio;
        self.scale = scale;
    }
}

/// Moving the pointer less than this is a click.
const CLICK_SLACK: f64 = 5.0;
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
            <div class="page empty"><h1>{text::NO_ROOT}</h1><p>{text::NO_ROOT_HELP}</p></div>
        }
        .into_any(),
    }
}

fn frame_size(frame: NodeRef<html::Div>) -> (f64, f64) {
    frame.get_untracked().map_or((1200.0, 800.0), |el| {
        (f64::from(el.client_width()), f64::from(el.client_height()))
    })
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
    let frame = NodeRef::<html::Div>::new();
    let view = RwSignal::new(View {
        x: 0.0,
        y: 0.0,
        scale: 1.0,
    });
    let placed = RwSignal::new(false);
    // Fingers or the mouse button that are down, with their last position.
    let pointers = StoredValue::new(Vec::<(i32, f64, f64)>::new());
    let travelled = StoredValue::new(0.0_f64);

    let reset = move || {
        state.chart.with_untracked(|c| {
            if let Some(chart) = c {
                view.set(start(chart, frame_size(frame)));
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
            let (width, height) = frame_size(frame);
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

    let inside = move |x: i32, y: i32| {
        frame.get_untracked().map_or((0.0, 0.0), |el| {
            let rect = el.get_bounding_client_rect();
            (f64::from(x) - rect.left(), f64::from(y) - rect.top())
        })
    };
    let on_down = move |e: PointerEvent| {
        if e.button() != 0 {
            return;
        }
        let (x, y) = inside(e.client_x(), e.client_y());
        pointers.update_value(|p| p.push((e.pointer_id(), x, y)));
        if pointers.with_value(Vec::len) == 1 {
            travelled.set_value(0.0);
        }
    };
    let on_move = move |e: PointerEvent| {
        let (x, y) = inside(e.client_x(), e.client_y());
        let before = pointers.get_value();
        let Some(index) = before.iter().position(|p| p.0 == e.pointer_id()) else {
            return;
        };
        let (_, old_x, old_y) = before[index];
        pointers.update_value(|p| p[index] = (e.pointer_id(), x, y));
        travelled.update_value(|t| *t += (x - old_x).hypot(y - old_y));
        if travelled.get_value() > CLICK_SLACK
            && let Some(el) = frame.get_untracked()
        {
            // Only fails if the pointer is already gone.
            let _ = el.set_pointer_capture(e.pointer_id());
        }
        match before[..] {
            [_] => view.update(|v| {
                v.x += x - old_x;
                v.y += y - old_y;
            }),
            [a, b] => {
                let (_, fx, fy) = if index == 0 { b } else { a };
                let (was, is) = ((old_x - fx).hypot(old_y - fy), (x - fx).hypot(y - fy));
                if was > 0.0 {
                    view.update(|v| {
                        v.zoom(
                            is / was,
                            (f64::midpoint(old_x, fx), f64::midpoint(old_y, fy)),
                        );
                        v.x += (x - old_x) / 2.0;
                        v.y += (y - old_y) / 2.0;
                    });
                }
            }
            _ => {}
        }
    };
    let on_up = move |e: PointerEvent| {
        pointers.update_value(|p| p.retain(|p| p.0 != e.pointer_id()));
    };
    let on_wheel = move |e: WheelEvent| {
        e.prevent_default();
        let at = inside(e.client_x(), e.client_y());
        // Lines instead of pixels in some browsers.
        let step = if e.delta_mode() == 0 {
            e.delta_y()
        } else {
            e.delta_y() * 30.0
        };
        view.update(|v| v.zoom((-step / 500.0).clamp(-0.4, 0.4).exp(), at));
    };
    let gaps = Memo::new(move |_| {
        state
            .chart
            .with(|c| c.as_ref().is_some_and(|c| !c.gaps.is_empty()))
    });
    let zoom = move |factor: f64| {
        let (width, height) = frame_size(frame);
        view.update(|v| v.zoom(factor, (width / 2.0, height / 2.0)));
    };
    let on_key = move |e: KeyboardEvent| {
        const STEP: f64 = 80.0;
        match e.key().as_str() {
            "ArrowLeft" => view.update(|v| v.x += STEP),
            "ArrowRight" => view.update(|v| v.x -= STEP),
            "ArrowUp" => view.update(|v| v.y += STEP),
            "ArrowDown" => view.update(|v| v.y -= STEP),
            "+" | "=" => zoom(1.25),
            "-" => zoom(0.8),
            "0" | "Home" => reset(),
            _ => return,
        }
        e.prevent_default();
    };
    // A click on empty paper closes the panel; the end of a drag does nothing.
    let on_click = move |e: ev::MouseEvent| {
        // The keyboard clicks too, without having moved anything.
        let dragged = e.detail() > 0 && travelled.get_value() > CLICK_SLACK;
        if dragged {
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
            aria-label=text::TREE_LABEL
            on:pointerdown=on_down
            on:pointermove=on_move
            on:pointerup=on_up
            on:pointercancel=on_up
            on:wheel=on_wheel
            on:keydown=on_key
            on:click=on_click
            on:dragstart=|e| e.prevent_default()
        >
            <div
                class="sheet"
                style=move || {
                    let View { x, y, scale } = view.get();
                    format!("transform: translate({x:.2}px, {y:.2}px) scale({scale:.4})")
                }
            >
                {move || state.chart.with(|c| c.as_ref().map(|c| sheet(c, selected)))}
            </div>
            <div class="generations" aria-hidden="true">
                {move || state.chart.with(|c| c.as_ref().map(|c| generations(c, view)))}
            </div>
        </div>
        <div class="bar">
        <AtWork />
        <div class="tools">
            <button title=text::ZOOM_IN aria-label=text::ZOOM_IN on:click=move |_| zoom(1.25)>
                <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M10 4v12M4 10h12" /></svg>
            </button>
            <button title=text::ZOOM_OUT aria-label=text::ZOOM_OUT on:click=move |_| zoom(0.8)>
                <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M4 10h12" /></svg>
            </button>
            <button title=text::RESET aria-label=text::RESET on:click=move |_| reset()>
                <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M3 10h5c4 0 3-5 9-5M8 10c4 0 3 5 9 5" /><circle class="dot" cx="4" cy="10" r="2" /></svg>
            </button>
            <button
                title=text::SHOW_GAPS
                aria-label=text::SHOW_GAPS
                aria-pressed=move || gaps.get().to_string()
                on:click=move |_| state.gaps.set(Some(!gaps.get_untracked()))
            >
                <svg viewBox="0 0 20 20" aria-hidden="true"><circle cx="8" cy="6.5" r="3" /><path d="M2.5 16.5c.5-3.5 2.6-5 5.5-5s5 1.5 5.5 5M15 4.5v6M12 7.5h6" /></svg>
            </button>
        </div>
            {move || elsewhere(state)}
            {move || state.chart.with(|c| c.as_ref().map(legend))}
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

fn connector(link: &Link, branch: Branch) -> impl IntoView + use<> {
    let sure = branch.certainty == Certainty::Certain;
    view! {
        <path
            class=format!("{}{}", ink(branch.line, branch.proven), if sure { "" } else { " dashed" })
            stroke-width=pen(link.parent.len())
            d=curve(link.from, link.to)
        />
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
    view! {
        <path
            class=format!("twig {}{}", line.class(), if row.certain { "" } else { " dashed" })
            d=format!("M{x:.1} {:.1}V{y:.1}h10", node.y + from)
        />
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
            {text::role(role)}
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

fn legend(chart: &Chart) -> impl IntoView + use<> {
    let lines = chart
        .legend
        .iter()
        .map(|(line, id, name)| {
            let person = Relative {
                id: *id,
                name: name.clone(),
                dates: String::new(),
                line: *line,
            };
            view! { <li><PersonLink person /></li> }
        })
        .collect_view();
    view! {
        <ul class="legend">
            {lines}
            {chart.any_uncertain.then(|| view! {
                <li class="uncertain">
                    <svg viewBox="0 0 34 6" aria-hidden="true"><path d="M2 3h30" /></svg>
                    {text::LEGEND_UNCERTAIN}
                </li>
            })}
        </ul>
    }
}
