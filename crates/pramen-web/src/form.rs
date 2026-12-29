//! Parts of forms: fields that explain themselves, and saving that never loses what was typed.

use std::sync::{
    Arc,
    atomic::{AtomicUsize, Ordering},
};

use leptos::{either::Either, html, prelude::*, task::spawn_local};
use pramen_core::{
    Id, Op, Project,
    model::{Certainty, Parentage, Sex},
    name::fold,
};
use web_sys::KeyboardEvent;

use crate::{
    api::{self, Applied, Failure},
    app::State,
    dates,
    edit::{self, Pick},
    icon::{Icon, icon},
    model::{self, Choice},
    record::Badge,
    text, word,
};

/// One open form: the project as it was when the form opened, and how saving goes.
#[derive(Debug, Clone, Copy)]
pub struct Form {
    state: StoredValue<State>,
    base: RwSignal<Arc<Project>>,
    busy: RwSignal<bool>,
    problem: RwSignal<Option<Problem>>,
}

#[derive(Debug, Clone, PartialEq)]
enum Problem {
    Refused(String),
    /// Somebody changed the same thing in the meantime; the change set that did.
    Conflict(u32),
}

impl Form {
    pub fn new(state: State) -> Self {
        Self::on(state, state.project.get_untracked().unwrap_or_default())
    }

    /// A form that goes on with what was begun when the project was as in `base`.
    pub fn on(state: State, base: Arc<Project>) -> Self {
        Self {
            state: StoredValue::new(state),
            base: RwSignal::new(base),
            busy: RwSignal::new(false),
            problem: RwSignal::new(None),
        }
    }

    pub fn state(self) -> State {
        self.state.get_value()
    }

    /// The project as it was when the form opened.
    pub fn base(self) -> Arc<Project> {
        self.base.get_untracked()
    }

    pub fn refuse(self, why: &str) {
        self.problem.set(Some(Problem::Refused(why.to_owned())));
    }

    /// Stores `ops`, offers to take them back, and closes the form. Whatever goes wrong, it stays open.
    pub fn save(self, ops: Vec<Op>, reason: String, then: impl FnOnce(Applied) + 'static) {
        self.save_with(Vec::new(), move |_| ops, reason, then);
    }

    /// Like [`Self::save`] for operations about `files`, given with their titles, that come in first.
    pub fn save_with(
        self,
        files: Vec<(web_sys::File, String)>,
        ops: impl FnOnce(&[Id]) -> Vec<Op> + 'static,
        reason: String,
        then: impl FnOnce(Applied) + 'static,
    ) {
        if self.busy.get_untracked() {
            return;
        }
        let (state, base) = (self.state(), self.base());
        let open = state.open.get_untracked();
        self.busy.set(true);
        self.problem.set(None);
        spawn_local(async move {
            let mut numbers = Vec::new();
            let result = store(&files, ops, &reason, &base, &mut numbers).await;
            // The form may be gone by now.
            let _ = self.busy.try_set(false);
            let failure = match result {
                Ok(applied) => {
                    // Somebody may type in another form by now.
                    let still_here = state.open.get_untracked() == open;
                    if still_here {
                        state.close_form();
                    } else {
                        let on = open.map(|open| open.on);
                        state.draft.update(|d| {
                            d.take_if(|d| Some(d.on) == on);
                        });
                    }
                    if !numbers.is_empty() {
                        state.saved(reason, numbers);
                    }
                    if let Some(applied) = applied.filter(|_| still_here) {
                        then(applied);
                    }
                    return;
                }
                Err(failure) => failure,
            };
            // Without the rest nobody would find these files again.
            for number in numbers.into_iter().rev() {
                let _ = api::undo(number).await;
            }
            let _ = self.problem.try_set(Some(match failure {
                Failure::Conflict { by, .. } => Problem::Conflict(by),
                failure => Problem::Refused(failure.to_string()),
            }));
        });
    }

    /// From now on, what is stored counts as seen.
    fn accept_present(self) {
        if let Some(now) = self.state().project.get_untracked() {
            self.base.set(now);
        }
        self.problem.set(None);
    }
}

