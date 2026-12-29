//! Forms in the panel of a person: who they are, facts, relatives, and that two entries are one person.

use leptos::prelude::*;
use pramen_core::{
    Entity, Id, Op,
    model::{Claim, ClaimKind, NameType, Parentage, Person, Sex},
};
use serde_json::json;

use crate::{
    app::State,
    edit::{self, Kin, Pick, Role},
    form::{
        Basis, BasisFields, Checks, DateText, Form, Frame, Options, ParentageOptions, Picker,
        Select, SexOptions, Text, date_of,
    },
    icon::{Icon, icon},
    model::{self, find_people, find_places},
    text, word,
};

/// The one form that is open, and on whose panel.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Open {
    pub on: Id,
    pub what: What,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum What {
    /// The entry itself: name and note, or title and date.
    Entry,
    /// A record that somebody types in, for this fact if it is known already.
    NewRecord(Option<Id>),
    Fact(Id),
    NewFact,
    Relative(Role),
    /// Joining two entries for one person.
    Same,
    /// Deleting a person.
    Delete,
    /// Deciding between the text of a record and its second reading with this number.
    Settle(usize),
    /// Asking about this person.
    NewQuestion,
    /// Answering a question.
    Answer,
    /// Marking who is on a picture.
    Marks,
}

/// Shows `form` in place of `view` while it is open.
pub fn or_form(
    state: State,
    on: Id,
    what: What,
    view: impl Fn() -> AnyView + Send + 'static,
    form: impl Fn() -> AnyView + Send + 'static,
) -> impl IntoView {
    let open = Memo::new(move |_| state.open.get() == Some(Open { on, what }));
    move || if open.get() { form() } else { view() }
}

/// Opens a form. Gone while one is open, so there is one thing to do at a time.
#[component]
pub fn EditButton(
    on: Id,
    what: What,
    label: String,
    /// With a word beside the pencil, for a row of buttons.
    #[prop(optional)]
    worded: bool,
) -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <button
            class=if worded { "plain-button" } else { "edit" }
            hidden=move || state.is_closed()
            title=label.clone()
            aria-label=label
            on:click=move |_| state.open_form(on, what)
        >
            {icon(Icon::Pencil)}
            {worded.then(word::edit)}
        </button>
    }
}

/// Like [`EditButton`] with its words in sight.
#[component]
pub fn AddButton(on: Id, what: What, #[prop(into)] label: String) -> impl IntoView {
    let state = expect_context::<State>();
    view! {
        <button
            class="quiet-button"
            hidden=move || state.is_closed()
            on:click=move |_| state.open_form(on, what)
        >
            {icon(Icon::Plus)}
            {label}
        </button>
    }
}

fn name_of(form: Form, id: Id) -> String {
    model::person_name(&form.base(), id)
}

#[component]
pub fn PersonForm(id: Id) -> impl IntoView {
    let form = Form::new(expect_context::<State>());
    let before = form.base().person(id).cloned().unwrap_or_default();
    let name = RwSignal::new(before.name.clone());
    let given = RwSignal::new(before.given.clone());
    let surname = RwSignal::new(before.surname.clone());
    let sex = RwSignal::new(before.sex);
    let living = RwSignal::new(before.living);
    let note = RwSignal::new(before.note.clone());
    // Two more fields for a name are only worth it where they would contradict it.
    let in_parts = !(before.given.is_empty() && before.surname.is_empty());
    let more = before.living.is_some() || !before.note.is_empty();
    let title = text::edit(&before.name);
    let save = move |()| {
        let trimmed = |s: RwSignal<String>| s.get_untracked().trim().to_owned();
        let after = Person {
            name: trimmed(name),
            given: trimmed(given),
            surname: trimmed(surname),
            sex: sex.get_untracked(),
            living: living.get_untracked(),
            note: trimmed(note),
            ..before.clone()
        };
        if after.name.is_empty() {
            return form.refuse(word::needs_name());
        }
        let reason = text::corrected(&after.name);
        let json = |person: &Person| Entity::Person(person.clone()).to_json();
        let op = edit::update(id, &json(&before), &json(&after));
        form.save(op.into_iter().collect(), reason, |_| ());
    };
    let options = [None, Some(true), Some(false)].map(|l| (l, text::living(l).to_owned()));
    view! {
        <Frame form title save heading=false>
            <Text label=word::name() value=name heading=true />
            {in_parts.then(|| view! {
                <div class="side-by-side">
                    <Text label=word::given() value=given />
                    <Text label=word::surname() value=surname />
                </div>
            })}
            <SexOptions value=sex />
            <details class="more" open=more>
                <summary>{word::living_and_note()}</summary>
                <Options legend=word::living() options=options.to_vec() value=living />
                <Text label=word::note() value=note rows=3 />
            </details>
        </Frame>
    }
}

