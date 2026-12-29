//! Open problems with the evidence for and against, and letters that wait for an answer, so that nobody
//! has to work it out or ask twice.

use leptos::prelude::*;
use pramen_core::{
    Id,
    model::{RequestStatus, Status},
};
use web_sys::{ScrollBehavior, ScrollIntoViewOptions};

use crate::{
    app::State,
    model::{self, LetterView, QuestionView, RecordView},
    record::{Files, Lookups, PersonLink, RecordList, prose},
    route::{Route, href},
    text,
};

#[component]
pub fn Questions() -> impl IntoView {
    let state = expect_context::<State>();
    let questions =
        Memo::new(move |_| state.with(|p| state.lines.with(|lines| model::questions(p, lines))));
    let letters =
        Memo::new(move |_| state.with(|p| state.lines.with(|lines| model::letters(p, lines))));
    Effect::new(move |_| {
        if let Route::Listed(id) = state.route.get() {
            request_animation_frame(move || show(id));
        }
    });
    view! {
        <div class="page">
            <h1>{text::QUESTIONS}</h1>
            {move || {
                let (open, closed): (Vec<_>, Vec<_>) = questions
                    .get()
                    .into_iter()
                    .partition(|q| q.status == Status::Open);
                let (pending, done): (Vec<_>, Vec<_>) = letters
                    .get()
                    .into_iter()
                    .partition(|l| matches!(l.status, RequestStatus::Waiting | RequestStatus::Draft));
                let (waiting, drafts): (Vec<_>, Vec<_>) =
                    pending.into_iter().partition(|l| l.status == RequestStatus::Waiting);
                let answered = !(closed.is_empty() && done.is_empty());
                let pending: Vec<_> = waiting.into_iter().chain(drafts).collect();
                view! {
                    {open.is_empty().then(|| view! { <p class="lead">{text::NO_QUESTIONS}</p> })}
                    {open.into_iter().map(question).collect_view()}
                    {(!pending.is_empty()).then(|| view! {
                        <section class="listed">
                            <h2>{text::LETTERS}</h2>
                            {pending.into_iter().map(letter).collect_view()}
                        </section>
                    })}
                    {answered.then(|| view! {
                        <section class="listed">
                            <h2>{text::ANSWERED}</h2>
                            {closed.into_iter().map(folded_question).collect_view()}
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

fn folded_question(q: QuestionView) -> impl IntoView {
    let status = (q.status == Status::Abandoned).then(|| text::status(q.status).to_owned());
    let title = q.title.clone();
    folded(
        title,
        status,
        question(QuestionView {
            title: String::new(),
            ..q
        }),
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

fn question(q: QuestionView) -> impl IntoView {
    let evidence = !(q.supporting.is_empty() && q.opposing.is_empty());
    view! {
        <article class="question" id=q.id.to_string()>
            {(!q.title.is_empty()).then(|| view! { <h2>{q.title}</h2> })}
            {(!q.persons.is_empty()).then(|| view! {
                <ul class="about">
                    {q.persons.into_iter().map(|person| view! { <li><PersonLink person /></li> }).collect_view()}
                </ul>
            })}
            {(!q.answer.is_empty()).then(|| view! {
                <div class="answer"><h3>{text::ANSWER}</h3><p>{prose(q.answer)}</p></div>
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
        </article>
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
