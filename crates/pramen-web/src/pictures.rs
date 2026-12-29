//! Bringing photographs in, describing them, and marking who is on them.

use leptos::{html, prelude::*, task::spawn_local, wasm_bindgen::JsCast};
use pramen_core::{
    Id, Region,
    model::{Depicted, File},
};
use web_sys::{DragEvent, FileList, HtmlInputElement, PointerEvent};

use crate::{
    api,
    app::State,
    edit::{self, Pick},
    editor::What,
    form::{DateText, Form, Frame, Picker, Text, date_of},
    model::{self, find_people, find_places},
    record::Picture,
    text,
};

/// Boxes smaller than this part of the picture are a slip of the finger.
const SMALLEST: f64 = 0.02;

/// Takes pictures and documents that are chosen or dropped. `person` is on them.
#[component]
pub fn Uploader(person: Id) -> impl IntoView {
    let state = expect_context::<State>();
    let left = RwSignal::new(0_usize);
    let problems = RwSignal::new(Vec::<String>::new());
    let over = RwSignal::new(false);
    let take = move |files: Option<FileList>| {
        let files: Vec<web_sys::File> = files
            .map(|files| (0..files.length()).filter_map(|n| files.get(n)).collect())
            .unwrap_or_default();
        if files.is_empty() || left.get_untracked() > 0 {
            return;
        }
        left.set(files.len());
        problems.set(Vec::new());
        spawn_local(async move {
            let (mut numbers, mut last) = (Vec::new(), None);
            // One after another: phones choke on many large pictures at once.
            for file in &files {
                let title = title_of(&file.name()).unwrap_or_else(|| {
                    let name = state.with_untracked(|p| model::person_name(p, person));
                    text::photo_of(&name)
                });
                match api::upload(file, &title, person).await {
                    Ok(stored) => {
                        numbers.extend(stored.number);
                        last = Some(stored.id);
                    }
                    Err(failure) => {
                        let problem = format!("{}: {failure}", file.name());
                        let _ = problems.try_update(|p| p.push(problem));
                    }
                }
                let _ = left.try_update(|left| *left -= 1);
            }
            if !numbers.is_empty() {
                state.saved(text::uploaded(numbers.len()), numbers);
            }
            // Somebody who brings one picture wants to say what it is.
            if let (1, Some(id), None) = (files.len(), last, state.open.get_untracked()) {
                state.open_form(id, What::Entry);
            }
        });
    };
    let on_drop = move |e: DragEvent| {
        e.prevent_default();
        over.set(false);
        take(e.data_transfer().and_then(|d| d.files()));
    };
    view! {
        <label
            class="uploader"
            class:over=over
            on:dragover=move |e| { e.prevent_default(); over.set(true); }
            on:dragleave=move |_| over.set(false)
            on:drop=on_drop
        >
            <input
                type="file"
                multiple
                // Naming the types makes phones turn their own format into one that everybody can read.
                accept="image/jpeg,image/png,image/webp,application/pdf"
                disabled=move || { left.get() > 0 }
                on:change=move |e| {
                    let input: HtmlInputElement = event_target(&e);
                    take(input.files());
                    input.set_value("");
                }
            />
            <span role="status">{move || match left.get() {
                0 => text::ADD_PHOTOS.to_owned(),
                n => text::uploading(n),
            }}</span>
        </label>
        {move || problems.get().into_iter().map(|p| view! { <p class="problem" role="alert">{p}</p> }).collect_view()}
    }
}

/// Words that cameras and phones put into names of files.
const MADE_UP: [&str; 9] = [
    "img",
    "image",
    "dsc",
    "dscn",
    "pxl",
    "photo",
    "scan",
    "screenshot",
    "whatsapp",
];

/// A title from the name of a file, unless a camera made it up.
fn title_of(file: &str) -> Option<String> {
    let stem = file.rsplit_once('.').map_or(file, |(stem, _)| stem);
    let words: Vec<&str> = stem
        .split(|c: char| c == '_' || c == '-' || c.is_whitespace())
        .filter(|w| !w.is_empty())
        .collect();
    let telling = words.iter().any(|word| {
        let word = word.to_lowercase();
        let letters = word.trim_end_matches(char::is_numeric);
        letters.chars().count() > 2 && !MADE_UP.contains(&letters)
    });
    telling.then(|| words.join(" "))
}