/// Facts a person can add; links between people have a form of their own.
const FACTS: [ClaimKind; 12] = [
    ClaimKind::Birth,
    ClaimKind::Baptism,
    ClaimKind::Marriage,
    ClaimKind::Divorce,
    ClaimKind::Residence,
    ClaimKind::Occupation,
    ClaimKind::Military,
    ClaimKind::Death,
    ClaimKind::Burial,
    ClaimKind::Origin,
    ClaimKind::Name,
    ClaimKind::Event,
];

const NAME_TYPES: [NameType; 7] = [
    NameType::Birth,
    NameType::Married,
    NameType::Farm,
    NameType::Religious,
    NameType::Changed,
    NameType::Nickname,
    NameType::Script,
];

/// A new fact about `person`, or a claim to correct.
#[component]
#[allow(clippy::too_many_lines)] // one form, read from top to bottom
pub fn FactForm(person: Id, #[prop(optional)] claim: Option<Id>) -> impl IntoView {
    let form = Form::new(expect_context::<State>());
    let base = form.base();
    let before = claim.and_then(|id| Some((id, base.claim(id)?.clone())));
    let known = before.as_ref().map(|(_, c)| c.clone());
    // What is missing is the likeliest thing to be added.
    let first = FACTS
        .into_iter()
        .find(|kind| {
            matches!(kind, ClaimKind::Birth | ClaimKind::Death)
                && base.best(person, *kind).is_none()
        })
        .unwrap_or(ClaimKind::Residence);
    let kind = RwSignal::new(known.as_ref().map_or(first, |c| c.kind));
    let field = |get: fn(&Claim) -> &str| {
        RwSignal::new(known.as_ref().map(get).unwrap_or_default().to_owned())
    };
    let value = field(|c| &c.value);
    let house = field(|c| &c.house);
    let date = known.as_ref().and_then(|c| c.date).map(text::date);
    let date = RwSignal::new(date.unwrap_or_default());
    let place = RwSignal::new(known.as_ref().and_then(|c| c.place).map(Pick::Known));
    let name_type = RwSignal::new(known.as_ref().and_then(|c| c.name_type));
    let parentage = RwSignal::new(known.as_ref().map_or(Parentage::Birth, |c| c.parentage));
    let basis = known.as_ref().map_or_else(BasisFields::from_memory, |c| {
        BasisFields::new(c.certainty, c.records.clone(), c.note.clone())
    });
    let partners = base.partners(person);
    let only = partners.first().filter(|_| partners.len() == 1);
    let other = RwSignal::new(only.copied().map(Pick::Known));
    let name = name_of(form, person);
    let title = match &before {
        Some((_, c)) => text::fact_of(c.kind, &name),
        None => word::add_fact().to_owned(),
    };
    let is_link = known.as_ref().is_some_and(|c| c.kind.is_link());
    let kinds = FACTS.into_iter();
    let kinds = kinds.filter(|kind| known.is_none() || !kind.is_link());
    let kinds = kinds.map(|k| (k, text::claim(k).to_owned())).collect();
    let name_types: Vec<_> = std::iter::once((None, word::not_known().to_owned()))
        .chain(NAME_TYPES.map(|t| (Some(t), text::name_type(t).to_owned())))
        .collect();

    let edited = before.clone();
    let of = name.clone();
    let save = move |()| {
        let kind = kind.get_untracked();
        let Ok(date) = date_of(date) else {
            return form.refuse(word::date_unreadable());
        };
        let basis = match basis.get() {
            Ok(basis) => basis,
            Err(why) => return form.refuse(why),
        };
        let value = value.get_untracked().trim().to_owned();
        if value.is_empty() && matches!(kind, ClaimKind::Name | ClaimKind::Event) {
            return form.refuse(word::needs_value());
        }
        let other = match (&edited, other.get_untracked()) {
            (Some((_, c)), _) => c.other,
            (None, _) if !kind.is_link() => None,
            (None, Some(Pick::Known(id))) => Some(id),
            _ => return form.refuse(word::needs_partner()),
        };
        let claim = Claim {
            person: edited.as_ref().map_or(person, |(_, c)| c.person),
            kind,
            other,
            value,
            date,
            place: None,
            house: house.get_untracked().trim().to_owned(),
            parentage: parentage.get_untracked(),
            name_type: name_type
                .get_untracked()
                .filter(|_| kind == ClaimKind::Name),
            certainty: basis.certainty,
            records: basis.records,
            note: basis.note,
            visible_to: edited.as_ref().and_then(|(_, c)| c.visible_to.clone()),
        };
        let before = edited.as_ref().map(|(id, c)| (*id, c));
        let what = text::fact_of(kind, &of);
        let reason = if before.is_some() {
            text::corrected(&what)
        } else {
            text::added(&what)
        };
        let place = place.get_untracked();
        form.save(edit::claim(before, claim, place.as_ref()), reason, |_| ());
    };
    let remove = before.map(|(id, c)| {
        let reason = text::removed_fact(&text::fact_of(c.kind, &name));
        let remove = move |()| form.save(vec![edit::delete(id)], reason.clone(), |_| ());
        (word::remove(), Callback::new(remove))
    });
    let is = move |wanted: ClaimKind| kind.get() == wanted;
    // Links without a day or place of their own.
    let undated = move || matches!(kind.get(), ClaimKind::Parent | ClaimKind::Partner);
    view! {
        <Frame form title save remove=remove heading=is_link>
            {(!is_link).then(|| view! {
                <Select label=word::what() options=kinds value=kind heading=true later=claim.is_some() />
            })}
            <Show when=move || claim.is_none() && kind.get().is_link()>
                <Picker label=word::with() value=other find=find_people />
            </Show>
            {move || text::value_label(kind.get(), value.with_untracked(|v| !v.is_empty())).map(|label| view! {
                <Text label value />
            })}
            <Show when=move || is(ClaimKind::Name)>
                <Select label=word::name_kind() options=name_types.clone() value=name_type />
            </Show>
            <Show when=move || is(ClaimKind::Parent)>
                <ParentageOptions value=parentage />
            </Show>
            <Show when=move || !undated()>
                <div class="when-where">
                    <DateText label=word::date() value=date />
                    <Picker label=word::place() value=place find=find_places new=text::new_place unique=true />
                    <Text label=word::house() value=house />
                </div>
            </Show>
            <Basis fields=basis refutable=claim.is_some() />
        </Frame>
    }
}

