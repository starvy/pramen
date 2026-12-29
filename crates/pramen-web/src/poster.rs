//! The family on one sheet, to hang on a wall or to send to somebody.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use gloo_net::http::Request;
use leptos::{
    prelude::*,
    task::spawn_local,
    wasm_bindgen::{JsCast, JsValue},
};
use pramen_core::{Entity, HistoricalDate, Id, Project, Viewer};
use wasm_bindgen_futures::JsFuture;

use crate::{
    app::State,
    chart::{Detail, chart},
    face::portrait,
    form::Options,
    icon::{Icon, icon},
    model::person_name,
    publication::this_year,
    river::{Paper, River, Text, Words},
    route::{Page, href},
    text, word,
};

/// Side of a saved picture. Phones refuse to draw much more.
const PICTURE: f64 = 4800.0;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Audience {
    /// Without the living and without what is kept in the family, as on a website.
    Everybody,
    Family,
}

/// What somebody chose for their poster.
#[derive(Debug, Clone, Copy)]
struct Choices {
    /// Theirs, instead of the name of the family.
    title: RwSignal<Option<String>>,
    audience: RwSignal<Audience>,
    /// Generations back from the one it leads to.
    depth: RwSignal<usize>,
    years: RwSignal<bool>,
    paper: RwSignal<Paper>,
}

/// Everything the drawing needs.
#[derive(Debug, Clone, PartialEq)]
struct Poster {
    river: River,
    /// How many generations there would be.
    deepest: usize,
    title: String,
    subtitle: String,
    faces: BTreeMap<Id, String>,
    /// Those who stand on it without a name.
    nameless: Vec<Id>,
}

fn poster(
    project: &Project,
    centre: Id,
    detail: Detail,
    depth: usize,
    all: bool,
) -> Option<Poster> {
    let chart = chart(project, centre, &BTreeSet::new(), detail)?;
    let shown = |file: Id| all || project.get(file).is_some_and(Entity::is_published);
    let faces = chart.cards.iter().filter_map(|card| {
        let file = portrait(project, card.id).filter(|file| shown(*file))?;
        Some((card.id, format!("media/faces/{file}/{}?side=360", card.id)))
    });
    let faces = faces.collect();
    let deepest = chart.layout.nodes.iter().map(|n| n.generation).max()?;
    let river = River::new(&chart, depth, &faces, word::private());
    let on_it = chart.layout.nodes.iter().zip(&chart.cards);
    let years = on_it
        .filter(|(node, _)| node.generation <= depth)
        .flat_map(|(_, card)| [project.born(card.id), project.died(card.id)])
        .flatten()
        .map(HistoricalDate::year);
    let years: BTreeSet<i32> = years.collect();
    let on_it = chart.layout.nodes.iter().zip(&chart.cards);
    let nameless = on_it
        .filter(|(node, card)| node.generation <= depth && card.name.is_empty())
        .map(|(_, card)| card.id);
    let nameless = nameless.collect();
    let name = project.person(centre).map(|p| p.name.clone());
    Some(Poster {
        subtitle: text::family_in_numbers(
            river.people() - 1,
            river.generations(),
            years.first().copied().zip(years.last().copied()),
        ),
        title: Some(project.title.clone())
            .filter(|title| !title.is_empty() && project.root == Some(centre))
            .or(name)
            .filter(|title| !title.is_empty())
            .unwrap_or_else(|| word::our_family().to_owned()),
        nameless,
        river,
        deepest,
        faces,
    })
}

fn words(poster: &Poster, title: Option<String>) -> Words {
    Words {
        title: title.unwrap_or_else(|| poster.title.clone()),
        subtitle: poster.subtitle.clone(),
        pale: word::pale_water().to_owned(),
        wide: word::wide_water().to_owned(),
    }
}