/// Stores files, then the operations made from their ids. `numbers` gets every change set, also if a later
/// step fails.
async fn store(
    files: &[(web_sys::File, String)],
    ops: impl FnOnce(&[Id]) -> Vec<Op>,
    reason: &str,
    base: &Project,
    numbers: &mut Vec<u32>,
) -> Result<Option<Applied>, Failure> {
    let mut ids = Vec::new();
    for (file, title) in files {
        let stored = api::upload(file, title, None, None).await;
        let stored = stored.map_err(|failure| match failure {
            Failure::Refused(why) => Failure::Refused(format!("{}: {why}", file.name())),
            failure => failure,
        })?;
        numbers.extend(stored.number);
        ids.push(stored.id);
    }
    let ops = ops(&ids);
    if ops.is_empty() {
        return Ok(None);
    }
    let seen = edit::touched(&ops).into_iter();
    let seen = seen.map(|id| (id, base.revision(id))).collect();
    let applied = api::apply(&ops, reason, &seen).await?;
    numbers.extend(applied.number);
    Ok(Some(applied))
}

/// The frame of a form: Enter saves, Escape leaves it unless something was typed.
#[component]
pub fn Frame(
    form: Form,
    title: String,
    #[prop(into, default = word::save().to_owned())] action: String,
    #[prop(into)] save: Callback<()>,
    /// Without it there is nothing to go back to.
    #[prop(default = true)]
    cancel: bool,
    /// Whether the title is in sight. It is always read aloud.
    #[prop(default = true)]
    heading: bool,
    /// Deletes what is edited.
    #[prop(default = None)]
    remove: Option<(&'static str, Callback<()>)>,
    children: Children,
) -> impl IntoView {
    let state = form.state();
    let element = NodeRef::<html::Form>::new();
    // The first field takes the focus, without the page jumping.
    Effect::new(move |_| {
        if let Some(form) = element.get() {
            focus_first(&form);
        }
    });
    let on_key = move |e: KeyboardEvent| {
        if e.key() == "Escape" && !e.default_prevented() {
            e.prevent_default();
            if !state.typed.get_untracked() {
                state.close_form();
            }
        }
    };
    let submit = move || {
        // What was typed to find something and not chosen would be lost without a word.
        let form_element = element.get_untracked();
        let unchosen = form_element.and_then(|f| f.query_selector("[data-unchosen]").ok()?);
        if unchosen.is_some() {
            return form.refuse(word::choose_or_clear());
        }
        save.run(());
    };
    let label = title.clone();
    view! {
        <form
            class="form"
            node_ref=element
            aria-label=label
            novalidate
            on:submit=move |e| { e.prevent_default(); submit(); }
            on:input=move |_| state.typed.set(true)
            on:keydown=on_key
        >
            {heading.then(|| view! { <h3>{title}</h3> })}
            {children()}
            {move || form.problem.get().map(|problem| match problem {
                Problem::Refused(why) => Either::Left(view! { <p class="problem" role="alert">{why}</p> }),
                Problem::Conflict(by) => Either::Right(conflict(form, by, save)),
            })}
            <div class="form-end">
                <button class="main-button" type="submit" disabled=form.busy>{action}</button>
                {cancel.then(|| view! {
                    <button class="plain-button" type="button" on:click=move |_| state.close_form()>{word::cancel()}</button>
                })}
                {remove.map(|(label, remove)| view! {
                    <button class="quiet-button remove" type="button" disabled=form.busy on:click=move |_| remove.run(())>
                        {icon(Icon::Bin)}
                        {label}
                    </button>
                })}
            </div>
        </form>
    }
}

fn focus_first(form: &web_sys::HtmlFormElement) {
    use leptos::wasm_bindgen::JsCast;
    let first = form.query_selector(
        "input:not([type=radio]), textarea, select:not([data-later]), input:checked",
    );
    if let Some(field) = first
        .ok()
        .flatten()
        .and_then(|el| el.dyn_into::<web_sys::HtmlElement>().ok())
    {
        let _ = field.focus();
    } else {
        // Nothing to fill in, but the keyboard should go on from here.
        form.set_tab_index(-1);
        let _ = form.focus();
    }
}

fn conflict(form: Form, by: u32, save: Callback<()>) -> impl IntoView {
    let state = form.state();
    let told = move || {
        state.changes.with(|changes| {
            changes.iter().find(|c| c.number == by).map_or_else(
                || word::conflict().to_owned(),
                |c| text::conflict(&text::actor(&c.actor), &c.reason),
            )
        })
    };
    view! {
        <div class="problem" role="alert">
            <p>{told}</p>
            <p>{word::conflict_help()}</p>
            <p class="form-end">
                <button class="plain-button" type="button" on:click=move |_| { form.accept_present(); save.run(()); }>
                    {word::keep_mine()}
                </button>
                <button class="plain-button" type="button" on:click=move |_| state.close_form()>{word::take_theirs()}</button>
            </p>
        </div>
    }
}

/// A line of text; several with `rows`.
#[component]
pub fn Text(
    label: &'static str,
    value: RwSignal<String>,
    #[prop(optional)] help: &'static str,
    #[prop(optional)] rows: u32,
    /// Stands for the title of the form.
    #[prop(optional)]
    heading: bool,
) -> impl IntoView {
    view! {
        <label class="field" class:heading=heading>
            <span class:hidden=heading>{label}</span>
            {if rows == 0 {
                view! { <input type="text" autocomplete="off" bind:value=value /> }.into_any()
            } else {
                view! { <textarea rows=rows bind:value=value></textarea> }.into_any()
            }}
            {(!help.is_empty()).then(|| view! { <small>{help}</small> })}
        </label>
    }
}

/// A date in any usual form, answered at once with how it was understood.
#[component]
pub fn DateText(
    label: &'static str,
    value: RwSignal<String>,
    #[prop(default = word::date_example())] example: &'static str,
) -> impl IntoView {
    let read = Memo::new(move |_| value.with(|v| dates::read(v)));
    let empty = move || value.with(|v| v.trim().is_empty());
    // While somebody is still typing, half a date is no mistake.
    let left = RwSignal::new(false);
    view! {
        <label class="field date">
            <span>{label}</span>
            <input
                type="text"
                autocomplete="off"
                placeholder=example
                bind:value=value
                aria-invalid=move || (!empty() && read.get().is_none()).to_string()
                on:focus=move |_| left.set(false)
                on:blur=move |_| left.set(true)
            />
            <small aria-live="polite">
                {move || match (read.get(), empty()) {
                    // Only worth saying if it was written in another way.
                    (Some(date), _) => {
                        let understood = text::date(date);
                        let new = value.with(|v| *v.trim() != understood);
                        new.then(|| view! { <span class="understood">{understood}</span> }).into_any()
                    }
                    (None, true) => ().into_any(),
                    (None, false) => view! {
                        <span class:not-understood=left>{word::date_forms()}</span>
                    }.into_any(),
                }}
            </small>
        </label>
    }
}

/// The date in a field: `Err` if there is something that cannot be read.
pub fn date_of(value: RwSignal<String>) -> Result<Option<pramen_core::HistoricalDate>, ()> {
    value.with_untracked(|v| {
        if v.trim().is_empty() {
            return Ok(None);
        }
        dates::read(v).map(Some).ok_or(())
    })
}

pub fn next_id() -> usize {
    static LAST: AtomicUsize = AtomicUsize::new(0);
    LAST.fetch_add(1, Ordering::Relaxed)
}

/// One of many answers.
#[component]
pub fn Select<T: Clone + PartialEq + Send + Sync + 'static>(
    label: &'static str,
    options: Vec<(T, String)>,
    value: RwSignal<T>,
    /// Stands for the title of the form, without a label in sight.
    #[prop(optional)]
    heading: bool,
    /// Whether the keyboard starts elsewhere.
    #[prop(optional)]
    later: bool,
) -> impl IntoView {
    let now = value.get_untracked();
    let listed = options.iter().map(|(option, label)| {
        view! { <option selected=*option == now>{label.clone()}</option> }
    });
    let listed = listed.collect_view();
    let choose = move |e| {
        let select: web_sys::HtmlSelectElement = event_target(&e);
        let chosen = usize::try_from(select.selected_index()).ok();
        if let Some((option, _)) = chosen.and_then(|n| options.get(n)) {
            value.set(option.clone());
        }
    };
    view! {
        <label class="field" class:heading=heading>
            <span class:hidden=heading>{label}</span>
            <select data-later=later.then_some("") on:change=choose>{listed}</select>
        </label>
    }
}