/// Adds somebody who is related to `person`.
#[component]
#[allow(clippy::too_many_lines)] // one form, read from top to bottom
pub fn RelativeForm(person: Id, role: Role) -> impl IntoView {
    let form = Form::new(expect_context::<State>());
    let base = form.base();
    let who = RwSignal::new(None::<Pick>);
    let sex = RwSignal::new(role.sex().unwrap_or(Sex::Unknown));
    let born = RwSignal::new(String::new());
    let born_in = RwSignal::new(None::<Pick>);
    let died = RwSignal::new(String::new());
    let parentage = RwSignal::new(Parentage::Birth);
    let married = RwSignal::new(true);
    let wedding = RwSignal::new(String::new());
    let basis = BasisFields::from_memory();
    let name = name_of(form, person);

    // The other parent of a child, or the parents a sibling shares.
    let named = |ids: &mut dyn Iterator<Item = Id>| -> Vec<(Id, String)> {
        ids.map(|id| (id, model::person_name(&base, id))).collect()
    };
    let parents = base.birth_parents(person);
    let around = match role {
        Role::Child => named(&mut base.partners(person).into_iter()),
        Role::Sibling => named(&mut parents.iter().map(|(id, _, _)| *id)),
        _ => Vec::new(),
    };
    let with = RwSignal::new(match role {
        Role::Child if around.len() != 1 => Vec::new(),
        _ => around.iter().map(|(id, _)| *id).collect::<Vec<_>>(),
    });
    let there = parents
        .iter()
        .filter(|(id, _, _)| role.sex().is_some() && base.person(*id).map(|p| p.sex) == role.sex())
        .map(|(id, _, _)| text::already_parent(&model::person_name(&base, *id), role))
        .next();
    if role == Role::Sibling && parents.is_empty() {
        return no_parents(form.state(), person, &name).into_any();
    }

    let of = name.clone();
    let save = move |()| {
        let Some(who) = who.get_untracked() else {
            return form.refuse(word::needs_name());
        };
        let (Ok(born), Ok(died), Ok(wedding)) = (date_of(born), date_of(died), date_of(wedding))
        else {
            return form.refuse(word::date_unreadable());
        };
        let basis = match basis.get() {
            Ok(basis) => basis,
            Err(why) => return form.refuse(why),
        };
        let with = with.get_untracked();
        if role == Role::Sibling && with.is_empty() {
            return form.refuse(word::needs_shared_parent());
        }
        let added = match &who {
            Pick::Known(id) => name_of(form, *id),
            Pick::New(name) => name.trim().to_owned(),
        };
        let kin = Kin {
            who,
            sex: sex.get_untracked(),
            born,
            born_in: born_in.get_untracked(),
            died,
            parentage: parentage.get_untracked(),
            with,
            married: married.get_untracked(),
            wedding,
            basis,
        };
        let reason = text::added_relative(&added, role, &of);
        form.save(edit::relative(&json!(person), role, &kin), reason, |_| ());
    };
    let is_new = move || matches!(who.get(), Some(Pick::New(_)));
    let by_parents = matches!(role, Role::Father | Role::Mother | Role::Child);
    let married_options = [true, false].map(|m| (m, text::married(m).to_owned()));
    view! {
        <Frame form title=text::add_relative(role, &name) action=word::add() save>
            {there.map(|there| view! { <p class="hint">{there}</p> })}
            <Picker label=word::name() value=who find=find_people new=text::new_person />
            <Show when=move || is_new() && role.sex().is_none()>
                <SexOptions value=sex />
            </Show>
            <Show when=is_new>
                <div class="side-by-side">
                    <DateText label=word::born() value=born />
                    <Picker label=word::born_in() value=born_in find=find_places new=text::new_place unique=true />
                    <DateText label=word::died() value=died />
                </div>
            </Show>
            {(!around.is_empty()).then(|| view! {
                <Checks
                    legend=if role == Role::Child { word::other_parent() } else { word::shared_parents() }
                    options=around
                    value=with
                    toggle=move |id| with.update(|w| toggle(w, id, role))
                />
            })}
            {(role == Role::Partner).then(|| view! {
                <Options legend=word::together() options=married_options.to_vec() value=married />
                <Show when=move || married.get()>
                    <DateText label=word::wedding() value=wedding />
                </Show>
            })}
            {by_parents.then(|| view! { <ParentageOptions value=parentage /> })}
            <Basis fields=basis />
        </Frame>
    }
    .into_any()
}

