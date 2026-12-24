//! A column from a tool on the graph, in place of the motion.

use super::{Remark, Session};
use tracker_core::table::{Cells, Column, Value};

/// Names and units can come from a file, and these many letters fit beside the graph.
const NAME: usize = 24;
const UNIT: usize = 12;

/// On one line, and cut if it is too long.
fn short(text: &str, most: usize) -> String {
    let words: Vec<&str> = text
        .split(|c: char| c.is_control() || c.is_whitespace())
        .filter(|word| !word.is_empty())
        .collect();
    let text = words.join(" ");
    if text.chars().count() <= most {
        return text;
    }
    let start: String = text.chars().take(most - 1).collect();
    format!("{}…", start.trim_end())
}

/// A unit that comes from a file, for the graph.
pub fn short_unit(unit: &str) -> String {
    short(unit, UNIT)
}

/// A name for each column that has numbers. No two are the same, even after cutting.
fn named(columns: &[Column]) -> Vec<(String, &Column)> {
    let mut named: Vec<(String, &Column)> = Vec::new();
    for column in columns {
        if !matches!(column.cells, Cells::Numbers(_)) {
            continue;
        }
        let name = match short(&column.name, NAME) {
            name if name.is_empty() => "Unnamed".into(),
            name => name,
        };
        let is_free = |name: &String| named.iter().all(|(taken, _)| taken != name);
        let others = (2..).map(|n| format!("{name} ({n})"));
        let free = [name.clone()].into_iter().chain(others).find(is_free);
        named.extend(free.map(|name| (name, column)));
    }
    named
}

impl Session {
    /// The columns of tools that can be drawn.
    pub fn column_names(&self) -> Vec<String> {
        let named = named(self.tool_columns()).into_iter();
        named.map(|(name, _)| name).collect()
    }

    /// Draw the column with this name, from [`Self::column_names`]. [`Self::draw`] goes
    /// back to the motion, and so does the graph if the column is no longer there.
    pub fn draw_column(&mut self, name: &str) {
        let is_there = self.column_names().iter().any(|other| other == name);
        self.drawn = is_there.then(|| name.to_owned());
    }

    /// The column on the graph and its name there, if it is not the motion.
    pub fn drawn_column(&self) -> Option<(String, &Column)> {
        let drawn = self.drawn.as_ref().filter(|_| self.columns_fit())?;
        let mut named = named(self.tool_columns()).into_iter();
        named.find(|(name, _)| name == drawn)
    }

    /// How many places to check have their sign on the graph. A column from a tool shows none.
    pub fn to_check_on_graph(&self) -> usize {
        match self.drawn_column() {
            Some(_) => 0,
            None => self.to_check().len(),
        }
    }

    /// Before new columns are forgotten or kept, as another may get the name later.
    pub(super) fn keep_drawn(&mut self) {
        if let Some(name) = self.drawn.take() {
            self.draw_column(&name);
        }
    }

