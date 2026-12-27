//! Reading numbers, points, scales and fits from the command line.

use tracker_core::analysis::Quantity;
use tracker_core::calibration::{FEWEST_ON_EDGE, Scale};
use tracker_core::fit::Model;
use tracker_core::geom::{Measured, Point};
use tracker_core::kinematics::{MAX_WINDOW, MIN_WINDOW};
use tracker_core::project::{Axis, FitChoice, LONGEST, quoted};

pub fn number(text: &str) -> Result<f64, String> {
    match text.trim().parse::<f64>() {
        Ok(n) if n.is_finite() => Ok(n),
        _ => Err(format!("`{text}` is not a number")),
    }
}

pub fn positive(text: &str) -> Result<f64, String> {
    match number(text)? {
        n if n > 0.0 => Ok(n),
        _ => Err("must be more than zero".into()),
    }
}

/// `0.200`, taken as exact, or `0.200+-0.001`. What follows `+-` is the half width of
/// a 95 % interval.
pub fn mass(text: &str) -> Result<Measured, String> {
    let Some((value, half)) = text.split_once("+-").or_else(|| text.split_once('±')) else {
        return Ok(Measured::new(positive(text)?, 0.0));
    };
    let half = positive(half).map_err(|why| format!("after the +-, {why}"))?;
    Ok(Measured::new(positive(value)?, half / 1.96))
}

pub fn window(text: &str) -> Result<usize, String> {
    let allowed = MIN_WINDOW..=MAX_WINDOW;
    let points = text.parse().ok().filter(|n| allowed.contains(n));
    points.ok_or_else(|| format!("must be a whole number from {MIN_WINDOW} to {MAX_WINDOW}"))
}

fn numbers<const N: usize>(text: &str) -> Result<[f64; N], String> {
    let parts: Vec<f64> = text.split(',').map(number).collect::<Result<_, _>>()?;
    let count = parts.len();
    parts
        .try_into()
        .map_err(|_| format!("needs {N} numbers with commas between them, not {count}"))
}

pub fn point(text: &str) -> Result<Point, String> {
    let [x, y] = numbers(text)?;
    Ok(Point::new(x, y))
}

/// A unit goes into the headings of tables, where other signs could start a formula.
pub fn unit(text: &str) -> Result<&str, String> {
    if text.chars().count() > LONGEST {
        return Err(format!(
            "{} is too long for a unit. Use up to {LONGEST} letters",
            quoted(text)
        ));
    }
    if !text.is_empty() && text.chars().all(char::is_alphabetic) {
        Ok(text)
    } else {
        Err(format!(
            "{} is not a unit. Use letters only, such as cm",
            quoted(text)
        ))
    }
}

/// `x1,y1,x2,y2=length`, with a unit after the length or metres without one.
pub fn scale(text: &str) -> Result<(Scale, String), String> {
    let (ends, length) = text
        .split_once('=')
        .ok_or("needs a length after `=`, such as 10,20,10,220=1.5m")?;
    let [x1, y1, x2, y2] = numbers(ends)?;
    let (length, unit) = measured(length)?;
    if (x1, y1) == (x2, y2) {
        return Err("both points are in the same place".into());
    }
    let scale = Scale::Line {
        a: Point::new(x1, y1),
        b: Point::new(x2, y2),
        length,
    };
    Ok((scale, unit.to_owned()))
}

/// A length with a unit after it, or in metres without one.
fn measured(length: &str) -> Result<(f64, &str), String> {
    let digits = length
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(length.len());
    let (value, unit_text) = length.split_at(digits);
    if value.is_empty() {
        return Err(format!("`{length}` does not start with a number"));
    }
    let length = positive(value).map_err(|why| format!("the length `{value}`: {why}"))?;
    let unit = match unit_text.trim() {
        "" => "m",
        named => unit(named)?,
    };
    Ok((length, unit))
}

