//! The map in time: who lived where in a year, the ways between villages, and a view that follows them.

use std::{collections::BTreeSet, sync::Arc};

use leptos::{ev, prelude::*, task::spawn_local};
use pramen_core::{geo::Landscape, journey::Event};

use crate::{
    api,
    app::State,
    canvas::{Canvas, View},
    class::class,
    face::Face,
    icon::{Icon, icon},
    model,
    route::href,
    scene::{Names, Scene, Year, fit, names},
    text, word,
};

/// Seconds in which the whole time passes, within bearable speeds.
const RUN: f64 = 50.0;
const PHONE: f64 = 720.0;
/// The last events that are listed.
const FEED: usize = 4;
/// Height of the sheet with the years, which lies on the map, and on a phone of the one with the events.
const BELOW: f64 = 80.0;
const ABOVE: f64 = 90.0;

/// What lies under the places.
#[derive(Clone, PartialEq)]
enum Under {
    /// The server has not answered yet.
    Unknown,
    /// Nothing was downloaded.
    Paper,
    Land(Arc<Landscape>),
}

impl Under {
    fn land(&self) -> Option<&Arc<Landscape>> {
        match self {
            Self::Land(land) => Some(land),
            _ => None,
        }
    }
}

/// Time and camera.
#[derive(Clone, Copy)]
struct Player {
    canvas: Canvas,
    scene: StoredValue<Arc<Scene>>,
    now: RwSignal<f64>,
    playing: RwSignal<bool>,
    following: RwSignal<bool>,
    /// Where the camera is going.
    goal: StoredValue<Option<View>>,
    /// Time of the last picture in milliseconds, while there is one after another.
    beat: StoredValue<Option<f64>>,
    begun: StoredValue<bool>,
}

impl Player {
    fn new(canvas: Canvas, scene: Arc<Scene>) -> Self {
        Self {
            canvas,
            now: RwSignal::new(f64::from(scene.fullest)),
            scene: StoredValue::new(scene),
            playing: RwSignal::new(false),
            following: RwSignal::new(true),
            goal: StoredValue::new(None),
            beat: StoredValue::new(None),
            begun: StoredValue::new(false),
        }
    }

    fn look(self, points: &[(f64, f64)], at_once: bool) {
        let km = self.scene.with_value(|s| s.km);
        let size = self.canvas.size();
        let (left, above) = if size.0 < PHONE {
            (0.0, ABOVE)
        } else {
            ((size.0 * 0.28).min(340.0), 0.0)
        };
        let free = (size.0, size.1 - above - BELOW);
        let Some(mut view) = fit(points, 24.0 * km, free, left) else {
            return;
        };
        view.y += above;
        if at_once {
            self.canvas.view.set(view);
        } else {
            self.goal.set_value(Some(view));
            self.wake();
        }
    }

    fn follow(self, at_once: bool) {
        let year = year_of(self.now.get_untracked());
        let points = self.scene.with_value(|s| s.around(year));
        self.look(&points, at_once);
    }

    /// Somebody moves the map by hand.
    fn let_go(self) {
        self.following.set(false);
        self.goal.set_value(None);
    }

    fn wake(self) {
        if self.beat.get_value().is_none() {
            self.beat.set_value(Some(js_sys::Date::now()));
            request_animation_frame(move || self.tick());
        }
    }

    fn tick(self) {
        // The page was left.
        let Some(Some(before)) = self.beat.try_get_value() else {
            return;
        };
        let time = js_sys::Date::now();
        let passed = ((time - before) / 1000.0).clamp(0.0, 0.1);
        if self.playing.get_untracked() {
            let (first, last) = self
                .scene
                .with_value(|s| (f64::from(s.first), f64::from(s.last)));
            let speed = ((last - first) / RUN).clamp(2.0, 12.0);
            let next = (self.now.get_untracked() + passed * speed).min(last);
            self.go_to(next);
            if next >= last {
                self.playing.set(false);
            }
        }
        let mut moving = false;
        if let Some(goal) = self.goal.get_value() {
            let view = self.canvas.view.get_untracked();
            let part = 1.0 - (-passed * 2.6).exp();
            let next = View {
                x: view.x + (goal.x - view.x) * part,
                y: view.y + (goal.y - view.y) * part,
                scale: view.scale + (goal.scale - view.scale) * part,
            };
            moving = (goal.x - next.x).abs() + (goal.y - next.y).abs() > 0.5
                || (goal.scale / next.scale - 1.0).abs() > 0.001;
            self.canvas.view.set(if moving { next } else { goal });
            if !moving {
                self.goal.set_value(None);
            }
        }
        if moving || self.playing.get_untracked() {
            self.beat.set_value(Some(time));
            request_animation_frame(move || self.tick());
        } else {
            self.beat.set_value(None);
        }
    }