/// Any of a few entities, all of them in sight.
#[component]
pub fn Checks(
    legend: &'static str,
    options: Vec<(Id, String)>,
    value: RwSignal<Vec<Id>>,
    #[prop(into)] toggle: Callback<Id>,
) -> impl IntoView {
    view! {
        <fieldset class="field options">
            <legend>{legend}</legend>
            <div>
                {options.into_iter().map(|(id, label)| view! {
                    <label>
                        <input
                            type="checkbox"
                            prop:checked=move || value.with(|v| v.contains(&id))
                            on:change=move |_| toggle.run(id)
                        />
                        <span>{label}</span>
                    </label>
                }).collect_view()}
            </div>
        </fieldset>
    }
}

/// One of a few answers, all of them in sight.
#[component]
pub fn Options<T: Copy + PartialEq + Send + Sync + 'static>(
    #[prop(into)] legend: String,
    options: Vec<(T, String)>,
    value: RwSignal<T>,
    /// Answers that cannot be chosen now.
    #[prop(into, default = Callback::new(|_| false))]
    disabled: Callback<T, bool>,
) -> impl IntoView {
    let name = format!("options-{}", next_id());
    view! {
        <fieldset class="field options">
            <legend>{legend}</legend>
            <div>
                {options.into_iter().map(|(option, label)| view! {
                    <label>
                        <input
                            type="radio"
                            name=name.clone()
                            prop:checked=move || value.get() == option
                            disabled=move || disabled.run(option)
                            on:change=move |_| value.set(option)
                        />
                        <span>{label}</span>
                    </label>
                }).collect_view()}
            </div>
        </fieldset>
    }
}

