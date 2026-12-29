//! Entering what one has read: a record with its source, and what it proves.

use leptos::prelude::*;
use pramen_core::{
    Entity, Id, Kind, Region,
    model::{Certainty, ClaimKind, Mention, Part, Quality, Record, RecordKind, Source},
    reading::{compare, decide},
};
use web_sys::{DragEvent, FileList, HtmlInputElement};

use crate::{
    app::State,
    edit::{self, Pick, Written},
    editor::What,
    form::{Checks, Chip, DateText, Form, Frame, Options, Picker, Select, Several, Text, date_of},
    model::{self, find_people, find_places, find_sources},
    pictures::{Drawing, place_of, title_of},
    record::Picture,
    text, word,
};

const KINDS: [RecordKind; 18] = [
    RecordKind::Birth,
    RecordKind::Marriage,
    RecordKind::Death,
    RecordKind::Census,
    RecordKind::Land,
    RecordKind::Military,
    RecordKind::Tax,
    RecordKind::Court,
    RecordKind::Probate,
    RecordKind::Migration,
    RecordKind::Directory,
    RecordKind::Newspaper,
    RecordKind::Index,
    RecordKind::Photo,
    RecordKind::Letter,
    RecordKind::Testimony,
    RecordKind::Report,
    RecordKind::Other,
];

/// Languages offered for a transcription, by their codes.
const LANGUAGES: [&str; 21] = [
    "cs", "da", "de", "en", "es", "fr", "he", "hr", "hu", "it", "la", "nl", "no", "pl", "pt", "ru",
    "sk", "sl", "sv", "uk", "yi",
];

/// The record that most often proves a fact of this kind.
const fn usual(kind: ClaimKind) -> RecordKind {
    match kind {
        ClaimKind::Birth | ClaimKind::Baptism | ClaimKind::Parent => RecordKind::Birth,
        ClaimKind::Marriage | ClaimKind::Divorce | ClaimKind::Partner => RecordKind::Marriage,
        ClaimKind::Death | ClaimKind::Burial => RecordKind::Death,
        ClaimKind::Residence => RecordKind::Census,
        ClaimKind::Military => RecordKind::Military,
        _ => RecordKind::Other,
    }
}

/// Somebody a record names, as they are being filled in.
#[derive(Debug, Clone, Copy)]
struct Row {
    key: usize,
    name: RwSignal<String>,
    role: RwSignal<String>,
    person: RwSignal<Option<Pick>>,
    detail: RwSignal<String>,
}

impl Row {
    fn new(key: usize, mention: Mention) -> Self {
        Self {
            key,
            name: RwSignal::new(mention.name),
            role: RwSignal::new(mention.role),
            person: RwSignal::new(mention.person.map(Pick::Known)),
            detail: RwSignal::new(mention.detail),
        }
    }

    /// The mention, and the name of somebody who is not in the tree yet. Whoever is chosen and has no name of
    /// their own in the record gets that of the tree.
    fn mention(self, state: State) -> (Mention, Option<String>) {
        let trimmed = |s: RwSignal<String>| s.get_untracked().trim().to_owned();
        let (person, new) = match self.person.get_untracked() {
            Some(Pick::Known(id)) => (Some(id), None),
            Some(Pick::New(name)) => (None, Some(name.trim().to_owned())),
            None => (None, None),
        };
        let mut name = trimmed(self.name);
        if name.is_empty() {
            let known = person.map(|id| state.with_untracked(|p| model::person_name(p, id)));
            name = known.or_else(|| new.clone()).unwrap_or_default();
        }
        let mention = Mention {
            name,
            role: trimmed(self.role),
            person,
            detail: trimmed(self.detail),
        };
        (mention, new)
    }
}

