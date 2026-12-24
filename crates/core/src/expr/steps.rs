//! Work out a formula and its exact slopes.

/// One step of the stack machine.
#[derive(Clone, Copy, Debug)]
pub enum Op {
    Number(f64),
    Name(usize),
    Negate,
    Add,
    Subtract,
    Multiply,
    Divide,
    Power,
    /// One of `< > ≤ ≥ = ≠`.
    Compare(char),
    Call(&'static Function),
    /// Take a test and two values, and keep one value.
    Choose,
}

#[derive(Debug)]
pub struct Function {
    pub name: &'static str,
    value: fn(f64) -> f64,
    slope: fn(f64) -> f64,
}

const fn function(name: &'static str, value: fn(f64) -> f64, slope: fn(f64) -> f64) -> Function {
    Function { name, value, slope }
}

pub static FUNCTIONS: [Function; 17] = [
    function("sin", f64::sin, f64::cos),
    function("cos", f64::cos, |x| -x.sin()),
    function("tan", f64::tan, |x| x.cos().powi(-2)),
    function("asin", f64::asin, asin_slope),
    function("acos", f64::acos, |x| -asin_slope(x)),
    function("atan", f64::atan, atan_slope),
    // Their other names, as in many textbooks.
    function("arcsin", f64::asin, asin_slope),
    function("arccos", f64::acos, |x| -asin_slope(x)),
    function("arctan", f64::atan, atan_slope),
    function("sinh", f64::sinh, f64::cosh),
    function("cosh", f64::cosh, f64::sinh),
    function("tanh", f64::tanh, |x| 1.0 - x.tanh().powi(2)),
    function("sqrt", f64::sqrt, |x| 0.5 / x.sqrt()),
    function("exp", f64::exp, f64::exp),
    function("ln", f64::ln, |x| 1.0 / x),
    function("log", f64::log10, |x| 1.0 / (x * std::f64::consts::LN_10)),
    function("abs", f64::abs, |x| {
        if x == 0.0 { f64::NAN } else { x.signum() }
    }),
];

fn asin_slope(x: f64) -> f64 {
    1.0 / (1.0 - x * x).sqrt()
}

fn atan_slope(x: f64) -> f64 {
    1.0 / (1.0 + x * x)
}

/// What a step gives, and how it follows from the steps it used.
struct Node {
    value: f64,
    /// Which earlier steps, and the slope along each.
    from: [Option<(usize, f64)>; 2],
}

pub fn value(steps: &[Op], inputs: &[f64]) -> f64 {
    let mut stack: Vec<f64> = Vec::with_capacity(16);
    for step in steps {
        // The parser never leaves too few values, but a formula that somehow
        // did would have no value.
        let mut pop = || stack.pop().unwrap_or(f64::NAN);
        let result = match *step {
            Op::Number(value) => value,
            Op::Name(k) => inputs.get(k).copied().unwrap_or(f64::NAN),
            Op::Negate => -pop(),
            Op::Call(f) => (f.value)(pop()),
            Op::Choose => {
                let (no, yes, test) = (pop(), pop(), pop());
                match test {
                    0.0 => no,
                    _ if test.is_nan() => test,
                    _ => yes,
                }
            }
            pair => {
                let (b, a) = (pop(), pop());
                combine(pair, a, b)
            }
        };
        stack.push(result);
    }
    stack.pop().unwrap_or(f64::NAN)
}

/// Slopes along each input, by working back from the result (reverse-mode
/// differentiation), which takes about as long for many inputs as for one.
///
/// Steps the result does not follow from are never visited. So an infinite slope
/// in one place does not spoil the others: `a*sqrt(t)` at `t = 0` still has a
/// slope along `a`.
pub fn slopes(steps: &[Op], inputs: &[f64], count: usize) -> Vec<f64> {
    let nodes = trace(steps, inputs);
    let mut slopes = vec![0.0; count];
    // How fast the result changes with each step. Each step is used only once.
    let mut pull: Vec<Option<f64>> = vec![None; nodes.len()];
    if let Some(last) = pull.last_mut() {
        *last = Some(1.0);
    }
    for (i, node) in nodes.iter().enumerate().rev() {
        let Some(here) = pull[i] else { continue };
        if let Op::Name(k) = steps[i] {
            slopes[k] += here;
        }
        for (earlier, slope) in node.from.iter().flatten() {
            pull[*earlier] = Some(here * slope);
        }
    }
    match nodes.last() {
        Some(result) if result.value.is_finite() => slopes,
        _ => vec![f64::NAN; count],
    }
}

fn trace(steps: &[Op], inputs: &[f64]) -> Vec<Node> {
    let mut nodes: Vec<Node> = Vec::with_capacity(steps.len());
    let mut stack: Vec<usize> = Vec::with_capacity(16);
    for step in steps {
        let mut pop = || {
            let i = stack.pop().unwrap_or(0);
            (i, nodes.get(i).map_or(f64::NAN, |n| n.value))
        };
        let fixed = |value| Node {
            value,
            from: [None, None],
        };
        let node = match *step {
            Op::Number(value) => fixed(value),
            Op::Name(k) => fixed(inputs.get(k).copied().unwrap_or(f64::NAN)),
            Op::Negate => {
                let (i, a) = pop();
                Node {
                    value: -a,
                    from: [Some((i, -1.0)), None],
                }
            }
            Op::Call(f) => {
                let (i, a) = pop();
                Node {
                    value: (f.value)(a),
                    from: [Some((i, (f.slope)(a))), None],
                }
            }
            Op::Choose => {
                let (no, yes, (_, test)) = (pop(), pop(), pop());
                let (i, value) = if test == 0.0 { no } else { yes };
                Node {
                    value: if test.is_nan() { test } else { value },
                    from: [Some((i, 1.0)), None],
                }
            }
            pair => {
                let ((j, b), (i, a)) = (pop(), pop());
                let value = combine(pair, a, b);
                let from = partials(pair, a, b, value).map(|(x, y)| [Some((i, x)), Some((j, y))]);
                Node {
                    value,
                    from: from.unwrap_or_default(),
                }
            }
        };
        stack.push(nodes.len());
        nodes.push(node);
    }
    nodes
}

fn combine(op: Op, a: f64, b: f64) -> f64 {
    match op {
        Op::Add => a + b,
        Op::Subtract => a - b,
        Op::Multiply => a * b,
        Op::Divide => a / b,
        // Elsewhere NaN^0 counts as 1, which would hide a missing value.
        Op::Power if !a.is_nan() => a.powf(b),
        Op::Compare(sign) if !a.is_nan() && !b.is_nan() => {
            let holds = match sign {
                '<' => a < b,
                '>' => a > b,
                '≤' => a <= b,
                '≥' => a >= b,
                '=' => a == b,
                _ => a != b,
            };
            f64::from(u8::from(holds))
        }
        _ => f64::NAN,
    }
}

/// Slopes of `combine` along `a` and `b`. None for comparisons, which are flat.
fn partials(op: Op, a: f64, b: f64, value: f64) -> Option<(f64, f64)> {
    match op {
        Op::Add => Some((1.0, 1.0)),
        Op::Subtract => Some((1.0, -1.0)),
        Op::Multiply => Some((b, a)),
        Op::Divide => Some((1.0 / b, -a / (b * b))),
        Op::Power => {
            let along_a = if b == 0.0 { 0.0 } else { b * a.powf(b - 1.0) };
            let zero = a == 0.0 && b > 0.0;
            let along_b = if zero { 0.0 } else { value * a.ln() };
            Some((along_a, along_b))
        }
        _ => None,
    }
}