#[component]
pub fn SexOptions(value: RwSignal<Sex>) -> impl IntoView {
    let options = [Sex::Female, Sex::Male, Sex::Unknown];
    view! { <Options legend=word::sex() options=options.map(|s| (s, text::sex(s).to_owned())).to_vec() value /> }
}

#[component]
pub fn ParentageOptions(value: RwSignal<Parentage>) -> impl IntoView {
    let options = [
        Parentage::Birth,
        Parentage::Adoptive,
        Parentage::Step,
        Parentage::Foster,
    ];
    view! {
        <Options legend=word::parentage() options=options.map(|p| (p, text::parentage_option(p).to_owned())).to_vec() value />
    }
}

/// How sure something is, what it rests on and why; the same for every fact and link.
#[derive(Debug, Clone, Copy)]
pub struct BasisFields {
    pub certainty: RwSignal<Certainty>,
    pub records: RwSignal<Vec<Id>>,
    pub note: RwSignal<String>,
    /// Whether they are in sight. Mostly the line that sums them up is enough.
    open: RwSignal<bool>,
}

impl BasisFields {
    pub fn new(certainty: Certainty, records: Vec<Id>, note: String) -> Self {
        Self {
            certainty: RwSignal::new(certainty),
            records: RwSignal::new(records),
            note: RwSignal::new(note),
            open: RwSignal::new(false),
        }
    }

    /// What people who enter their own family start with.
    pub fn from_memory() -> Self {
        Self::new(
            Certainty::Probable,
            Vec::new(),
            word::from_memory().to_owned(),
        )
    }

    /// Fails if nothing says why.
    pub fn get(self) -> Result<edit::Basis, &'static str> {
        let basis = edit::Basis {
            certainty: self.certainty.get_untracked(),
            records: self.records.get_untracked(),
            note: self.note.get_untracked().trim().to_owned(),
        };
        if basis.records.is_empty() && basis.note.is_empty() {
            self.open.set(true);
            return Err(word::needs_reason());
        }
        Ok(basis)
    }
}

