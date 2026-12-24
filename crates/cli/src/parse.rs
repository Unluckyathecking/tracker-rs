//! Reading points, scales and fits from the command line.

use tracker_core::calibration::Scale;
use tracker_core::fit::Model;
use tracker_core::geom::Point;
use tracker_core::project::{Axis, FitChoice};

fn numbers<const N: usize>(text: &str) -> Result<[f64; N], String> {
    let parts: Vec<f64> = text
        .split(',')
        .map(|part| match part.trim().parse::<f64>() {
            Ok(n) if n.is_finite() => Ok(n),
            _ => Err(format!("`{part}` is not a number")),
        })
        .collect::<Result<_, _>>()?;
    let count = parts.len();
    parts
        .try_into()
        .map_err(|_| format!("needs {N} numbers with commas between them, not {count}"))
}

pub fn point(text: &str) -> Result<Point, String> {
    let [x, y] = numbers(text)?;
    Ok(Point::new(x, y))
}

/// `x1,y1,x2,y2=length`, with a unit after the length or metres without one.
pub fn scale(text: &str) -> Result<(Scale, String), String> {
    let (ends, length) = text
        .split_once('=')
        .ok_or("needs a length after `=`, such as 10,20,10,220=1.5m")?;
    let [x1, y1, x2, y2] = numbers(ends)?;
    let digits = length
        .find(|c: char| !(c.is_ascii_digit() || c == '.'))
        .unwrap_or(length.len());
    let (value, unit) = length.split_at(digits);
    let length = value
        .parse()
        .map_err(|_| format!("`{length}` does not start with a number"))?;
    let unit = match unit.trim() {
        "" => "m",
        named => named,
    };
    let scale = Scale::Line {
        a: Point::new(x1, y1),
        b: Point::new(x2, y2),
        length,
    };
    Ok((scale, unit.to_owned()))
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
        .ok_or_else(|| {
            format!("`{curve}` is not line, parabola, sine, damped-sine or exponential")
        })?;
    Ok(FitChoice {
        axis,
        model,
        between: None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
    }

    #[test]
    fn mistakes_are_explained() {
        assert!(point("1").unwrap_err().contains("not 1"));
        assert!(point("1,b").unwrap_err().contains("`b`"));
        assert!(point("nan,1").is_err());
        assert!(scale("1,2,3,4").unwrap_err().contains("length"));
        assert!(scale("1,2,3,4=m").is_err());
        assert!(fit("z=line").is_err());
        assert!(fit("y=cubic").unwrap_err().contains("parabola"));
    }

    #[test]
    fn curves_go_by_name() {
        assert_eq!(fit("x=damped-sine").unwrap().model, Model::DampedSine);
    }
}