/// Four corners in the picture and what is between them in reality.
#[derive(Clone, Debug, PartialEq)]
pub struct Rectangle {
    pub corners: [Point; 4],
    pub size: (f64, f64),
    pub unit: String,
}

/// `x1,y1,x2,y2,x3,y3,x4,y4=widthxheight`, with one unit after both or metres without one.
pub fn rectangle(text: &str) -> Result<Rectangle, String> {
    let needs = "needs a width and a height after `=`, such as \
                 10,220,310,230,300,20,20,10=1.2x0.8m";
    let (corners, size) = text.split_once('=').ok_or(needs)?;
    let (width, height) = size.split_once(['x', '×']).ok_or(needs)?;
    let [x1, y1, x2, y2, x3, y3, x4, y4] = numbers(corners)?;
    let width = positive(width).map_err(|why| format!("the width `{width}`: {why}"))?;
    let (height, unit) = measured(height.trim_start())?;
    Ok(Rectangle {
        corners: [(x1, y1), (x2, y2), (x3, y3), (x4, y4)].map(|(x, y)| Point::new(x, y)),
        size: (width, height),
        unit: unit.to_owned(),
    })
}

/// `x1,y1,x2,y2,x3,y3` and so on, along an edge.
pub fn edge(text: &str) -> Result<Vec<Point>, String> {
    let parts: Vec<f64> = text.split(',').map(number).collect::<Result<_, _>>()?;
    if !parts.len().is_multiple_of(2) || parts.len() < 2 * FEWEST_ON_EDGE {
        return Err(format!(
            "needs two numbers for each of at least {FEWEST_ON_EDGE} points, not {} numbers",
            parts.len()
        ));
    }
    let points = parts.chunks_exact(2);
    Ok(points.map(|xy| Point::new(xy[0], xy[1])).collect())
}

/// Every curve as it is typed, such as `line, parabola or damped-sine`.
pub fn curves() -> String {
    let names = Model::ALL.map(|model| model.name().to_lowercase().replace(' ', "-"));
    let (last, others) = names.split_last().expect("there are curves");
    format!("{} or {last}", others.join(", "))
}

pub fn fit(text: &str) -> Result<FitChoice, String> {
    let (axis, curve) = text
        .split_once('=')
        .ok_or("needs to look like y=parabola")?;
    let axis = match axis.trim() {
        "x" => Axis::X,
        "y" => Axis::Y,
        other => return Err(format!("`{other}` is not x or y")),
    };
    let wanted = curve.trim().replace('-', " ");
    let model = Model::ALL
        .into_iter()
        .find(|m| m.name().eq_ignore_ascii_case(&wanted))
        .ok_or_else(|| format!("`{curve}` is not {}", curves()))?;
    Ok(FitChoice {
        axis,
        model,
        between: None,
    })
}

/// What a graph can show, as it is typed.
const QUANTITIES: [(Quantity, &str); 8] = [
    (Quantity::X, "x"),
    (Quantity::Y, "y"),
    (Quantity::Vx, "vx"),
    (Quantity::Vy, "vy"),
    (Quantity::Speed, "speed"),
    (Quantity::Ax, "ax"),
    (Quantity::Ay, "ay"),
    (Quantity::Acceleration, "acceleration"),
];

pub fn name_of(quantity: Quantity) -> &'static str {
    let found = QUANTITIES.iter().find(|(known, _)| *known == quantity);
    found.expect("every quantity has a name").1
}

/// All of them, such as `x, y or speed`.
pub fn quantities() -> String {
    let names = QUANTITIES.map(|(_, name)| name);
    let (last, others) = names.split_last().expect("there are quantities");
    format!("{} or {last}", others.join(", "))
}