#[component]
pub fn Basis(
    fields: BasisFields,
    #[prop(optional)]
    /// Whether it can be marked as wrong; only what is stored already.
    refutable: bool,
) -> impl IntoView {
    let BasisFields {
        certainty,
        records,
        note,
        open,
    } = fields;
    // Without a record nothing is certain.
    Effect::new(move |_| {
        if records.with(Vec::is_empty) && certainty.get_untracked() == Certainty::Certain {
            certainty.set(Certainty::Probable);
        }
    });
    let options = [
        Certainty::Certain,
        Certainty::Probable,
        Certainty::Possible,
        Certainty::Refuted,
    ];
    let options = options
        .into_iter()
        .filter(|c| refutable || *c != Certainty::Refuted)
        .map(|c| (c, text::certainty(c).to_owned()))
        .collect();
    let bare = move |c| c == Certainty::Certain && records.with(Vec::is_empty);
    view! {
        <details
            class="basis"
            prop:open=open
            on:toggle=move |e| open.set(event_target::<web_sys::Element>(&e).has_attribute("open"))
        >
            <summary>
                {move || view! { <Badge certainty=certainty.get() /> }}
                <span class="why">
                    {move || text::rests_on(records.with(Vec::len), &note.get())}
                </span>
            </summary>
            <Options legend=word::how_sure() options value=certainty disabled=Callback::new(bare) />
            <p class="hint">
                {move || if records.with(Vec::is_empty) { word::certain_needs_record() } else { text::certainty_help(certainty.get()) }}
            </p>
            <Records label=word::add_record() value=records />
            <Text label=word::how_known() value=note rows=2 />
        </details>
    }
}

/// Records, as long as there are any to choose.
#[component]
pub fn Records(label: &'static str, value: RwSignal<Vec<Id>>) -> impl IntoView {
    let state = expect_context::<State>();
    let any = Memo::new(move |_| state.with(|p| p.records().next().is_some()));
    view! {
        <Show when=move || any.get()>
            <Several label value find=model::find_records />
        </Show>
    }
}

/// Entities as a list that can be added to.
#[component]
pub fn Several(
    label: &'static str,
    value: RwSignal<Vec<Id>>,
    find: fn(&Project, &str) -> Vec<Choice>,
) -> impl IntoView {
    let state = expect_context::<State>();
    let picked = RwSignal::new(None::<Pick>);
    Effect::new(move |_| {
        if let Some(Pick::Known(id)) = picked.get() {
            value.update(|v| {
                if !v.contains(&id) {
                    v.push(id);
                }
            });
            picked.set(None);
        }
    });
    view! {
        <div class="field">
            <Picker label value=picked find />
            <div class="chosen">
                {move || value.get().into_iter().map(|id| {
                    let label = state.with(|p| model::mention(p, id)).map(|l| l.label).unwrap_or_default();
                    view! { <Chip label drop=move |()| value.update(|v| v.retain(|r| *r != id)) /> }
                }).collect_view()}
            </div>
        </div>
    }
}

/// Something chosen that can be taken out again.
#[component]
pub fn Chip(label: String, #[prop(into)] drop: Callback<()>) -> impl IntoView {
    let state = expect_context::<State>();
    let take_out = text::take_out(&label);
    let take = move |_| {
        state.typed.set(true);
        drop.run(());
    };
    view! {
        <span class="chip">
            {label}
            <button type="button" aria-label=take_out.clone() title=take_out on:click=take>
                <svg viewBox="0 0 20 20" aria-hidden="true"><path d="M5 5l10 10M15 5L5 15" /></svg>
            </button>
        </span>
    }
}

