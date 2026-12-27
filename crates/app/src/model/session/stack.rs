//! More than one graph, one under the other against the same time.
//!
//! One of them is the chosen one, which [`Session::kind`] and [`Session::way`] tell. The menus,
//! the curves and every tool go by those, so they need to know nothing of the others. A project
//! with one graph keeps nothing about this, as before there could be more.

use super::Session;
use super::limits;
use super::tools::WAIT;
use crate::model::graph::{Kind, Way};
use serde::{Deserialize, Serialize};
use tracker_core::project::Project;

/// Where they are in the project.
const KEY: &str = "graphs";

// What undo calls each step.
const ADD: &str = "adding a graph";
const REMOVE: &str = "removing a graph";
const CHOOSE: &str = "choosing a graph";
const SHOW: &str = "what the graph shows";

/// How many there can be.
pub const MOST: usize = 3;

const UNREADABLE: &str = "This version cannot read which graphs the project has. That is kept as \
                          it is, so there can only be one here.";

/// As it is in the project. It is never there with fewer than two graphs.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default, deny_unknown_fields)]
struct Kept {
    /// What each shows, from the top, by the names that their limits have too.
    graphs: Vec<String>,
    chosen: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct Stack {
    graphs: Vec<(Kind, Way)>,
    chosen: usize,
}

/// What the project has, read once for each state of it.
#[derive(Clone, Debug)]
pub(super) struct Read {
    of: Option<u64>,
    kept: Result<Option<Stack>, String>,
}

impl Default for Read {
    fn default() -> Self {
        Self {
            of: None,
            kept: Ok(None),
        }
    }
}

fn names(graphs: &[(Kind, Way)]) -> Vec<&'static str> {
    let names = graphs.iter().map(|(kind, way)| limits::name(*kind, *way));
    names.collect()
}

/// It may come from a file, where anything can stand.
fn read(project: &Project) -> Result<Option<Stack>, String> {
    let kept: Kept = project.part(KEY)?;
    if kept == Kept::default() {
        return Ok(None);
    }
    let named = |name: &String| limits::graphs().find(|(k, w)| limits::name(*k, *w) == name);
    let graphs: Option<Vec<_>> = kept.graphs.iter().map(named).collect();
    let is_sound = |graphs: &Vec<(Kind, Way)>| {
        let is_new = |(at, graph)| !graphs[..at].contains(graph);
        (2..=MOST).contains(&graphs.len())
            && kept.chosen < graphs.len()
            && graphs.iter().enumerate().all(is_new)
    };
    let graphs = graphs.filter(is_sound).ok_or(UNREADABLE)?;
    Ok(Some(Stack {
        graphs,
        chosen: kept.chosen,
    }))
}

impl Stack {
    fn on_show(&self) -> (Kind, Way) {
        self.graphs[self.chosen]
    }

    /// Keep it, with its times and with the curves on the axis of the chosen graph.
    fn put(&self, project: &mut Project, times: Option<limits::Range>) -> Result<(), String> {
        let kept = match self.graphs.len() {
            0 | 1 => Kept::default(),
            _ => Kept {
                graphs: names(&self.graphs).into_iter().map(Into::into).collect(),
                chosen: self.chosen,
            },
        };
        project.set_part(KEY, &kept)?;
        limits::share_times(project, &names(&self.graphs), times);
        turn_fits(project, self.on_show().1);
        Ok(())
    }
}

/// A curve is only on the graphs of its own direction, so it goes along with the graph.
pub(super) fn turn_fits(project: &mut Project, way: Way) {
    let Some(axis) = way.axis() else {
        return;
    };
    let objects = project.objects.iter_mut();
    let fits = objects.filter_map(|object| object.fit.as_mut());
    fits.for_each(|fit| fit.axis = axis);
}

impl Session {
    /// Call this after every change.
    pub(super) fn read_stack(&mut self) {
        let of = Some(self.history.revision());
        if self.stack.of != of {
            let kept = read(self.project());
            self.stack = Read { of, kept };
        }
    }

    fn stack(&self) -> Option<&Stack> {
        self.stack.kept.as_ref().ok()?.as_ref()
    }

    pub(super) fn has_stack(&self) -> bool {
        self.stack().is_some()
    }

    /// What the chosen of several graphs shows.
    pub(super) fn chosen_in_stack(&self) -> Option<(Kind, Way)> {
        self.stack().map(Stack::on_show)
    }