/// A child has one other parent; a sibling may share both.
fn toggle(chosen: &mut Vec<Id>, id: Id, role: Role) {
    let was = chosen.contains(&id);
    chosen.retain(|c| *c != id && role == Role::Sibling);
    if !was {
        chosen.push(id);
    }
}

/// Siblings are people with a parent in common, so without one there is nothing to say.
fn no_parents(state: State, person: Id, name: &str) -> impl IntoView + use<> {
    view! {
        <div class="form">
            <p>{text::sibling_needs_parent(name)}</p>
            <div class="form-end">
                {[Role::Father, Role::Mother].map(|role| view! {
                    <button class="plain-button" on:click=move |_| state.open_form(person, What::Relative(role))>{text::add_role(role)}</button>
                }).collect_view()}
                <button class="plain-button" on:click=move |_| state.close_form()>{word::cancel()}</button>
            </div>
        </div>
    }
}

/// Deletes somebody who was entered by mistake, after saying what goes with them.
#[component]
pub fn DeleteForm(person: Id) -> impl IntoView {
    let state = expect_context::<State>();
    let form = Form::new(state);
    let base = form.base();
    let name = name_of(form, person);
    let names = |ids: &[Id]| {
        let names = ids.iter().map(|id| {
            let link = model::mention(&base, *id);
            link.map(|l| l.label).unwrap_or_default()
        });
        names.collect::<Vec<_>>().join(", ")
    };
    let obstacle = |why: String| {
        view! {
            <div class="form">
                <p>{why}</p>
                <div class="form-end">
                    <button class="plain-button" on:click=move |_| state.close_form()>{word::cancel()}</button>
                </div>
            </div>
        }
        .into_any()
    };
    if base.root == Some(person) {
        return obstacle(text::starts_the_tree(&name));
    }
    let removal = match edit::removal(&base, person) {
        Ok(removal) => removal,
        Err(stories) => return obstacle(text::named_in_stories(&name, &names(&stories))),
    };
    let going = text::goes_too(removal.facts, &names(&removal.relatives));
    let kept = (removal.kept > 0).then(|| text::stays(removal.kept));
    let reason = text::deleted(&name);
    let save = move |()| {
        form.save(removal.ops.clone(), reason.clone(), move |_| {
            state.close_panel();
        });
    };
    view! {
        <Frame form title=text::delete_person(&name) action=word::delete() save>
            <p>{going}</p>
            {kept.map(|kept| view! { <p>{kept}</p> })}
            <p>{word::delete_help()}</p>
            <p class="hint">{word::erase_help()}</p>
        </Frame>
    }
    .into_any()
}

