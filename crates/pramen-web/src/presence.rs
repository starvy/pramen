//! Agents at work: who they are, what they look at, and whom in the tree it concerns.

use std::{collections::BTreeSet, fmt::Write, sync::Arc};

use leptos::prelude::*;
use pramen_core::{Id, Kind, Project, Region};

use crate::{
    api::{Act, Presence},
    app::State,
    icon::{Icon, icon},
    model::{Sight, mention, scan_url, sights, sized},
    route::href,
    text,
    viewer::Shown,
    word,
};

/// People the agents are working on right now.
pub fn concerned(project: &Project, agents: &[Presence]) -> BTreeSet<Id> {
    let mut people = BTreeSet::new();
    for id in agents.iter().flat_map(|agent| &agent.ids) {
        match id.kind {
            Kind::Person => {
                people.insert(*id);
            }
            Kind::Claim => people.extend(project.claim(*id).map(|c| c.person)),
            Kind::Record => people.extend(
                project
                    .record(*id)
                    .into_iter()
                    .flat_map(|r| r.people.iter().filter_map(|m| m.person)),
            ),
            Kind::Question => people.extend(
                project
                    .question(*id)
                    .into_iter()
                    .flat_map(|q| q.persons.iter().copied()),
            ),
            _ => {}
        }
    }
    people
}

/// The page an agent looks at, and the parts of it.
#[derive(Debug, Clone, PartialEq)]
struct Look {
    agent: String,
    sight: Sight,
    regions: Vec<Region>,
}

fn look(project: &Project, agent: &Presence) -> Option<Look> {
    let id = *agent.ids.first()?;
    if agent.act != Act::Reading {
        return None;
    }
    let mut regions = agent.regions.clone();
    let sight = match (id.kind, agent.scan) {
        (Kind::Source, Some(scan)) => Sight {
            about: id,
            title: project.source(id)?.title.clone(),
            label: text::scans(&[[scan, agent.last.unwrap_or(scan)]]),
            entry: scan_url(id, scan),
            page: scan_url(id, scan),
            region: regions.first().copied(),
        },
        (Kind::Record, _) => {
            let sight = sights(project, id).into_iter().next()?;
            // Parts of a record are parts of its entry, not of the page.
            regions = sight.region.into_iter().collect();
            sight
        }
        _ => return None,
    };
    Some(Look {
        agent: agent.agent.clone(),
        sight,
        regions,
    })
}

/// What the agents look at. The page stays while its reader writes down what is there, until they look at
/// another or are gone.
fn looks(project: &Project, agents: &[Presence], before: &[Look]) -> Vec<Look> {
    let still = |agent: &Presence| before.iter().find(|l| l.agent == agent.agent).cloned();
    let looks = agents.iter();
    looks
        .filter_map(|agent| look(project, agent).or_else(|| still(agent)))
        .collect()
}

/// A line per agent, or nothing at all. Screen readers find it, but are not interrupted by it.
#[component]
pub fn AtWork(
    /// Whether the pages they read are shown as well.
    #[prop(optional)]
    pages: bool,
) -> impl IntoView {
    let state = expect_context::<State>();
    let looks = Memo::new(move |before: Option<&Vec<Look>>| {
        let before = before.map_or(&[][..], Vec::as_slice);
        state.with(|p| state.agents.with(|agents| looks(p, agents, before)))
    });
    let any = Memo::new(move |_| pages && looks.with(|l| !l.is_empty()));
    let is_open = move || !state.unwatched.get();
    let list = move || {
        let agents = state.agents.get();
        (!agents.is_empty()).then(|| {
            view! {
                <ul class="at-work" aria-label=word::at_work()>
                    {agents.into_iter().map(|agent| line(state, agent)).collect_view()}
                </ul>
            }
        })
    };
    if !pages {
        return list.into_any();
    }
    let watched = move || (any.get() && is_open()).then(|| view! { <Desk looks /> });
    let is_there = Memo::new(move |_| state.agents.with(|agents| !agents.is_empty()));
    view! {
        <Show when=move || is_there.get()>
            <div class="watch">
                {watched}
                <div class="watch-line">
                    {list}
                    <button
                        class="watch-switch"
                        hidden=move || !any.get()
                        aria-expanded=move || is_open().to_string()
                        title=word::watch_page()
                        aria-label=word::watch_page()
                        on:click=move |_| state.unwatched.update(|off| *off = !*off)
                    >
                        {icon(Icon::Down)}
                    </button>
                </div>
            </div>
        </Show>
    }
    .into_any()
}