/// A new record about `person`, which may prove `fact`; or `record` to correct.
#[component]
#[allow(clippy::too_many_lines)] // one form, read from top to bottom
pub fn RecordForm(record: Option<Id>, person: Option<Id>, fact: Option<Id>) -> impl IntoView {
    let state = expect_context::<State>();
    let form = Form::new(state);
    let base = form.base();
    let before = record.and_then(|id| Some((id, base.record(id)?.clone())));
    let known = before.as_ref().map(|(_, r)| r.clone());
    let from = fact.and_then(|id| base.claim(id)).map(|c| usual(c.kind));
    let known = known.unwrap_or_else(|| Record {
        source: Id::new(Kind::Source, 0),
        kind: from.unwrap_or(RecordKind::Birth),
        title: String::new(),
        date: None,
        date_text: String::new(),
        page: String::new(),
        parts: Vec::new(),
        url: String::new(),
        language: String::new(),
        transcription: String::new(),
        readings: Vec::new(),
        translations: std::collections::BTreeMap::default(),
        summary: String::new(),
        people: person
            .iter()
            .map(|id| Mention {
                name: model::person_name(&base, *id),
                person: Some(*id),
                ..Mention::default()
            })
            .collect(),
        doubts: String::new(),
        visible_to: None,
    });

    let source = RwSignal::new(before.as_ref().map(|(_, r)| Pick::Known(r.source)));
    let archive = RwSignal::new(String::new());
    let shelf_mark = RwSignal::new(String::new());
    let quality = RwSignal::new(Quality::Original);
    let kind = RwSignal::new(known.kind);
    let title = RwSignal::new(known.title.clone());
    let date = RwSignal::new(known.date.map(text::date).unwrap_or_default());
    let date_text = RwSignal::new(known.date_text.clone());
    let page = RwSignal::new(known.page.clone());
    let url = RwSignal::new(known.url.clone());
    let words = RwSignal::new(known.transcription.clone());
    let language = RwSignal::new(known.language.clone());
    let summary = RwSignal::new(known.summary.clone());
    let doubts = RwSignal::new(known.doubts.clone());
    let parts: Vec<(usize, Part)> = known.parts.iter().cloned().enumerate().collect();
    let parts = RwSignal::new(parts);
    let files = RwSignal::new_local(Vec::<web_sys::File>::new());
    let rows = known.people.iter().cloned().enumerate();
    let rows = RwSignal::new(rows.map(|(n, m)| Row::new(n, m)).collect::<Vec<_>>());

    let open = person.map(|id| model::unproven(&base, id));
    let open = open.unwrap_or_default();
    let proves = RwSignal::new(fact.into_iter().collect::<Vec<Id>>());
    let certainty = RwSignal::new(None::<Certainty>);
    let sure = [
        None,
        Some(Certainty::Certain),
        Some(Certainty::Probable),
        Some(Certainty::Possible),
    ];
    let sure = sure.map(|c| (c, c.map_or(word::leave_as_is(), text::certainty).to_owned()));

    let heading = match &before {
        Some((_, r)) => text::edit(&r.title),
        None => word::record().to_owned(),
    };
    let name = person.map(|id| model::person_name(&base, id));
    let given = Signal::derive(move || {
        let name = name.as_ref()?;
        Some(text::record_about(kind.get(), name))
    });
    let languages: Vec<(String, String)> = std::iter::once("")
        .chain(LANGUAGES)
        .chain(Some(known.language.as_str()).filter(|l| !LANGUAGES.contains(l) && !l.is_empty()))
        .map(|l| {
            let name = if l.is_empty() {
                word::not_known()
            } else {
                text::language(l)
            };
            (l.to_owned(), name.to_owned())
        })
        .collect();

    let unsettled = !known.unsettled().is_empty();
    let looked_again = RwSignal::new(false);

    let edited = before.clone();
    let save = move |()| {
        let trimmed = |s: RwSignal<String>| s.get_untracked().trim().to_owned();
        let Some(source) = source.get_untracked() else {
            return form.refuse(word::needs_source());
        };
        let Ok(date) = date_of(date) else {
            return form.refuse(word::date_unreadable());
        };
        let (people, new): (Vec<Mention>, Vec<Option<String>>) = rows
            .get_untracked()
            .into_iter()
            .map(|row| row.mention(state))
            .filter(|(m, _)| *m != Mention::default())
            .unzip();
        let new = new.into_iter().enumerate();
        let new_people = new.filter_map(|(n, name)| Some((n, name?))).collect();
        if people.iter().any(|m| m.name.is_empty()) {
            return form.refuse(word::needs_written_name());
        }
        let title = Some(trimmed(title)).filter(|t| !t.is_empty());
        let Some(title) = title.or_else(|| given.get_untracked()) else {
            return form.refuse(word::needs_title());
        };
        let mut written = Written {
            record: Record {
                kind: kind.get_untracked(),
                date,
                date_text: trimmed(date_text),
                page: trimmed(page),
                parts: parts.get_untracked().into_iter().map(|(_, p)| p).collect(),
                url: trimmed(url),
                language: language.get_untracked(),
                transcription: trimmed(words),
                summary: trimmed(summary),
                people,
                doubts: trimmed(doubts),
                title,
                ..known.clone()
            },
            source,
            new_people,
            about: Source {
                repository: trimmed(archive),
                call_number: trimmed(shelf_mark),
                quality: quality.get_untracked(),
                ..Source::default()
            },
        };
        if looked_again.get_untracked() {
            let readings = written.record.readings.iter_mut();
            readings.for_each(|reading| reading.settled = true);
        }
        let title = written.record.title.clone();
        let reason = if edited.is_some() {
            text::corrected(&title)
        } else {
            text::added(&title)
        };
        let files = files.get_untracked().into_iter();
        let files = files.map(|file| {
            let name = title_of(&file.name()).unwrap_or_else(|| title.clone());
            (file, name)
        });
        let (edited, proves) = (edited.clone(), proves.get_untracked());
        let ops = move |files: &[Id]| {
            let new = files.iter().map(|id| Part {
                file: Some(*id),
                ..Part::default()
            });
            written.record.parts.extend(new);
            let mut ops = edit::record(edited.as_ref().map(|(id, r)| (*id, r)), &written);
            let base = form.base();
            let facts = proves.into_iter();
            let facts = facts.filter_map(|id| Some((id, base.claim(id)?)));
            ops.extend(facts.map(|(id, c)| edit::prove(id, c, certainty.get_untracked())));
            ops
        };
        form.save_with(files.collect(), ops, reason, |_| ());
    };
    let unused = record.filter(|id| base.referrers(*id).next().is_none());
    let remove = unused.zip(before).map(|(id, (_, r))| {
        let reason = text::removed_fact(&r.title);
        let remove = move |()| form.save(vec![edit::delete(id)], reason.clone(), |_| ());
        (word::remove(), Callback::new(remove))
    });
    let is_new = move || matches!(source.get(), Some(Pick::New(_)));
    view! {
        <Frame form title=heading save remove>
            <Picker label=word::where_written() value=source find=find_sources new=text::new_source unique=true />
            <Show when=move || source.with(Option::is_none)>
                <p class="hint">{word::where_written_help()}</p>
            </Show>
            <Show when=is_new>
                <div class="side-by-side">
                    <Text label=word::archive() value=archive />
                    <Text label=word::shelf_mark() value=shelf_mark />
                </div>
                <QualityOptions value=quality />
            </Show>
            <div class="side-by-side">
                <Select label=word::kind_of_record() options=KINDS.map(|k| (k, text::record(k).to_owned())).to_vec() value=kind />
                <Text label=word::page() value=page />
            </div>
            <div class="side-by-side">
                <DateText label=word::date() value=date />
                <Text label=word::date_written() value=date_text />
            </div>
            <Pictures record parts files />
            <Text label=word::word_for_word() value=words help=word::word_for_word_help() rows=5 />
            {unsettled.then(|| view! {
                <fieldset class="field options">
                    <legend>{word::read_differently()}</legend>
                    <div>
                        <label>
                            <input type="checkbox" bind:checked=looked_again />
                            <span>{word::looked_again()}</span>
                        </label>
                    </div>
                </fieldset>
            })}
            <details class="more">
                <summary>{word::more_fields()}</summary>
                <Select label=word::language() options=languages value=language />
                <Text label=word::summary() value=summary rows=2 />
                <Text label=word::doubts() value=doubts rows=2 />
                <Text label=word::address() value=url />
            </details>
            <People rows />
            <div class="field">
                <Text label=word::title() value=title />
                {move || given.get().filter(|_| title.with(|t| t.trim().is_empty())).map(|given| view! {
                    <small>{text::title_left_empty(&given)}</small>
                })}
            </div>
            {(!open.is_empty()).then(|| view! {
                <Checks legend=word::proves() options=open value=proves toggle=move |id| proves.update(|p| toggle(p, id)) />
                <Show when=move || !proves.with(Vec::is_empty)>
                    <Options legend=word::how_sure_now() options=sure.to_vec() value=certainty />
                </Show>
            })}
        </Frame>
    }
}

