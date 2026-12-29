//! Agents at work: who they are, what they look at, and whom in the tree it concerns.

use std::collections::BTreeSet;

use leptos::prelude::*;
use pramen_core::{Id, Kind, Project};

use crate::{api::Presence, app::State, model::mention, route::href, text, word};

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

/// A line per agent, or nothing at all. Screen readers find it, but are not interrupted by it.
#[component]
pub fn AtWork() -> impl IntoView {
    let state = expect_context::<State>();
    move || {
        let agents = state.agents.get();
        (!agents.is_empty()).then(|| {
            view! {
                <ul class="at-work" aria-label=word::at_work()>
                    {agents.into_iter().map(|agent| line(state, agent)).collect_view()}
                </ul>
            }
        })
    }
}

fn line(state: State, agent: Presence) -> impl IntoView {
    let Presence {
        agent,
        act,
        ids,
        scan,
    } = agent;
    // The first thing that has a name says enough.
    let about = state.with(|p| ids.iter().find_map(|id| mention(p, *id)));
    let doing = text::doing(act, scan.filter(|_| about.is_some()), about.is_some());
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
    use crate::{
        api::Act,
        fixture::{id, project},
    };

    #[test]
    fn work_on_a_statement_concerns_its_person() {
        let project = project();
        let agent = |ids: &[&str]| Presence {
            agent: "x".to_owned(),
            act: Act::Reading,
            ids: ids.iter().map(|i| id(i)).collect(),
            scan: None,
        };
        let claim = project.claims_about(id("P5"))[0].0.to_string();
        let people = concerned(&project, &[agent(&["P1", "S1", "C99"]), agent(&[&claim])]);
        assert!(
            people.contains(&id("P1")) && people.len() == 2,
            "{people:?}"
        );
    }
}