    fn go_to(self, now: f64) {
        let before = year_of(self.now.get_untracked());
        self.now.set(now);
        if year_of(now) != before && self.following.get_untracked() {
            self.follow(false);
        }
    }

    fn play(self) {
        let on = !self.playing.get_untracked();
        self.playing.set(on);
        if !on {
            return;
        }
        let (first, last) = self
            .scene
            .with_value(|s| (f64::from(s.first), f64::from(s.last)));
        // The first time it tells everything from the beginning.
        if !self.begun.get_value() || self.now.get_untracked() >= last {
            self.go_to(first);
        }
        self.begun.set_value(true);
        self.wake();
    }
}

#[expect(clippy::cast_possible_truncation, reason = "years are small")]
fn year_of(now: f64) -> i32 {
    now.floor() as i32
}

#[component]
pub fn Atlas() -> impl IntoView {
    let state = expect_context::<State>();
    let land = RwSignal::new(Under::Unknown);
    spawn_local(async move {
        let known = api::map().await.ok().flatten();
        let _ = land.try_set(known.map_or(Under::Paper, |land| Under::Land(Arc::new(land))));
    });
    // Drawn anew only if somebody turns out to have lived elsewhere.
    let scene = Memo::new(move |_| {
        let under = land.get();
        if under == Under::Unknown {
            return None;
        }
        let land = under.land().cloned();
        let scene = state.with(|p| {
            let lines = state.lines.get();
            Scene::new(p, &lines, land.as_deref())
        });
        Some((scene.map(Arc::new), land))
    });
    view! {
        <h1 class="hidden">{word::map()}</h1>
        {move || scene.get().map(|(scene, under)| match scene {
            Some(scene) => view! { <Drawing scene under land /> }.into_any(),
            None => view! {
                <div class="page empty"><h2>{word::no_ways()}</h2><p>{word::no_ways_help()}</p></div>
            }.into_any(),
        })}
    }
}

#[component]
fn Drawing(
    scene: Arc<Scene>,
    under: Option<Arc<Landscape>>,
    land: RwSignal<Under>,
) -> impl IntoView {
    let canvas = Canvas::new((0.0005, 14.0));
    let Canvas { frame, view, .. } = canvas;
    let player = Player::new(canvas, Arc::clone(&scene));
    let year = Memo::new(move |_| year_of(player.now.get()));
    let there = {
        let scene = Arc::clone(&scene);
        Memo::new(move |_| scene.year(year.get()))
    };
    // Names are placed anew when the scale has changed by a few percent.
    let step = Memo::new(move |_| (view.get().scale.ln() * 25.0).round());
    let named = {
        let (scene, under) = (Arc::clone(&scene), under.clone());
        Memo::new(move |_| {
            let scale = (step.get() / 25.0).exp();
            there.with(|year| names(&scene, under.as_deref(), year, scale))
        })
    };
    frame.on_load(move |_| request_animation_frame(move || player.follow(true)));
    let on_key = move |e: ev::KeyboardEvent| {
        match e.key().as_str() {
            "0" | "Home" => {
                player.following.set(true);
                player.follow(false);
            }
            " " => player.play(),
            key if canvas.on_key(key) => player.let_go(),
            _ => return,
        }
        e.prevent_default();
    };
    let on_move = move |e: web_sys::PointerEvent| {
        let before = view.get_untracked();
        canvas.on_move(&e);
        if view.get_untracked() != before {
            player.let_go();
        }
    };
    let on_click = move |e: ev::MouseEvent| {
        if canvas.was_dragged(&e) {
            e.prevent_default();
            e.stop_propagation();
        }
    };
    let sheets = under.as_deref().map(ground);
    let whole = {
        let points = scene.everywhere();
        move |_| {
            player.let_go();
            player.look(&points, false);
        }
    };
    let missing = under.is_none();
    let outside = under.as_deref().is_some_and(|land| {
        let covered =
            |s: &crate::scene::Spot| land.covers([s.x + land.origin[0], s.y + land.origin[1]]);
        !scene.places.values().all(covered)
    });
    view! {
        <div class="atlas" >
            <div
                class="plane"
                node_ref=frame
                tabindex="0"
                role="group"
                aria-label=word::map_label()
                on:pointerdown=move |e| canvas.on_down(&e)
                on:pointermove=on_move
                on:pointerup=move |e| canvas.on_up(&e)
                on:pointercancel=move |e| canvas.on_up(&e)
                on:wheel=move |e| { player.let_go(); canvas.on_wheel(&e); }
                on:click:capture=on_click
                on:dragstart=|e| e.prevent_default()
                on:keydown=on_key
                style=move || format!("--k:{:.6}", 1.0 / view.get().scale)
            >
                <div class="ground" style=move || view.get().transform()>{sheets}</div>
                <svg class="land">
                    <g style=move || view.get().transform()>
                        {under.map(|land| orientation(&land, named))}
                        {trails(&scene, player)}
                        {spots(&scene, there, named)}
                        {walkers(&scene, there)}
                    </g>
                </svg>
                <Now scene=Arc::clone(&scene) year />
                <Unplaced scene=Arc::clone(&scene) />
                {(missing || outside).then(|| view! { <Fetch land missing /> })}
                {(!missing).then(|| view! {
                    <p class="credit">
                        {word::map_credit()}
                        <a href="https://www.openstreetmap.org/copyright" target="_blank" rel="noopener noreferrer">
                            "© OpenStreetMap"
                        </a>
                    </p>
                })}
                <Scale km=scene.km view />
                <div class="dock">
                    <button
                        title=word::follow()
                        aria-label=word::follow()
                        aria-pressed=move || player.following.get().to_string()
                        on:click=move |_| {
                            player.following.set(true);
                            player.follow(false);
                        }
                    >
                        {icon(Icon::Person)}
                    </button>
                    <button title=word::whole_map() aria-label=word::whole_map() on:click=whole>{icon(Icon::Whole)}</button>
                    <button title=word::zoom_in() aria-label=word::zoom_in() on:click=move |_| { player.let_go(); canvas.zoom(1.4); }>
                        {icon(Icon::Plus)}
                    </button>
                    <button title=word::zoom_out() aria-label=word::zoom_out() on:click=move |_| { player.let_go(); canvas.zoom(0.7); }>
                        {icon(Icon::Minus)}
                    </button>
                </div>
            </div>
            <Time scene player year />
        </div>
    }
}

