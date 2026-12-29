//! Open problems with the evidence for and against, and letters that wait for an answer, so that nobody
//! has to work it out or ask twice.

use leptos::prelude::*;
use pramen_core::{
    Id, Kind,
    model::{Question, RequestStatus, Status},
};
use web_sys::{ScrollBehavior, ScrollIntoViewOptions};

use crate::{
    app::{State, go},
    edit,
    editor::{AddButton, EditButton, What, or_form},
    form::{Form, Frame, Records, Several, Text},
    model::{self, LetterView, QuestionView, RecordView},
    record::{Files, Lookups, PersonLink, RecordList, prose},
    route::{Route, href},
    suggest::Suggested,
    text,
};

/// Stands for the question that is being asked on the page of questions.
pub const NEW_QUESTION: Id = Id::new(Kind::Question, 0);

#[component]
pub fn Questions() -> impl IntoView {
    let state = expect_context::<State>();
    // Both in one: a letter that arrives would build the page anew as well, with the form on it.
    let listed = Memo::new(
        move |before: Option<&(Vec<QuestionView>, Vec<LetterView>)>| {
            // Nothing moves under the hands of somebody who is typing.
            if let Some(before) = before
                && state.open.with(Option::is_some)
            {
                return before.clone();
            }
            state.with(|p| {
                let lines = state.lines.get();
                (model::questions(p, &lines), model::letters(p, &lines))
            })
        },
    );
    Effect::new(move |_| {
        if let Route::Listed(id) = state.route.get() {
            request_animation_frame(move || show(id));
        }
    });
    view! {
        <div class="page">
            <h1>{text::QUESTIONS}</h1>
            {or_form(
                state,
                NEW_QUESTION,
                What::NewQuestion,
                || view! { <AddButton on=NEW_QUESTION what=What::NewQuestion label=text::ASK /> }.into_any(),
                || view! { <QuestionForm question=None person=None /> }.into_any(),
            )}
            {move || {
                let (questions, letters) = listed.get();
                let (open, closed): (Vec<_>, Vec<_>) = questions
                    .into_iter()
                    .partition(|q| q.status == Status::Open);
                let (pending, done): (Vec<_>, Vec<_>) = letters
                    .into_iter()
                    .partition(|l| matches!(l.status, RequestStatus::Waiting | RequestStatus::Draft));
                let (waiting, drafts): (Vec<_>, Vec<_>) =
                    pending.into_iter().partition(|l| l.status == RequestStatus::Waiting);
                let answered = !(closed.is_empty() && done.is_empty());
                let pending: Vec<_> = waiting.into_iter().chain(drafts).collect();
                view! {
                    {open.is_empty().then(|| view! { <p class="lead">{text::NO_QUESTIONS}</p> })}
                    {open.into_iter().map(move |q| question(state, q)).collect_view()}
                    {(!pending.is_empty()).then(|| view! {
                        <section class="listed">
                            <h2>{text::LETTERS}</h2>
                            {pending.into_iter().map(letter).collect_view()}
                        </section>
                    })}
                    {answered.then(|| view! {
                        <section class="listed">
                            <h2>{text::ANSWERED}</h2>
                            {closed.into_iter().map(move |q| folded_question(state, q)).collect_view()}
                            {done.into_iter().map(folded_letter).collect_view()}
                        </section>
                    })}
                }
            }}
        </div>
    }
}

/// Scrolls to a question or letter, unfolding it if it is answered.
fn show(id: Id) {
    let Some(el) = document().get_element_by_id(&id.to_string()) else {
        return;
    };
    if let Ok(Some(fold)) = el.closest("details") {
        let _ = fold.set_attribute("open", "");
    }
    let options = ScrollIntoViewOptions::new();
    options.set_behavior(ScrollBehavior::Smooth);
    el.scroll_into_view_with_scroll_into_view_options(&options);
}

fn folded(title: String, status: Option<String>, body: impl IntoView) -> impl IntoView {
    view! {
        <details>
            <summary>
                <span class="title">{title}</span>
                {status.map(|s| view! { " " <span class="status">{s}</span> })}
            </summary>
            {body}
        </details>
    }
}

fn folded_question(state: State, q: QuestionView) -> impl IntoView {
    let status = (q.status == Status::Abandoned).then(|| text::status(q.status).to_owned());
    let title = q.title.clone();
    folded(
        title,
        status,
        question(
            state,
            QuestionView {
                title: String::new(),
                ..q
            },
        ),
    )
}