#[component]
pub fn PosterPage() -> impl IntoView {
    let state = expect_context::<State>();
    let choices = Choices {
        title: RwSignal::new(None),
        audience: RwSignal::new(Audience::Everybody),
        depth: RwSignal::new(usize::MAX),
        years: RwSignal::new(state.years.get_untracked()),
        paper: RwSignal::new(Paper::Day),
    };
    let Choices {
        title,
        audience,
        depth,
        years,
        paper,
    } = choices;
    let busy = RwSignal::new(false);
    let failed = RwSignal::new(false);

    let seen = Memo::new(move |_| {
        let project = state.project.get()?;
        Some(match audience.get() {
            Audience::Family => project,
            Audience::Everybody => Arc::new(project.seen_by(&Viewer::Public { year: this_year() })),
        })
    });
    let drawn = Memo::new(move |_| {
        let project = seen.get()?;
        let centre = state.with(|p| state.centre.get().or(p.root))?;
        let detail = Detail {
            gaps: false,
            years: years.get(),
        };
        let all = audience.get() == Audience::Family;
        poster(&project, centre, detail, depth.get(), all)
    });
    let svg = move || {
        drawn.with(|poster| {
            poster.as_ref().map(|poster| {
                let words = words(poster, title.get());
                poster.river.svg(paper.get(), &words, &poster.faces)
            })
        })
    };
    let save = move |_| {
        let Some(poster) = drawn.get_untracked() else {
            return;
        };
        let words = words(&poster, title.get_untracked());
        busy.set(true);
        failed.set(false);
        spawn_local(async move {
            let saved = save(&poster, paper.get_untracked(), &words).await;
            busy.set(false);
            failed.set(saved.is_err());
        });
    };

    view! {
        <article class="page poster">
            <header>
                <h1>{word::poster()}</h1>
                <div class="poster-ends">
                    <button class="plain-button" disabled=move || busy.get() || drawn.with(Option::is_none) on:click=save>
                        {icon(Icon::Import)}
                        {move || if busy.get() { word::drawing() } else { word::save_picture() }}
                    </button>
                    <button class="plain-button main" disabled=move || drawn.with(Option::is_none) on:click=move |_| { let _ = window().print(); }>
                        {word::print()}
                    </button>
                    <a class="quiet-button" href=move || Page::Tree(state.centre.get()).href()>{word::back_to_tree()}</a>
                </div>
            </header>
            <Selection choices drawn />
            <p class="hint">
                {move || match audience.get() {
                    Audience::Everybody => word::for_everybody_help(),
                    Audience::Family => word::for_family_help(),
                }}
                " "
                {move || drawn.with(|p| p.as_ref().map(|p| text::reads_well(p.river.sheet())))}
            </p>
            {move || {
                let nameless = drawn.with(|p| p.as_ref().map(|p| p.nameless.clone()).unwrap_or_default());
                (!nameless.is_empty()).then(|| view! {
                    <p class="hint">
                        {word::nameless_people()}
                        {nameless.into_iter().enumerate().map(|(n, id)| view! {
                            {if n > 0 { ", " } else { " " }}
                            <a href=href(id)>{state.with(|p| person_name(p, id))}</a>
                        }).collect_view()}
                        ". "
                        {word::nameless_people_help()}
                    </p>
                })
            }}
            {move || failed.get().then(|| view! { <p class="flag" role="alert">{word::no_picture_saved()}</p> })}
            {move || svg().map_or_else(
                || view! { <p class="hint">{word::nobody_on_poster()}</p> }.into_any(),
                // Everything written into it by people is escaped there.
                |svg| view! { <div class="poster-sheet" style=format!("background:{}", paper.get().ground()) inner_html=svg></div> }.into_any(),
            )}
        </article>
    }
}

#[component]
fn Selection(choices: Choices, drawn: Memo<Option<Poster>>) -> impl IntoView {
    let Choices {
        title,
        audience,
        depth,
        years,
        paper,
    } = choices;
    let deepest = Memo::new(move |_| drawn.with(|p| p.as_ref().map_or(0, |p| p.deepest)));
    let generations = move || {
        let deepest = deepest.get();
        let chosen = depth.get().min(deepest);
        (deepest > 1).then(|| {
            let choose = move |e| {
                let depth_ = event_target_value(&e).parse().unwrap_or(usize::MAX);
                depth.set(depth_);
            };
            view! {
                <label class="field">
                    <span>{word::generations()}</span>
                    <select on:change=choose>
                        {(1..=deepest).rev().map(|n| view! { <option value=n selected=n == chosen>{n + 1}</option> }).collect_view()}
                    </select>
                </label>
            }
        })
    };

    view! {
        <div class="poster-choices">
            <label class="field title">
                <span>{word::poster_title()}</span>
                <input
                    type="text"
                    prop:value=move || title.get().unwrap_or_else(|| drawn.with(|p| p.as_ref().map(|p| p.title.clone()).unwrap_or_default()))
                    on:input=move |e| title.set(Some(event_target_value(&e)))
                />
            </label>
            <Options
                legend=word::for_whom()
                options=vec![(Audience::Everybody, word::for_everybody().to_owned()), (Audience::Family, word::for_family().to_owned())]
                value=audience
            />
            {generations}
            <Options legend=word::dates() options=vec![(false, word::to_the_day().to_owned()), (true, word::in_years().to_owned())] value=years />
            <Options legend=word::paper() options=vec![(Paper::Day, word::day().to_owned()), (Paper::Night, word::night().to_owned())] value=paper />
        </div>
    }
}