/// The pages the agents have open, with the light on what they look at.
#[component]
fn Desk(looks: Memo<Vec<Look>>) -> impl IntoView {
    let state = expect_context::<State>();
    let open = move |look: &Look| {
        let shown = Shown {
            all: Arc::new(vec![look.sight.clone()]),
            at: 0,
            fact: None,
        };
        move |_| state.shown.set(Some(shown.clone()))
    };
    view! {
        <div class="desk">
            <For
                each=move || looks.get()
                key=|look| (look.agent.clone(), look.sight.page.clone(), look.regions.iter().map(ToString::to_string).collect::<Vec<_>>())
                let:look
            >
                <button class="open-page" title=[look.sight.title.as_str(), look.sight.label.as_str()].join("\n") aria-label=word::look_closer() on:click=open(&look)>
                    <span>
                    <img src=sized(&look.sight.page, 720) alt="" />
                    {(!look.regions.is_empty()).then(|| view! {
                        <svg viewBox="0 0 1 1" preserveAspectRatio="none" aria-hidden="true"><path fill-rule="evenodd" d=mist(&look.regions) /></svg>
                    })}
                    </span>
                </button>
            </For>
        </div>
    }
}

/// Everything on a page but the regions.
fn mist(regions: &[Region]) -> String {
    let mut path = "M0 0H1V1H0Z".to_owned();
    for r in regions {
        let _ = write!(path, "M{} {}h{}v{}h-{}Z", r.x, r.y, r.w, r.h, r.w);
    }
    path
}

fn line(state: State, agent: Presence) -> impl IntoView {
    let Presence {
        agent,
        act,
        ids,
        scan,
        last,
        ..
    } = agent;
    // The first thing that has a name says enough.
    let about = state.with(|p| ids.iter().find_map(|id| mention(p, *id)));
    let scans = scan
        .filter(|_| about.is_some())
        .map(|first| (first, last.unwrap_or(first)));
    let doing = text::doing(act, scans, about.is_some());
    view! {
        <li>
            <span class="pulse" aria-hidden="true"></span>
            <span><b>{agent}</b>" "{doing}{about.map(|link| view! { " "<a href=href(link.to)>{link.label}</a> })}</span>
        </li>
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fixture::{id, project};

    #[test]
    fn work_on_a_statement_concerns_its_person() {
        let project = project();
        let agent = |ids: &[&str]| Presence {
            agent: "x".to_owned(),
            act: Act::Reading,
            ids: ids.iter().map(|i| id(i)).collect(),
            scan: None,
            last: None,
            regions: Vec::new(),
        };
        let claim = project.claims_about(id("P5"))[0].0.to_string();
        let people = concerned(&project, &[agent(&["P1", "S1", "C99"]), agent(&[&claim])]);
        assert!(
            people.contains(&id("P1")) && people.len() == 2,
            "{people:?}"
        );
    }

    #[test]
    fn a_page_stays_while_its_reader_writes() {
        let project = project();
        let agent = |act: Act, scan: Option<u32>| Presence {
            agent: "x".to_owned(),
            act,
            ids: vec![id("S1")],
            scan,
            last: None,
            regions: vec!["0.25,0.5,0.5,0.25".parse().unwrap()],
        };
        let first = looks(&project, &[agent(Act::Reading, Some(7))], &[]);
        assert_eq!(first[0].sight.page, "media/scans/S1/7");
        assert!(mist(&first[0].regions).ends_with("M0.25 0.5h0.5v0.25h-0.5Z"));
        assert_eq!(looks(&project, &[agent(Act::Writing, None)], &first), first);
        let next = looks(&project, &[agent(Act::Reading, Some(8))], &first);
        assert_eq!(next[0].sight.page, "media/scans/S1/8");
        assert!(looks(&project, &[], &first).is_empty());
    }
}