/// What a picture or document is.
#[component]
pub fn FileForm(id: Id) -> impl IntoView {
    let form = Form::new(expect_context::<State>());
    let before = form.base().file(id).cloned().unwrap_or_default();
    let title = RwSignal::new(before.title.clone());
    let date = RwSignal::new(before.date.map(text::date).unwrap_or_default());
    let place = RwSignal::new(before.place.map(Pick::Known));
    let rights = RwSignal::new(before.rights.clone());
    let note = RwSignal::new(before.note.clone());
    let heading = text::edit(&before.title);
    let removed = text::removed_fact(&before.title);
    let save = move |()| {
        let trimmed = |s: RwSignal<String>| s.get_untracked().trim().to_owned();
        let Ok(date) = date_of(date) else {
            return form.refuse(text::DATE_UNREADABLE);
        };
        let after = File {
            title: trimmed(title),
            date,
            rights: trimmed(rights),
            note: trimmed(note),
            ..before.clone()
        };
        if after.title.is_empty() {
            return form.refuse(text::NEEDS_TITLE);
        }
        let reason = text::described(&after.title);
        let ops = edit::file(id, &before, after, place.get_untracked().as_ref());
        form.save(ops, reason, |_| ());
    };
    let remove = move |()| form.save(vec![edit::delete(id)], removed.clone(), |_| ());
    view! {
        <Frame form title=heading save remove=Some((text::REMOVE, Callback::new(remove)))>
            <Text label=text::TITLE value=title />
            <div class="side-by-side">
                <DateText label=text::DATE value=date />
                <Picker label=text::PLACE value=place find=find_places new=text::new_place unique=true />
            </div>
            <Text label=text::NOTE value=note rows=3 />
            <Text label=text::RIGHTS_FROM value=rights />
        </Frame>
    }
}

/// Who is on a picture: a box is drawn and named, or somebody is only named.
#[component]
pub fn MarksForm(id: Id) -> impl IntoView {
    let state = expect_context::<State>();
    let form = Form::new(state);
    let before = form.base().file(id).cloned().unwrap_or_default();
    let title = before.title.clone();
    let people = RwSignal::new(before.people.clone());
    let drawn = RwSignal::new(None::<Region>);
    let who = RwSignal::new(None::<Pick>);
    Effect::new(move |_| {
        if let Some(Pick::Known(person)) = who.get() {
            let region = drawn.get_untracked();
            people.update(|all| match all.iter_mut().find(|d| d.person == person) {
                Some(there) => there.region = region.or(there.region),
                None => all.push(Depicted { person, region }),
            });
            drawn.set(None);
            who.set(None);
        }
    });
    let reason = text::marked(&title);
    let save = move |()| {
        // A box without a name would be lost without a word.
        if drawn.get_untracked().is_some() {
            return form.refuse(text::NAME_THE_BOX);
        }
        let after = File {
            people: people.get_untracked(),
            ..before.clone()
        };
        let place = before.place.map(Pick::Known);
        let ops = edit::file(id, &before, after, place.as_ref());
        form.save(ops, reason.clone(), |_| ());
    };
    let name = move |id: Id| state.with(|p| model::person_name(p, id));
    let boxes = move || {
        let named = people
            .get()
            .into_iter()
            .filter_map(move |d| Some((d.region?, name(d.person))));
        let open = drawn.get().map(|region| (region, String::new()));
        named
            .chain(open)
            .map(|(region, name)| {
                let open = name.is_empty();
                view! {
                    <span class="mark-box" class:open=open style=place_of(region)>
                        <span>{name}</span>
                    </span>
                }
            })
            .collect_view()
    };
    view! {
        <Frame form title=text::WHO_IS_ON_IT.to_owned() save>
            <p class="hint">{text::DRAW_HELP}</p>
            <Drawing drawn>
                <Picture src=model::picture_url(id) alt=title />
                {boxes}
            </Drawing>
            <Picker label=text::WHO_IS_THIS value=who find=find_people />
            <ul class="chosen">
                {move || people.get().into_iter().map(|d| {
                    let label = name(d.person);
                    let drop = text::take_out(&label);
                    let take_out = move |_| {
                        people.update(|all| all.retain(|other| other.person != d.person));
                        state.typed.set(true);
                    };
                    view! {
                        <li class="chip">
                            {label}
                            <button type="button" aria-label=drop.clone() title=drop on:click=take_out>
                                <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M5 5l10 10M15 5L5 15" /></svg>
                            </button>
                        </li>
                    }
                }).collect_view()}
            </ul>
        </Frame>
    }
}