fn toggle(chosen: &mut Vec<Id>, id: Id) {
    let count = chosen.len();
    chosen.retain(|c| *c != id);
    if chosen.len() == count {
        chosen.push(id);
    }
}

/// The whole page, on which a box is drawn around the entry.
#[component]
fn MarkEntry(
    page: String,
    alt: String,
    /// The part of the record this is about.
    n: usize,
    parts: RwSignal<Vec<(usize, Part)>>,
    marking: RwSignal<Option<usize>>,
    drawn: RwSignal<Option<Region>>,
) -> impl IntoView {
    let state = expect_context::<State>();
    let finish = move |region: Option<Region>| {
        state.typed.set(true);
        marking.set(None);
        parts.update(|all| {
            for (_, part) in all.iter_mut().filter(|(m, _)| *m == n) {
                part.region = region;
            }
        });
    };
    let open = move || {
        let region = drawn.get()?;
        Some(view! { <span class="mark-box open" style=place_of(region) /> })
    };
    view! {
        <p class="hint">{word::mark_entry_help()}</p>
        <Drawing drawn>
            <Picture src=page alt />
            {open}
        </Drawing>
        <div class="form-end">
            <button
                class="plain-button"
                type="button"
                disabled=move || drawn.with(Option::is_none)
                on:click=move |_| finish(drawn.get_untracked())
            >
                {word::mark_done()}
            </button>
            <button class="quiet-button" type="button" on:click=move |_| finish(None)>
                {word::show_all_of_it()}
            </button>
        </div>
    }
}