pub fn quantity(text: &str) -> Result<Quantity, String> {
    let wanted = text.trim();
    let mut known = QUANTITIES.iter();
    let found = known.find(|(_, name)| name.eq_ignore_ascii_case(wanted));
    let found = found.ok_or_else(|| format!("`{text}` is not {}", quantities()))?;
    Ok(found.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn everything_that_can_be_measured_can_be_asked_for() {
        for asked in Quantity::ALL {
            assert_eq!(quantity(name_of(asked)), Ok(asked));
        }
        assert!(
            quantity("height")
                .unwrap_err()
                .contains("ay or acceleration")
        );
    }

    #[test]
    fn scales_take_a_unit_or_mean_metres() {
        let (found, unit) = scale("1,2,3,4=25.5 cm").unwrap();
        let expected = Scale::Line {
            a: Point::new(1.0, 2.0),
            b: Point::new(3.0, 4.0),
            length: 25.5,
        };
        assert_eq!((found, unit.as_str()), (expected, "cm"));
        assert_eq!(scale("1,2,3,4=2").unwrap().1, "m");
        assert_eq!(scale("1,2,3,4=2µm").unwrap().1, "µm");
    }

    #[test]
    fn mistakes_are_explained() {
        assert!(point("1").unwrap_err().contains("not 1"));
        assert!(point("1,b").unwrap_err().contains("`b`"));
        assert!(point("nan,1").is_err());
        assert!(scale("1,2,3,4").unwrap_err().contains("length"));
        assert!(scale("1,2,3,4=m").is_err());
        assert!(scale("1,2,3,4=0.0m").unwrap_err().contains("zero"));
        for unit in ["m+1", "m,x", "m;=1", "m\t", "m s", "m2", "1e3m"] {
            let unit = format!("1,2,3,4=1{unit}x");
            assert!(scale(&unit).unwrap_err().contains("letters"), "{unit}");
        }
        // As much as a project takes, and no more.
        assert!(scale(&format!("1,2,3,4=1{}", "m".repeat(LONGEST))).is_ok());
        let long = scale(&format!("1,2,3,4=1{}", "m".repeat(LONGEST + 1)));
        assert!(long.unwrap_err().contains("too long"));
        assert!(fit("z=line").is_err());
        assert!(fit("y=wiggle").unwrap_err().contains("parabola"));
    }

    #[test]
    fn rectangles_have_two_sides_in_one_unit() {
        let corners = "1,2,3,4,5,6,7,8";
        let found = rectangle(&format!("{corners}=1.2x0.8 cm")).unwrap();
        assert_eq!((found.size, found.unit.as_str()), ((1.2, 0.8), "cm"));
        assert_eq!(found.corners[3], Point::new(7.0, 8.0));
        assert_eq!(rectangle(&format!("{corners}=2 x 3")).unwrap().unit, "m");
        for (wrong, why) in [
            (corners.to_owned(), "width and a height"),
            (format!("{corners}=1.2m"), "width and a height"),
            (format!("{corners}=1.2mx0.8m"), "width"),
            (format!("{corners}=1.2x"), "number"),
            (format!("{corners}=0x1"), "zero"),
            ("1,2,3,4=1x1".into(), "not 4"),
        ] {
            let found = rectangle(&wrong).unwrap_err();
            assert!(found.contains(why), "{wrong}: {found}");
        }
    }

    #[test]
    fn an_edge_has_four_points_or_more() {
        assert_eq!(edge("1,2,3,4,5,6,7,8").unwrap().len(), 4);
        for wrong in ["1,2,3,4,5,6", "1,2,3,4,5,6,7,8,9"] {
            assert!(edge(wrong).unwrap_err().contains("at least 4 points"));
        }
        assert!(edge("1,2,3,4,5,b").unwrap_err().contains("`b`"));
    }

    #[test]
    fn curves_go_by_name() {
        assert_eq!(fit("x=damped-sine").unwrap().model, Model::DampedSine);
        for name in curves().replace(" or ", ", ").split(", ") {
            assert!(fit(&format!("y={name}")).is_ok(), "{name}");
        }
    }
}