/// Finds an entity while its name is typed, or takes the name for a new one.
#[component]
#[allow(clippy::too_many_lines)] // a field and its list, which make no sense apart
pub fn Picker(
    label: &'static str,
    value: RwSignal<Option<Pick>>,
    find: fn(&Project, &str) -> Vec<Choice>,
    /// Says that a new entry will be made from this name. Without it only known ones can be chosen.
    #[prop(optional)]
    new: Option<fn(&str) -> String>,
    /// Whether one name means one thing, so that writing it out is choosing it. People share names.
    #[prop(optional)]
    unique: bool,
) -> impl IntoView {
    let state = expect_context::<State>();
    let list = format!("choices-{}", next_id());
    let written = RwSignal::new(String::new());
    let open = RwSignal::new(false);
    let marked = RwSignal::new(None::<usize>);
    // The field shows what is chosen, also when it is chosen or cleared from outside.
    Effect::new(move |_| match value.get() {
        Some(Pick::Known(id)) => {
            let name = state.project.with_untracked(|p| {
                let link = p.as_deref().and_then(|p| model::mention(p, id));
                link.map(|l| l.label).unwrap_or_default()
            });
            written.set(name);
        }
        Some(Pick::New(name)) => {
            if written.with_untracked(|w| *w != name) {
                written.set(name);
            }
        }
        // While somebody types, nothing is chosen yet, but the letters stay.
        None if new.is_none() && !open.get_untracked() => written.set(String::new()),
        None => {}
    });
    let hits = Memo::new(move |_| {
        if !open.get() {
            return Vec::new();
        }
        state.with(|p| written.with(|w| find(p, w)))
    });
    let choose = move |id: Id| {
        value.set(Some(Pick::Known(id)));
        open.set(false);
        marked.set(None);
    };
    let on_key = move |e: KeyboardEvent| {
        let shown = hits.with_untracked(Vec::len);
        match e.key().as_str() {
            "ArrowDown" if shown > 0 => {
                marked.update(|m| *m = Some(m.map_or(0, |m| (m + 1) % shown)));
            }
            "ArrowUp" if shown > 0 => {
                marked.update(|m| *m = Some(m.map_or(shown - 1, |m| (m + shown - 1) % shown)));
            }
            "Enter" => {
                let marked = marked
                    .get_untracked()
                    .or_else(|| new.is_none().then_some(0));
                match marked.and_then(|m| hits.with_untracked(|h| h.get(m).map(|c| c.id))) {
                    Some(id) => choose(id),
                    None => return,
                }
            }
            "Escape" if open.get_untracked() && shown > 0 => open.set(false),
            _ => return,
        }
        e.prevent_default();
    };
    let option = {
        let list = list.clone();
        move |n: usize| format!("{list}-{n}")
    };
    let active = option.clone();
    view! {
        <div class="field picker">
            <label>
                <span>{label}</span>
                <input
                    type="text"
                    role="combobox"
                    autocomplete="off"
                    aria-autocomplete="list"
                    aria-controls=list.clone()
                    aria-expanded=move || (!hits.with(Vec::is_empty)).to_string()
                    aria-activedescendant=move || marked.get().map(&active)
                    prop:value=written
                    data-unchosen=move || {
                        let open_end = new.is_none() && value.with(Option::is_none);
                        (open_end && written.with(|w| !w.trim().is_empty())).then_some("")
                    }
                    on:input=move |e| {
                        let name = event_target_value(&e);
                        open.set(true);
                        value.set((new.is_some() && !name.trim().is_empty()).then(|| Pick::New(name.clone())));
                        written.set(name);
                        marked.set(None);
                    }
                    on:keydown=on_key
                    on:blur=move |_| {
                        // Leaving the page takes the focus as well, after everything here is gone.
                        let Some(name) = written.try_get_untracked() else {
                            return;
                        };
                        open.set(false);
                        if unique && matches!(value.get_untracked(), Some(Pick::New(_))) {
                            let same = |c: &Choice| fold(&c.label) == fold(name.trim());
                            let found = state.with_untracked(|p| find(p, &name));
                            let mut found = found.into_iter().filter(same);
                            if let (Some(only), None) = (found.next(), found.next()) {
                                value.set(Some(Pick::Known(only.id)));
                            }
                        }
                    }
                />
            </label>
            <ul class="choices" id=list role="listbox">
                {move || hits.get().into_iter().enumerate().map(|(n, choice)| view! {
                    <li
                        id=option(n)
                        role="option"
                        aria-selected=move || (marked.get() == Some(n)).to_string()
                        // Before the field loses the focus and the list closes.
                        on:mousedown=move |e| { e.prevent_default(); choose(choice.id); }
                    >
                        <span class="name">{choice.label}</span>
                        <span class="dates">{choice.detail}</span>
                    </li>
                }).collect_view()}
            </ul>
            <small aria-live="polite">
                {move || match (value.get(), new) {
                    (Some(Pick::New(name)), Some(new)) => new(name.trim()),
                    _ => String::new(),
                }}
            </small>
        </div>
    }
}