fn ground(land: &Landscape) -> impl IntoView + use<> {
    let sheets = land.sheets.iter().map(|sheet| {
        // Another map has other sheets under the same names, and browsers keep pictures.
        let src = format!("media/map/{}?at={}", sheet.image, land.origin[0]);
        let style = format!(
            "left:{}px;top:{}px;width:{}px;height:{}px",
            sheet.x, sheet.y, sheet.width, sheet.height
        );
        view! { <img src=src alt="" style=style /> }
    });
    sheets.collect_view()
}

fn place(x: f64, y: f64) -> String {
    format!("translate({x} {y})")
}

/// Rivers, their names and towns.
fn orientation(land: &Landscape, named: Memo<Names>) -> impl IntoView + use<> {
    let rivers = land.rivers.iter().map(|r| {
        view! { <path d=r.path.clone() stroke-width=r.width /> }
    });
    let waters = land.rivers.iter().enumerate().filter_map(|(n, river)| {
        let [x, y, angle] = river.label?;
        let shown = move || named.with(|names| names.rivers.contains(&n));
        Some(view! {
            <g class="water" transform=place(x, y) class:off=move || !shown()>
                <text class="fix" style=format!("--turn:{angle}deg") dy="-4">{river.name.clone()}</text>
            </g>
        })
    });
    let towns = land.towns.iter().enumerate().map(|(n, town)| {
        let shown = move || named.with(|names| names.towns.contains(&n));
        view! {
            <g class="town" class:city=town.rank == 0 transform=place(town.x, town.y) class:off=move || !shown()>
                <g class="fix"><circle r="2.5" /><text x="7" y="4">{town.name.clone()}</text></g>
            </g>
        }
    });
    view! {
        <g class="rivers" aria-hidden="true">{rivers.collect_view()}</g>
        <g aria-hidden="true">{waters.collect_view()}{towns.collect_view()}</g>
    }
}

/// A dashed line grows through the years in which somebody must have moved, and is solid once they are there.
fn trails(scene: &Arc<Scene>, player: Player) -> impl IntoView + use<> {
    let state = expect_context::<State>();
    let trails = scene.journey.moves.iter().map(|m| {
        let ink = m.people.first().map(|id| {
            state.with_untracked(|p| state.lines.with_untracked(|lines| lines.of(p, *id).class()))
        });
        let (scene, m) = (Arc::clone(scene), m.clone());
        let by = f64::from(m.by);
        let trail = Memo::new(move |_| scene.trail(&m, player.now.get()));
        view! {
            <path
                class=move || {
                    let open = trail.with(|t| t.as_ref().is_some_and(|(_, there)| !there));
                    class(ink.unwrap_or_default(), &[("open", open), ("old", player.now.get() > by + 25.0)])
                }
                d=move || trail.with(|t| t.as_ref().map(|(d, _)| d.clone()).unwrap_or_default())
            />
        }
    });
    view! { <g class="trails" aria-hidden="true">{trails.collect_view()}</g> }
}