    /// The names of the graphs that share their times with this one.
    pub(super) fn beside(&self, graph: &str) -> Vec<&'static str> {
        let names = self.stack().map(|stack| names(&stack.graphs));
        let names = names.filter(|names| names.contains(&graph));
        names.unwrap_or_default()
    }

    /// What the graphs show, from the top. There is always one.
    pub fn graphs(&self) -> Vec<(Kind, Way)> {
        match self.stack() {
            Some(stack) => stack.graphs.clone(),
            None => vec![(self.kind(), self.way())],
        }
    }

    /// Which of [`Self::graphs`] the curves and the tools work on.
    pub fn chosen_graph(&self) -> usize {
        self.stack().map_or(0, |stack| stack.chosen)
    }

    /// Why there cannot be another graph now, if so.
    pub fn why_no_more_graphs(&self) -> Option<&str> {
        match &self.stack.kept {
            _ if !self.is_settled() => Some(WAIT),
            Err(why) => Some(why),
            Ok(Some(stack)) if stack.graphs.len() >= MOST => {
                Some("Three graphs are the most. Remove one first.")
            }
            Ok(_) => None,
        }
    }

    fn restack(&mut self, label: &'static str, stack: &Stack) -> Result<(), String> {
        let times = self.limits().x;
        let mut done = Ok(());
        let change = |project: &mut Project| done = stack.put(project, times);
        if self.is_settled() {
            self.edit(label, change);
        } else {
            // Points still arriving belong to the same step as those before.
            self.history.extend(change);
            self.work();
        }
        done
    }

    /// Put another graph under the others and choose it. It shows what comes next: the
    /// velocity after the position, and the acceleration after that.
    pub fn add_graph(&mut self) -> Result<(), String> {
        if let Some(why) = self.why_no_more_graphs() {
            return Err(why.into());
        }
        let mut graphs = self.graphs();
        let (kind, way) = graphs[graphs.len() - 1];
        let at = Kind::ALL.iter().position(|k| *k == kind).unwrap_or(0);
        let kinds = Kind::ALL.into_iter().cycle().skip(at + 1);
        let kinds: Vec<Kind> = kinds.take(Kind::ALL.len()).collect();
        let same_way = kinds.iter().map(|k| (*k, way));
        let same_way = same_way.filter(|(k, w)| k.ways().contains(w));
        let any = kinds.iter().flat_map(|k| k.ways().iter().map(|w| (*k, *w)));
        let next = same_way.chain(any).find(|graph| !graphs.contains(graph));
        let next = next.ok_or(UNREADABLE)?;
        if !self.has_stack() {
            // Undo comes back to this one, and not to what is clearest by then.
            self.chosen = Some(graphs[0]);
        }
        graphs.push(next);
        let chosen = graphs.len() - 1;
        self.restack(ADD, &Stack { graphs, chosen })
    }

    /// Take the chosen graph away, if it is not the only one.
    pub fn remove_graph(&mut self) -> Result<(), String> {
        if !self.is_settled() {
            return Err(WAIT.into());
        }
        let Some(mut stack) = self.stack().cloned() else {
            return Ok(());
        };
        stack.graphs.remove(stack.chosen);
        stack.chosen = stack.chosen.min(stack.graphs.len() - 1);
        self.restack(REMOVE, &stack)?;
        if !self.has_stack() {
            self.chosen = Some(stack.on_show());
        }
        Ok(())
    }

    /// Choose the graph that the curves and the tools work on.
    pub fn choose_graph(&mut self, place: usize) {
        let Some(stack) = self.stack() else {
            return;
        };
        if place < stack.graphs.len() && place != stack.chosen {
            let stack = Stack {
                chosen: place,
                ..stack.clone()
            };
            // There is room for a number that is there already.
            let _ = self.restack(CHOOSE, &stack);
        }
    }

    /// Show this in the chosen one of several graphs. One that shows it already changes places
    /// with it, so that no two are the same.
    pub fn show_here(&mut self, kind: Kind, way: Way) {
        let Some(mut stack) = self.stack().cloned() else {
            self.draw(kind, way);
            return;
        };
        let graph = (kind, self.way_of(kind, way));
        let now = stack.on_show();
        if graph == now {
            return;
        }
        if let Some(other) = stack.graphs.iter().position(|g| *g == graph) {
            stack.graphs[other] = now;
        }
        stack.graphs[stack.chosen] = graph;
        let _ = self.restack(SHOW, &stack);
    }

    /// The same for something that needs this graph: one that shows it already is chosen.
    pub(super) fn draw_in_stack(&mut self, kind: Kind, way: Way) {
        match self.graphs().iter().position(|g| *g == (kind, way)) {
            Some(place) => self.choose_graph(place),
            None => self.show_here(kind, way),
        }
    }

    /// After undo or redo: which graph is left where there were two before. Only the chosen
    /// one is ever removed, and one that is added goes under the other.
    pub(super) fn turn_to_the_one_left(&mut self, before: &Project, is_redo: bool) {
        if self.has_stack() {
            return;
        }
        if let Ok(Some(stack)) = read(before) {
            let left = if is_redo { 1 - stack.chosen.min(1) } else { 0 };
            self.chosen = Some(stack.graphs[left]);
        }
    }
}