    /// What to know about the column on the graph.
    pub(super) fn about_column(&self) -> Option<Remark> {
        let (name, column) = self.drawn_column()?;
        let values: Vec<Value> = (0..column.len()).filter_map(|k| column.value(k)).collect();
        let unsure = values.iter().any(|value| value.half().is_none());
        let warning = if unsure {
            "It does not say how uncertain some of its values are."
        } else {
            ""
        };
        // Tools begin it with their name.
        let about = match column.note.as_str() {
            "" => "It comes from a tool, which does not say what its uncertainty covers.",
            note => note,
        };
        let curves = "Best-fit curves are only for x and y.";
        let all = [warning, about, curves].into_iter();
        let text: Vec<&str> = all.filter(|part| !part.is_empty()).collect();
        Some(Remark {
            text: format!("{name}: {}", text.join(" ")),
            is_warning: !warning.is_empty(),
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::graph::{Kind, Way};
    use crate::model::testing::{opened, tracked};
    use tracker_core::fit::Model;
    use tracker_core::project::TrackedObject;

    /// Six points. The one in frame 2 is left out, so there are five rows.
    fn session() -> Session {
        let mut opened = opened();
        let mut ball = TrackedObject::new("Ball");
        for frame in 0..6 {
            ball.marks.insert(frame, tracked(frame, 0, 1));
        }
        ball.left_out.insert(2);
        opened.project.objects.push(ball);
        let mut session = Session::new(opened);
        session.set_tool_columns(vec![column("Tape 1")]);
        session
    }

    fn column(name: &str) -> Column {
        let all = [Some(1.0), Some(2.0), None, Some(4.0), Some(5.0)];
        let value = |v: Option<f64>| Value::new(v?, Some(0.196));
        Column::numbers(name, "", "m", all.map(value))
    }

    #[test]
    fn a_column_is_drawn_beside_the_times_of_its_rows() {
        let mut session = session();
        session.draw_column("Tape 1");
        let graph = session.graph();
        let dots = graph.dots.iter().map(|d| (d.frame, d.value));
        assert_eq!(
            dots.collect::<Vec<_>>(),
            [(0, 1.0), (1, 2.0), (4, 4.0), (5, 5.0)]
        );
        for dot in &graph.dots {
            let row = session
                .analysis()
                .rows
                .iter()
                .find(|r| r.frame == dot.frame);
            assert_eq!(dot.time, row.unwrap().state.time);
            assert!((dot.sigma - 0.1).abs() < 1e-12, "{dot:?}");
            assert_eq!(graph.told(dot), format!("{:.2} ± 0.20 m", dot.value));
        }
        assert_eq!((&*graph.label, &*graph.symbol), ("Tape 1 (m)", "Tape 1"));
    }

    #[test]
    fn nothing_of_a_curve_shows_beside_a_column() {
        let mut session = session();
        session.draw(Kind::Position, Way::Up);
        session.set_curve(Some(Model::Parabola));
        assert!(session.fit().is_some() && session.can_fit());
        let before = session.project().clone();
        session.draw_column("Tape 1");
        assert!(session.curve_chosen().is_none() && session.fit().is_none());
        assert!(session.fitted_stretch().is_none() && session.graph().curve.is_empty());
        assert!(session.about_uncertainties().is_empty() && !session.can_fit());
        session.set_curve(None);
        assert_eq!(session.project(), &before);
        session.draw(Kind::Position, Way::Up);
        assert!(session.fit().is_some() && !session.graph().curve.is_empty());

        // Undoing the curve shows that it has gone.
        session.draw_column("Tape 1");
        session.undo();
        assert!(session.drawn_column().is_none());
    }

    #[test]
    fn a_column_that_goes_takes_the_graph_back_to_the_motion() {
        let mut session = session();
        let motion = session.graph();
        session.draw_column("Tape 1");
        assert_ne!(session.graph(), motion);
        session.set_tool_columns(vec![column("Tape 2")]);
        assert_eq!(session.graph(), motion);
        // Another of that name is not the one that was chosen.
        session.set_tool_columns(vec![column("Tape 1")]);
        assert_eq!(session.graph(), motion);
        session.draw_column("Tape 3");
        assert_eq!(session.graph(), motion);
        // Until the tools have caught up with a change, the frames are others, even if
        // there are as many. The graph of the motion then has its own name.
        session.draw_column("Tape 1");
        session.edit("", |p| p.objects[0].left_out = [3].into());
        assert_eq!(session.analysis().rows.len(), 5);
        let graph = session.graph();
        assert_eq!((graph.label, graph.symbol), (motion.label, motion.symbol));
    }

    #[test]
    fn columns_of_the_same_name_are_told_apart() {
        let mut session = session();
        let long = "The length of a very long tape";
        let notes = Column::text("Notes", [""; 5]);
        let mut second = column("Tape 1");
        second.unit = "s".into();
        let odd = [column(long), column(long), column(" \n\t"), notes];
        let columns = [column("Tape 1"), second].into_iter().chain(odd);
        session.set_tool_columns(columns.collect());
        assert_eq!(
            session.column_names(),
            [
                "Tape 1",
                "Tape 1 (2)",
                "The length of a very lo…",
                "The length of a very lo… (2)",
                "Unnamed"
            ]
        );
        session.draw_column("Tape 1 (2)");
        assert_eq!(session.graph().label, "Tape 1 (2) (s)");
    }

    #[test]
    fn a_unit_from_a_file_stays_on_one_short_line() {
        let mut session = session();
        let mut odd = column("Tape\n1");
        odd.unit = "metres\r\nper something".into();
        session.set_tool_columns(vec![odd]);
        session.draw_column("Tape 1");
        assert_eq!(session.graph().label, "Tape 1 (metres per…)");
        let mut plain = column("Turns");
        plain.unit.clear();
        session.set_tool_columns(vec![plain]);
        session.draw_column("Turns");
        assert_eq!(session.graph().label, "Turns");
    }

    /// A value must not look exact because nobody said how uncertain it is.
    #[test]
    fn a_missing_uncertainty_is_told_in_words() {
        let mut session = session();
        session.draw_column("Tape 1");
        let remark = session.about_column().unwrap();
        assert!(!remark.is_warning && remark.text.contains("does not say what"));
        // Nothing about the motion, which is not on show.
        assert!(session.left_out().is_none() && session.about_uncertainties().is_empty());
        let noted = column("Tape 1").with_note("Tape measure: it leaves out the wind.");
        session.set_tool_columns(vec![noted]);
        let told = session.about_column().unwrap().text;
        assert!(
            told.starts_with("Tape 1: Tape measure: it leaves out the wind."),
            "{told}"
        );
        let value = Value::new(3.0, None);
        for value in [value, value.map(Value::not_known)] {
            session.set_tool_columns(vec![Column::numbers("Tape 1", "", "m", [value; 5])]);
            let remark = &session.remarks()[0];
            assert!(remark.is_warning, "{remark:?}");
            assert!(remark.text.contains("does not say how uncertain"));
            let graph = session.graph();
            let told = graph.told(&graph.dots[0]);
            assert_eq!(told, "3.00 m, uncertainty not known");
        }
        // The first place is where zero is, and that is exact.
        session.draw(Kind::Position, Way::Up);
        let graph = session.graph();
        assert!(!graph.told(&graph.dots[0]).contains("not known"));
    }
}