fn spots(scene: &Scene, there: Memo<Year>, named: Memo<Names>) -> impl IntoView + use<> {
    let spots = scene.places.iter().map(|(id, spot)| {
        let id = *id;
        let lived_in = move || there.with(|year| year.reach.contains_key(&id));
        let past = move || there.with(|year| year.past.contains(&id));
        let label = Memo::new(move |_| named.with(|names| names.places.get(&id).copied()));
        view! {
            <g class="place" class:lived-in=lived_in class:past=past transform=place(spot.x, spot.y)>
                <g class="fix">
                    <circle class="spot" r="4.5" />
                    // As an only child it becomes a link of SVG; beside others leptos would make one of HTML.
                    <g><a href=href(id) class:off=move || label.get().is_none()>
                        <text
                            text-anchor=move || label.get().map(|l| l.anchor)
                            x=move || label.get().map(|l| l.dx)
                            y=move || label.get().map(|l| l.dy)
                        >
                            {spot.name.clone()}
                        </text>
                    </a></g>
                </g>
            </g>
        }
    });
    spots.collect_view()
}

/// People as dots. Each keeps their own, which glides from one village to the next.
fn walkers(scene: &Arc<Scene>, there: Memo<Year>) -> impl IntoView + use<> {
    let dots = scene.people.iter().rev().map(|walker| {
        let (id, ink) = (walker.id, walker.line.class());
        let standing = Memo::new(move |_| there.with(|year| year.standing.get(&id).copied()));
        let places = Arc::clone(scene);
        // Who is not there yet, or no longer, fades where they last stood.
        let last = Memo::new(move |before: Option<&(f64, f64)>| {
            let spot = standing.get().and_then(|(place, ..)| places.places.get(&place));
            spot.map(|s| (s.x, s.y)).or(before.copied()).unwrap_or_default()
        });
        let shift = Memo::new(move |before: Option<&(f64, f64)>| {
            let shift = standing.get().map(|(_, dx, dy)| (dx, dy));
            shift.or(before.copied()).unwrap_or_default()
        });
        view! {
            <g
                class=move || class("walker", &[(ink, true), ("off", standing.get().is_none())])
                style=move || { let (x, y) = last.get(); format!("transform:translate({x:.2}px,{y:.2}px)") }
            >
                <g class="fix">
                    <a href=href(id) aria-label=walker.name.clone()>
                        <circle
                            r=if walker.ancestor { 6.5 } else { 4.0 }
                            style=move || { let (x, y) = shift.get(); format!("transform:translate({x:.1}px,{y:.1}px)") }
                        >
                            <title>{walker.name.clone()}</title>
                        </circle>
                    </a>
                </g>
            </g>
        }
    });
    dots.collect_view()
}

/// The year, and what happened last.
#[component]
fn Now(scene: Arc<Scene>, year: Memo<i32>) -> impl IntoView {
    let state = expect_context::<State>();
    let latest = Memo::new(move |_| scene.latest(year.get(), FEED));
    let item = move |event: Event| {
        let new = event.year;
        let people = state.with_untracked(|p| {
            state.lines.with_untracked(|lines| {
                let people = event.people.iter().map(|id| model::relative(p, lines, *id));
                people.collect::<Vec<_>>()
            })
        });
        let place = state.with_untracked(|p| p.place(event.place).map(|g| g.name.clone()));
        let face = people.first().map(|p| (p.id, p.line));
        view! {
            <li class:new=move || year.get() <= new + 1>
                {face.map(|(person, line)| view! { <Face person line side=72 /> })}
                <span class="when">{text::date(event.date)}", "{place}</span>
                <span class="what">
                    {text::happened(event.kind)}" "
                    {people.into_iter().enumerate().map(|(n, person)| view! {
                        {(n > 0).then_some(word::and())}
                        <a href=href(person.id)>{person.name}</a>
                    }).collect_view()}
                </span>
            </li>
        }
    };
    view! {
        <div class="now">
            <p class="year" aria-hidden="true">{move || year.get()}</p>
            <ol>
                <For
                    each=move || latest.get()
                    key=|e| (e.kind, e.people.clone(), e.date.to_string())
                    children=item
                />
            </ol>
        </div>
    }
}