/// Draws the poster on a canvas and hands it over as a file. An image may load nothing from elsewhere, so the
/// portraits go into it. Fonts would too, but nothing tells when they are ready there: what is written comes on
/// top, in the fonts of the page.
async fn save(poster: &Poster, paper: Paper, words: &Words) -> Result<(), JsValue> {
    let mut faces = BTreeMap::new();
    for (person, address) in &poster.faces {
        faces.insert(*person, fetched(address, "image/jpeg").await?);
    }
    let svg = poster.river.drawing(paper, &faces);
    let (width, height) = (PICTURE, PICTURE * poster.river.height / poster.river.width);
    // Without a size of its own an image is as large as its text says, which is nothing in some browsers.
    let size = format!("<svg width=\"{width:.0}\" height=\"{height:.0}\" ");
    let svg = svg.replacen("<svg ", &size, 1);

    let image = web_sys::HtmlImageElement::new()?;
    let source = js_sys::encode_uri_component(&svg);
    image.set_src(&format!(
        "data:image/svg+xml;charset=utf-8,{}",
        String::from(source)
    ));
    JsFuture::from(image.decode()).await?;
    let canvas: web_sys::HtmlCanvasElement = document().create_element("canvas")?.unchecked_into();
    let pixels = |side: f64| format!("{side:.0}").parse().unwrap_or_default();
    canvas.set_width(pixels(width));
    canvas.set_height(pixels(height));
    let context: web_sys::CanvasRenderingContext2d = canvas
        .get_context("2d")?
        .ok_or(JsValue::NULL)?
        .unchecked_into();
    context.draw_image_with_html_image_element_and_dw_and_dh(&image, 0.0, 0.0, width, height)?;
    let scale = width / poster.river.width;
    context.scale(scale, scale)?;
    context.set_line_join("round");
    context.set_line_width(Text::HALO);
    context.set_stroke_style_str(&paper.ground().to_string());
    for text in poster.river.texts(paper, words, &faces) {
        let (weight, family) = if text.serif {
            (600, Text::SERIF)
        } else {
            (400, Text::PLAIN)
        };
        context.set_font(&format!("{weight} {}px {family}", text.size));
        context.set_fill_style_str(&text.colour);
        context.stroke_text(&text.words, text.x, text.y)?;
        context.fill_text(&text.words, text.x, text.y)?;
    }
    let link: web_sys::HtmlAnchorElement = document().create_element("a")?.unchecked_into();
    link.set_href(&canvas.to_data_url_with_type("image/png")?);
    link.set_download(&format!("{}.png", file_name(&words.title)));
    link.click();
    Ok(())
}

async fn fetched(address: &str, kind: &str) -> Result<String, JsValue> {
    let failed = |e: gloo_net::Error| JsValue::from_str(&e.to_string());
    let answer = Request::get(address).send().await.map_err(failed)?;
    if !answer.ok() {
        return Err(JsValue::from_str(address));
    }
    let bytes = answer.binary().await.map_err(failed)?;
    let text: String = bytes.into_iter().map(char::from).collect();
    Ok(format!("data:{kind};base64,{}", window().btoa(&text)?))
}

/// A title without what no file may be called.
fn file_name(title: &str) -> String {
    let kept = title
        .chars()
        .map(|c| if c.is_alphanumeric() { c } else { ' ' });
    let kept: String = kept.collect();
    let words: Vec<&str> = kept.split_whitespace().collect();
    if words.is_empty() {
        "pramen".to_owned()
    } else {
        words.join("-")
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::*;
    use crate::fixture;

    #[test]
    fn a_poster_for_everybody_does_not_name_the_living() {
        let mut p = fixture::project();
        fixture::change(
            &mut p,
            json!([{"op": "update", "id": "P1", "set": {"living": true}}]),
        );
        let seen = p.seen_by(&Viewer::Public { year: 2026 });
        let drawn = |p: &Project| {
            let poster = poster(p, fixture::id("P1"), Detail::default(), 9, false).unwrap();
            let words = Words {
                title: poster.title.clone(),
                ..Words::default()
            };
            poster.river.svg(Paper::Day, &words, &poster.faces)
        };
        assert!(drawn(&p).contains("Jan Novák"));
        let public = drawn(&seen);
        assert!(!public.contains("Jan Novák") && public.contains(">Private<"));
        assert!(public.contains("Petr Novák"));
    }

    #[test]
    fn a_file_gets_a_plain_name() {
        assert_eq!(file_name("Novák of Lhota: 1/2"), "Novák-of-Lhota-1-2");
        assert_eq!(file_name("…"), "pramen");
    }
}