#[component]
fn QualityOptions(value: RwSignal<Quality>) -> impl IntoView {
    let options = [Quality::Original, Quality::Secondary, Quality::Oral];
    let options = options.map(|q| (q, text::quality(q).to_owned()));
    view! { <Options legend=word::quality() options=options.to_vec() value /> }
}

/// Everybody a record names.
#[component]
fn People(rows: RwSignal<Vec<Row>>) -> impl IntoView {
    let state = expect_context::<State>();
    // What a row holds lives as long as the form, not as long as the click that adds it.
    let owner = Owner::current();
    let add = move |_| {
        let key = rows.with_untracked(|r| r.last().map_or(0, |r| r.key + 1));
        let new = || Row::new(key, Mention::default());
        let row = owner.as_ref().map_or_else(new, |owner| owner.with(new));
        rows.update(|r| r.push(row));
    };
    view! {
        <fieldset class="field named-rows">
            <legend>{word::named()}</legend>
            <small>{word::named_help()}</small>
            <For each=move || rows.get() key=|row| row.key let:row>
                <div class="named-row">
                    <Text label=word::name_written() value=row.name />
                    <Text label=word::role_written() value=row.role />
                    <Picker label=word::who_in_tree() value=row.person find=find_people new=text::new_person />
                    <Text label=word::detail_written() value=row.detail />
                    <button
                        class="quiet-button"
                        type="button"
                        aria-label=move || text::take_out(&row.name.get())
                        on:click=move |_| {
                            state.typed.set(true);
                            rows.update(|r| r.retain(|other| other.key != row.key));
                        }
                    >
                        {word::take_out()}
                    </button>
                </div>
            </For>
            <button class="quiet-button" type="button" on:click=add>{word::name_another()}</button>
        </fieldset>
    }
}