/// Play, and all years with what happened in them, in the colours of the four lines.
#[component]
fn Time(scene: Arc<Scene>, player: Player, year: Memo<i32>) -> impl IntoView {
    let state = expect_context::<State>();
    let (first, last) = (scene.first, scene.last);
    let span = f64::from((last - first).max(1));
    let at = move |year: f64| (year - f64::from(first)) / span * 100.0;
    let marks: BTreeSet<(i32, &'static str)> = state.with_untracked(|p| {
        state.lines.with_untracked(|lines| {
            let events = scene.journey.events.iter();
            let mark = |e: &Event| Some((e.year, lines.of(p, *e.people.first()?).class()));
            events.filter_map(mark).collect()
        })
    });
    let marks = marks.into_iter().map(|(year, ink)| {
        view! { <i class=ink style=format!("left:{:.2}%", at(f64::from(year))) /> }
    });
    let every = [10, 25, 50, 100, 200]
        .into_iter()
        .find(|n| (last - first) / n <= 9);
    let every = every.unwrap_or(500);
    let ticks = (first / every + 1..=last / every).map(|n| {
        let year = n * every;
        view! { <span class="tick" style=format!("left:{:.2}%", at(f64::from(year)))>{year}</span> }
    });
    let label = move || {
        if player.playing.get() {
            word::pause()
        } else {
            word::play()
        }
    };
    let slide = move |e: ev::Event| {
        player.playing.set(false);
        player.begun.set_value(true);
        if let Ok(year) = event_target_value(&e).parse() {
            player.go_to(year);
        }
    };
    view! {
        <div class="time">
            <button class="run" title=label aria-label=label on:click=move |_| player.play()>
                {move || icon(if player.playing.get() { Icon::Pause } else { Icon::Play })}
            </button>
            <div class="years">
                {ticks.collect_view()}
                {marks.collect_view()}
                <div class="head" style=move || format!("left:{:.3}%", at(player.now.get()))></div>
                <input
                    type="range"
                    min=first
                    max=last
                    step="1"
                    aria-label=word::year()
                    prop:value=move || year.get().to_string()
                    on:input=slide
                />
            </div>
        </div>
    }
}

#[component]
fn Scale(km: f64, view: RwSignal<View>) -> impl IntoView {
    let bar = Memo::new(move |_| {
        let pixels = km * view.get().scale;
        let round = [1000.0, 500.0, 200.0, 100.0, 50.0, 20.0, 10.0, 5.0, 2.0];
        let length = round
            .into_iter()
            .find(|n| n * pixels < 150.0)
            .unwrap_or(1.0);
        ((length * pixels).round(), length)
    });
    view! {
        <p class="scale" aria-hidden="true">
            <i style=move || format!("width:{}px", bar.get().0)></i>
            {move || text::kilometres(bar.get().1)}
        </p>
    }
}

/// Only while editing: places nobody has put on the map.
#[component]
fn Unplaced(scene: Arc<Scene>) -> impl IntoView {
    let state = expect_context::<State>();
    let any = !scene.unplaced.is_empty();
    any.then(|| {
        let places = scene.unplaced.iter().map(|(id, name)| {
            view! { <li><a href=href(*id)>{name.clone()}</a></li> }
        });
        view! {
            <div class="unplaced" hidden=move || !state.editing.get()>
                <p>{word::unplaced()}</p>
                <ul>{places.collect_view()}</ul>
            </div>
        }
    })
}

/// Offers to download the land, saying who learns what.
#[component]
fn Fetch(land: RwSignal<Under>, missing: bool) -> impl IntoView {
    let state = expect_context::<State>();
    let busy = RwSignal::new(false);
    let fetch = move |_| {
        busy.set(true);
        spawn_local(async move {
            let drawn = api::draw_map().await;
            let _ = busy.try_set(false);
            match drawn {
                Ok(drawn) => {
                    if drawn.problem.is_some() {
                        state.tell(word::no_rivers().to_owned());
                    }
                    let _ = land.try_set(Under::Land(Arc::new(drawn.land)));
                }
                Err(failure) => state.tell(failure.to_string()),
            }
        });
    };
    view! {
        <div class="fetch" hidden=move || !missing && !state.editing.get()>
            <h2>{if missing { word::no_land() } else { word::land_too_small() }}</h2>
            <p>{word::no_land_help()}</p>
            <button class="plain-button" disabled=busy on:click=fetch>
                {move || if busy.get() { word::drawing_land() } else { word::draw_land() }}
            </button>
        </div>
    }
}