/// Two entries turned out to be one person: the other one disappears into this one.
#[component]
pub fn SameForm(person: Id) -> impl IntoView {
    let state = expect_context::<State>();
    let form = Form::new(state);
    let name = name_of(form, person);
    let other = RwSignal::new(None::<Pick>);
    let of = name.clone();
    let save = move |()| match other.get_untracked() {
        Some(Pick::Known(id)) if id == person => form.refuse(word::same_entry()),
        Some(Pick::Known(id)) => {
            let related = |c: &Claim| {
                c.other.is_some_and(|other| {
                    [c.person, other] == [id, person] || [c.person, other] == [person, id]
                })
            };
            if form.base().claims().any(|(_, c)| related(c)) {
                return form.refuse(word::related());
            }
            let op = Op::Merge {
                id: id.to_string(),
                into: person.to_string(),
                rev: None,
            };
            form.save(vec![op], text::joined(&name_of(form, id), &of), |_| ());
        }
        _ => form.refuse(word::choose_person()),
    };
    let told = move || {
        let Some(Pick::Known(id)) = other.get() else {
            return ().into_any();
        };
        let facts = state.with(|p| {
            let count = |id| p.claims_about(id).len();
            let one = |id| {
                (
                    model::person_name(p, id),
                    text::lifespan(p.born(id), p.died(id)),
                    count(id),
                )
            };
            Some((one(id), one(person)))
        });
        facts
            .map(|(from, into)| {
                view! {
                    <div class="hint">
                        <p>{text::same_person(&from, &into)}</p>
                    </div>
                }
            })
            .into_any()
    };
    view! {
        <Frame form title=text::same_as(&name) action=word::join() save>
            <Picker label=word::other_entry() value=other find=find_people />
            {told}
        </Frame>
    }
}