/// Where the entry can be seen: what is there already, and files that come in when the form is saved.
#[component]
fn Pictures(
    record: Option<Id>,
    parts: RwSignal<Vec<(usize, Part)>>,
    files: RwSignal<Vec<web_sys::File>, LocalStorage>,
) -> impl IntoView {
    let state = expect_context::<State>();
    let over = RwSignal::new(false);
    let marking = RwSignal::new(None::<usize>);
    let drawn = RwSignal::new(None::<Region>);
    let stored = record.and_then(|id| state.with_untracked(|p| p.record(id).cloned()));
    let take = move |list: Option<FileList>| {
        let Some(list) = list else {
            return;
        };
        state.typed.set(true);
        files.update(|files| files.extend((0..list.length()).filter_map(|n| list.get(n))));
    };
    let on_drop = move |e: DragEvent| {
        e.prevent_default();
        over.set(false);
        take(e.data_transfer().and_then(|d| d.files()));
    };
    let there = move || {
        parts
            .get()
            .into_iter()
            .map(|(n, part)| {
                let label = part.scan.map_or_else(
                    || {
                        let file = part
                            .file
                            .and_then(|id| state.with_untracked(|p| model::mention(p, id)));
                        file.map(|l| l.label).unwrap_or_default()
                    },
                    |scan| text::scans(&[[scan, scan]]),
                );
                let take_out = move |()| parts.update(|p| p.retain(|(m, _)| *m != n));
                let was = stored.as_ref().and_then(|r| r.parts.get(n)?.region);
                let page = stored.as_ref().and_then(|r| {
                    let page = state.with_untracked(|p| model::page_url(p, r.source, &part));
                    page.map(|url| model::sized(&url, 2000))
                });
                let entry = record.map(|id| {
                    let url = model::part_url(id, n, state.with_untracked(|p| p.revision(id)));
                    model::sized(&url, 1600)
                });
                let alt = label.clone();
                let picture = move || {
                    let (page, alt) = (page.clone(), alt.clone());
                    match page {
                        Some(page) if marking.get() == Some(n) => {
                            view! { <MarkEntry page alt n parts marking drawn /> }.into_any()
                        }
                        page => {
                            let can = page.is_some();
                            // The server only knows the part that was stored.
                            let shown = match (page, part.region) {
                                (Some(page), region) if region != was => {
                                    let open = region.map(|r| view! { <span class="mark-box" style=place_of(r) /> });
                                    view! { <div class="marked"><Picture src=page alt />{open}</div> }.into_any()
                                }
                                _ => entry.clone().map(|src| view! { <Picture src alt /> }).into_any(),
                            };
                            let mark = move |_| {
                                drawn.set(part.region);
                                marking.set(Some(n));
                            };
                            let button = can.then(|| view! {
                                <button class="quiet-button" type="button" on:click=mark>{word::mark_entry()}</button>
                            });
                            view! { {shown}{button} }.into_any()
                        }
                    }
                };
                view! { <li>{picture}<Chip label drop=take_out /></li> }
            })
            .collect_view()
    };
    let coming = move || {
        files
            .get()
            .into_iter()
            .enumerate()
            .map(|(n, file)| {
                let take_out = move |()| {
                    files.update(|f| {
                        f.remove(n);
                    });
                };
                view! { <li><Chip label=file.name() drop=take_out /></li> }
            })
            .collect_view()
    };
    view! {
        <div class="field">
            <span>{word::entry_picture()}</span>
            <ul class="entry-pictures">{there}{coming}</ul>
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
                    accept="image/jpeg,image/png,image/webp,application/pdf"
                    on:change=move |e| {
                        let input: HtmlInputElement = event_target(&e);
                        take(input.files());
                        input.set_value("");
                    }
                />
                <span>{word::add_picture()}</span>
            </label>
            <small>{word::picture_stays()}</small>
        </div>
    }
}