fn folded_letter(l: LetterView) -> impl IntoView {
    let title = l.title.clone();
    folded(
        title,
        Some(l.to.clone()),
        letter(LetterView {
            title: String::new(),
            ..l
        }),
    )
}

/// A question, or the form to change it.
fn question(state: State, q: QuestionView) -> impl IntoView {
    let id = q.id;
    let form = move || view! { <QuestionForm question=Some(id) person=None /> }.into_any();
    let shown = move || told(state, q.clone()).into_any();
    view! {
        <article class="question" id=id.to_string()>
            {or_form(state, id, What::Entry, shown, form)}
        </article>
    }
}

/// What can be done with a question as it stands.
fn steps(state: State, id: Id, status: Status) -> impl IntoView {
    let set = move |status: Status, reason: fn(&str) -> String| {
        let change = state.with_untracked(|p| {
            let question = p.question(id)?;
            Some((edit::status(id, question, status)?, reason(&question.title)))
        });
        if let Some((op, reason)) = change {
            state.act(vec![op], reason);
        }
    };
    let buttons = move || {
        if status == Status::Open {
            view! {
                <button class="plain-button" on:click=move |_| state.open_form(id, What::Answer)>{text::ANSWER_IT}</button>
                <button class="quiet-button" on:click=move |_| set(Status::Abandoned, text::given_up)>{text::GIVE_UP}</button>
            }
            .into_any()
        } else {
            view! {
                <button class="quiet-button" on:click=move |_| set(Status::Open, text::opened_again)>{text::OPEN_AGAIN}</button>
            }
            .into_any()
        }
    };
    let shown = move || {
        view! {
            <div class="form-end steps" hidden=move || state.is_closed()>{buttons()}</div>
        }
        .into_any()
    };
    or_form(state, id, What::Answer, shown, move || {
        view! { <AnswerForm id /> }.into_any()
    })
}

/// Asks something, about `person` if it was started there, or changes `question`.
#[component]
pub fn QuestionForm(question: Option<Id>, person: Option<Id>) -> impl IntoView {
    let state = expect_context::<State>();
    let form = Form::new(state);
    let before = question.and_then(|id| Some((id, form.base().question(id)?.clone())));
    let known = before.as_ref().map(|(_, q)| q.clone());
    let known = known.unwrap_or_else(|| Question {
        persons: person.into_iter().collect(),
        ..Question::default()
    });
    let title = RwSignal::new(known.title.clone());
    let persons = RwSignal::new(known.persons.clone());
    let words = RwSignal::new(known.text.clone());
    let supporting = RwSignal::new(known.supporting.clone());
    let opposing = RwSignal::new(known.opposing.clone());
    let next = RwSignal::new(known.next.join("\n"));
    let answer = RwSignal::new(known.answer.clone());
    let answered = !known.answer.is_empty();
    let heading = if before.is_some() {
        text::edit(&known.title)
    } else {
        text::ASK.to_owned()
    };
    let save = move |()| {
        let trimmed = |s: RwSignal<String>| s.get_untracked().trim().to_owned();
        let steps = next.get_untracked();
        let steps = steps.lines().map(str::trim).filter(|l| !l.is_empty());
        let after = Question {
            title: trimmed(title),
            text: trimmed(words),
            persons: persons.get_untracked(),
            supporting: supporting.get_untracked(),
            opposing: opposing.get_untracked(),
            next: steps.map(str::to_owned).collect(),
            answer: trimmed(answer),
            ..known.clone()
        };
        if after.title.is_empty() {
            return form.refuse(text::NEEDS_QUESTION);
        }
        if after.status == Status::Resolved && after.answer.is_empty() {
            return form.refuse(text::NEEDS_ANSWER);
        }
        let reason = if before.is_some() {
            text::corrected(&after.title)
        } else {
            text::asked(&after.title)
        };
        let op = edit::question(before.as_ref().map(|(id, q)| (*id, q)), after);
        form.save(op.into_iter().collect(), reason, move |applied| {
            // On the page of all questions the new one may be far down.
            if let (None, Some((_, new))) = (person, applied.created.first()) {
                go(&href(*new));
            }
        });
    };
    view! {
        <Frame form title=heading save>
            <Text label=text::WHAT_TO_FIND value=title help=text::WHAT_TO_FIND_HELP />
            {answered.then(|| view! { <Text label=text::ANSWER value=answer rows=3 /> })}
            <Several label=text::ABOUT_WHOM value=persons find=model::find_people />
            <Text label=text::WHAT_IS_KNOWN value=words rows=4 />
            <Records label=text::RECORDS_FOR value=supporting />
            <Records label=text::RECORDS_AGAINST value=opposing />
            <Text label=text::NEXT value=next help=text::NEXT_HELP rows=3 />
        </Frame>
    }
}