/// Where a region lies in a frame around its picture.
pub fn place_of(region: Region) -> String {
    let Region { x, y, w, h } = region;
    let [x, y, w, h] = [x, y, w, h].map(|part| part * 100.0);
    format!("left:{x:.2}%;top:{y:.2}%;width:{w:.2}%;height:{h:.2}%")
}

/// The surface over a picture on which a box is drawn with a mouse, a pen or a finger.
#[component]
fn Drawing(drawn: RwSignal<Option<Region>>, children: Children) -> impl IntoView {
    let state = expect_context::<State>();
    let surface = NodeRef::<html::Div>::new();
    let start = RwSignal::new(None::<(f64, f64)>);
    let at = move |e: &PointerEvent| {
        let frame = surface.get_untracked()?.get_bounding_client_rect();
        let part = |v: f64, from: f64, size: f64| ((v - from) / size.max(1.0)).clamp(0.0, 1.0);
        Some((
            part(f64::from(e.client_x()), frame.left(), frame.width()),
            part(f64::from(e.client_y()), frame.top(), frame.height()),
        ))
    };
    let down = move |e: PointerEvent| {
        if e.button() != 0 {
            return;
        }
        e.prevent_default();
        // Without capture the box only stops growing at the edge.
        if let Some(surface) = surface.get_untracked() {
            let _ = surface.set_pointer_capture(e.pointer_id());
        }
        start.set(at(&e));
        drawn.set(None);
    };
    let drag = move |e: PointerEvent| {
        if let (Some((x1, y1)), Some((x2, y2))) = (start.get_untracked(), at(&e)) {
            let region = Region::new(x1.min(x2), y1.min(y2), (x2 - x1).abs(), (y2 - y1).abs());
            drawn.set(region.ok());
        }
    };
    let up = move |_| {
        start.set(None);
        match drawn.get_untracked() {
            None => return,
            Some(r) if r.w < SMALLEST || r.h < SMALLEST => return drawn.set(None),
            Some(_) => state.typed.set(true),
        }
        // The next thing to do is to say who it is.
        let form = surface
            .get_untracked()
            .and_then(|s| s.closest("form").ok().flatten());
        let field = form.and_then(|f| f.query_selector("[role=combobox]").ok().flatten());
        if let Some(field) = field.and_then(|f| f.dyn_into::<HtmlInputElement>().ok()) {
            let _ = field.focus();
        }
    };
    view! {
        <div
            class="marked drawing"
            node_ref=surface
            on:pointerdown=down
            on:pointermove=drag
            on:pointerup=up
            on:pointercancel=move |_| { start.set(None); drawn.set(None); }
            on:dragstart=|e| e.prevent_default()
        >
            {children()}
        </div>
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn cameras_give_no_titles() {
        for made_up in [
            "IMG_2031.JPG",
            "DSC00012.jpg",
            "PXL_20230514_1201.jpg",
            "20230514-1.png",
            "IMG-20230514-WA0003.jpg",
            "image.png",
        ] {
            assert_eq!(title_of(made_up), None, "{made_up}");
        }
        let told = title_of("svatba_Lhota-1931.jpg");
        assert_eq!(told.as_deref(), Some("svatba Lhota 1931"));
    }
}