/// Decides, place by place, between the text of a record and what a second reader read.
#[component]
pub fn SettleForm(record: Id, reading: usize) -> impl IntoView {
    let state = expect_context::<State>();
    let form = Form::new(state);
    let base = form.base();
    // The view offers this only for a reading that is there.
    let Some(before) = base.record(record).cloned() else {
        return ().into_any();
    };
    let second = before.readings.get(reading).map(|r| r.text.clone());
    let second = second.unwrap_or_default();
    let places = compare(&before.transcription, &second);
    let choices: Vec<_> = places.iter().map(|_| RwSignal::new(None::<bool>)).collect();
    let choices = StoredValue::new(choices);
    let all = move |theirs| {
        state.typed.set(true);
        choices.with_value(|all| all.iter().for_each(|c| c.set(Some(theirs))));
    };
    let first = before.transcription.clone();
    let preview = move || {
        let theirs = choices.with_value(|all| {
            let each = all.iter().map(|c| c.get().unwrap_or_default());
            each.collect::<Vec<_>>()
        });
        decide(&first, &second, &theirs)
    };
    let many = places.len() > 2;
    let language = Some(before.language.clone()).filter(|l| !l.is_empty());
    let reason = text::settled(&before.title);
    let save = move |()| {
        let theirs: Option<Vec<bool>> =
            choices.with_value(|all| all.iter().map(|c| c.get_untracked()).collect());
        let Some(theirs) = theirs else {
            return form.refuse(word::decide_all());
        };
        let op = edit::settle(record, &before, reading, &theirs);
        form.save(op.into_iter().collect(), reason.clone(), |_| ());
    };
    view! {
        <Frame form title=word::which_is_right().to_owned() save>
            {many.then(|| view! {
                <div class="form-end">
                    <button class="plain-button" type="button" on:click=move |_| all(false)>{word::keep_all()}</button>
                    <button class="plain-button" type="button" on:click=move |_| all(true)>{word::take_all()}</button>
                </div>
            })}
            {places.into_iter().zip(choices.get_value()).map(|(place, value)| {
                let [keep, take] = text::readings(&place);
                let options = vec![(Some(false), keep), (Some(true), take)];
                view! { <Options legend=text::after_word(&place.after) options value /> }
            }).collect_view()}
            <div class="passage original">
                <h4>{word::will_read()}</h4>
                <p lang=language aria-live="polite">{preview}</p>
            </div>
            <button class="quiet-button" type="button" on:click=move |_| state.open_form(record, What::Entry)>
                {word::write_it()}
            </button>
        </Frame>
    }
    .into_any()
}

/// Corrects what is known about a source.
#[component]
pub fn SourceForm(id: Id) -> impl IntoView {
    let form = Form::new(expect_context::<State>());
    let base = form.base();
    let before = base.source(id).cloned().unwrap_or_default();
    let title = RwSignal::new(before.title.clone());
    let archive = RwSignal::new(before.repository.clone());
    let shelf_mark = RwSignal::new(before.call_number.clone());
    let url = RwSignal::new(before.url.clone());
    let quality = RwSignal::new(before.quality);
    let date = RwSignal::new(before.date.map(text::date).unwrap_or_default());
    let places = RwSignal::new(before.places.clone());
    let rights = RwSignal::new(before.rights.clone());
    let note = RwSignal::new(before.note.clone());
    let heading = text::edit(&before.title);
    let unused = base.referrers(id).next().is_none();
    let removed = text::removed_fact(&before.title);
    let remove = move |()| form.save(vec![edit::delete(id)], removed.clone(), |_| ());
    let remove = unused.then(|| (word::remove(), Callback::new(remove)));
    let save = move |()| {
        let trimmed = |s: RwSignal<String>| s.get_untracked().trim().to_owned();
        let Ok(date) = date_of(date) else {
            return form.refuse(word::date_unreadable());
        };
        let after = Source {
            title: trimmed(title),
            repository: trimmed(archive),
            call_number: trimmed(shelf_mark),
            url: trimmed(url),
            quality: quality.get_untracked(),
            date,
            places: places.get_untracked(),
            rights: trimmed(rights),
            note: trimmed(note),
            ..before.clone()
        };
        if after.title.is_empty() {
            return form.refuse(word::needs_title());
        }
        let reason = text::corrected(&after.title);
        let json = |s: Source| Entity::Source(s).to_json();
        let op = edit::update(id, &json(before.clone()), &json(after));
        form.save(op.into_iter().collect(), reason, |_| ());
    };
    view! {
        <Frame form title=heading save remove>
            <Text label=word::title() value=title />
            <div class="side-by-side">
                <Text label=word::archive() value=archive />
                <Text label=word::shelf_mark() value=shelf_mark />
            </div>
            <QualityOptions value=quality />
            <DateText label=word::years_covered() value=date example=word::years_example() />
            <Several label=word::places_covered() value=places find=find_places />
            <Text label=word::address() value=url />
            <Text label=word::who_may_use() value=rights />
            <Text label=word::note() value=note rows=3 />
        </Frame>
    }
}