#[component]
fn AnswerForm(id: Id) -> impl IntoView {
    let form = Form::new(expect_context::<State>());
    let before = form.base().question(id).cloned().unwrap_or_default();
    let answer = RwSignal::new(before.answer.clone());
    let save = move |()| {
        let after = Question {
            status: Status::Resolved,
            answer: answer.get_untracked().trim().to_owned(),
            ..before.clone()
        };
        if after.answer.is_empty() {
            return form.refuse(text::NEEDS_ANSWER);
        }
        let reason = text::answered(&after.title);
        let op = edit::question(Some((id, &before)), after);
        form.save(op.into_iter().collect(), reason, |_| ());
    };
    view! {
        <Frame form title=text::ANSWER_IT.to_owned() save>
            <Text label=text::ANSWER value=answer help=text::ANSWER_HELP rows=4 />
        </Frame>
    }
}

fn told(state: State, q: QuestionView) -> impl IntoView {
    let label = text::edit(&state.with_untracked(|p| {
        let question = p.question(q.id);
        question.map(|q| q.title.clone()).unwrap_or_default()
    }));
    let answer = if q.status == Status::Open {
        text::OLD_ANSWER
    } else {
        text::ANSWER
    };
    let evidence = !(q.supporting.is_empty() && q.opposing.is_empty());
    view! {
            <EditButton on=q.id what=What::Entry label />
            <Suggested on=q.id />
            {(!q.title.is_empty()).then(|| view! { <h2>{q.title}</h2> })}
            {(!q.persons.is_empty()).then(|| view! {
                <ul class="about">
                    {q.persons.into_iter().map(|person| view! { <li><PersonLink person /></li> }).collect_view()}
                </ul>
            })}
            {(!q.answer.is_empty()).then(|| view! {
                <div class="answer"><h3>{answer}</h3><p>{prose(q.answer)}</p></div>
            })}
            {(!q.text.is_empty()).then(|| view! { <p class="text">{prose(q.text)}</p> })}
            {evidence.then(|| view! {
                <div class="evidence">
                    {side(text::FOR, "for", q.supporting)}
                    {side(text::AGAINST, "against", q.opposing)}
                </div>
            })}
            {(!q.next.is_empty()).then(|| view! {
                <section class="next">
                    <h3>{text::NEXT}</h3>
                    <ol>{q.next.into_iter().map(|n| view! { <li>{prose(n)}</li> }).collect_view()}</ol>
                </section>
            })}
            {(!q.letters.is_empty()).then(|| view! {
                <section class="next">
                    <h3>{text::LETTERS}</h3>
                    <ul>
                        {q.letters.into_iter().map(|l| view! { <li><a href=href(l.to)>{l.label}</a></li> }).collect_view()}
                    </ul>
                </section>
            })}
            <Lookups lookups=q.lookups />
            {steps(state, q.id, q.status)}
    }
}

fn side(heading: &'static str, class: &'static str, records: Vec<RecordView>) -> impl IntoView {
    let none = records.is_empty();
    view! {
        <section class=class>
            <h3>{heading}</h3>
            {none.then(|| view! { <p class="soft">{text::NOTHING_YET}</p> })}
            <RecordList records />
        </section>
    }
}

fn letter(l: LetterView) -> impl IntoView {
    let words = |heading: &'static str, body: String| {
        (!body.is_empty()).then(|| {
            view! {
                <details class="words">
                    <summary>{heading}</summary>
                    <p>{body}</p>
                </details>
            }
        })
    };
    view! {
        <article class="letter" id=l.id.to_string()>
            <Suggested on=l.id />
            {(!l.title.is_empty()).then(|| view! { <h3>{l.title}</h3><p class="to">{l.to}</p> })}
            <p class="stands" class:waiting=l.status == RequestStatus::Waiting>
                {text::letter(l.status, l.sent, l.answered)}
            </p>
            {l.question.map(|q| view! { <p class="soft">{text::ABOUT}": "<a href=href(q.to)>{q.label}</a></p> })}
            {(!l.answer.is_empty()).then(|| view! {
                <div class="answer"><h3>{text::REPLY}</h3><p>{l.answer}</p></div>
            })}
            {words(text::LETTER, l.text)}
            <RecordList records=l.records />
            {(!l.files.is_empty()).then(|| view! { <Files files=l.files /> })}
        </article>
    }
}
