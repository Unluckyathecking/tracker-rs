//! Keeps the parts of the program apart, so that one can be changed without the others.
//!
//! These tests read the source and fail if a module uses one that stands after it in the
//! lists below. So no two modules can need each other, even through a third. Comments,
//! links in them and tests do not count. What cannot be seen here is a call of a method
//! that another module gives to a type, such as `Project::analyse`, without its name.

use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

struct Rules {
    /// The crate's folder.
    folder: &'static str,
    /// Every module. Each may use those before it, and none after it.
    order: &'static [&'static str],
    /// What is used against that order: a module, and what it uses. There is nothing
    /// today, and nothing may join it.
    exceptions: &'static [(&'static str, &'static str)],
}

const CORE: Rules = Rules {
    folder: "crates/core",
    order: &[
        "geom",
        "notation",
        "image",
        "clip",
        "sequence",
        "expr",
        "video",
        "synth",
        "demo",
        "filters",
        "track",
        "calibration",
        "kinematics",
        "steady",
        "gaps",
        "bodies",
        "stats",
        "fit",
        "custom",
        "predict",
        "spectrum",
        "light",
        "project",
        "import",
        "drawing",
        "trail",
        "film",
        "measure",
        "follow",
        "table",
        "sheet",
        "analysis",
        "practicals",
        "export",
    ],
    exceptions: &[],
};

const APP: Rules = Rules {
    folder: "crates/app",
    order: &["model", "ui", "tools", "native"],
    exceptions: &[],
};

/// Each crate and those of ours that it may use.
const CRATES: [(&str, &[&str]); 5] = [
    ("core", &[]),
    ("quit", &[]),
    ("cli", &["core"]),
    ("web", &["core"]),
    ("app", &["core", "quit"]),
];

/// Files that have the name of a tool in them, but mean something else by it.
const NOT_THE_TOOL: [(&str, &str); 2] = [
    // The option `--table`.
    ("crates/cli/src/table_file.rs", "table"),
    // The strip under the video.
    ("crates/app/src/ui/timeline.rs", "tape"),
];

#[test]
fn modules_of_the_core_use_only_those_before_them() {
    let files = read_crate(CORE.folder);
    assert_eq!(problems(&CORE, &files), Vec::<String>::new());
}

#[test]
fn modules_of_the_window_use_only_those_before_them() {
    let files = read_crate(APP.folder);
    assert_eq!(problems(&APP, &files), Vec::<String>::new());
}

#[test]
fn crates_use_only_those_below_them() {
    for (name, allowed) in CRATES {
        let manifest = read(&format!("crates/{name}/Cargo.toml"));
        let ours = manifest.lines().filter_map(|l| l.strip_prefix("tracker-"));
        for used in ours.map(|l| l.split(['.', ' ', '=']).next().unwrap()) {
            assert!(allowed.contains(&used), "{name} may not use {used}");
        }
        let has_path = manifest.contains("path = \"..");
        assert!(!has_path, "{name}: name our crates as the others do");
    }
}

#[test]
fn only_the_list_of_tools_names_a_tool() {
    let tools = tools();
    assert!(tools.contains("tape"), "{tools:?}");
    let files: Vec<File> = CRATES
        .iter()
        .flat_map(|(name, _)| read_crate(&format!("crates/{name}")))
        .collect();
    assert_eq!(named_tools(&tools, &files), Vec::<String>::new());
}

/// The name of a tool's folder is also its name in a project file.
fn tools() -> BTreeSet<String> {
    let folder = root().join("crates/app/src/tools");
    let inside = fs::read_dir(folder).unwrap().map(Result::unwrap);
    let folders = inside.filter(|entry| entry.path().join("mod.rs").is_file());
    folders
        .map(|entry| entry.file_name().into_string().unwrap())
        .collect()
}

fn named_tools(tools: &BTreeSet<String>, files: &[File]) -> Vec<String> {
    let mut found = Vec::new();
    let mut meant_otherwise = BTreeSet::new();
    for file in files {
        let is_app = file.path.starts_with("crates/app/");
        let own = |tool: &str| is_app && file.module.starts_with(&["tools".into(), tool.into()]);
        for used in uses(file).iter().filter(|_| is_app) {
            if let [first, tool, ..] = &used[..]
                && first == "tools"
                && tools.contains(tool)
                && !own(tool)
            {
                found.push(format!("{} uses {}", file.path, used.join("::")));
            }
        }
        let is_list = is_app && file.module == ["tools"];
        for pair in file.tokens.windows(2) {
            if let [Token::Word(first), Token::Word(tool)] = pair
                && is_list
                && first == "use"
                && tools.contains(tool)
            {
                found.push(format!("{} hands out a part of {tool}", file.path));
            }
        }
        for token in &file.tokens {
            let Token::Text(text) = token else { continue };
            if !tools.contains(text) || own(text) {
                continue;
            }
            match NOT_THE_TOOL.contains(&(file.path.as_str(), text)) {
                true => _ = meant_otherwise.insert((file.path.as_str(), text.as_str())),
                false => found.push(format!("{} has the name \"{text}\"", file.path)),
            }
        }
    }
    let unused = NOT_THE_TOOL.iter();
    let unused = unused.filter(|(path, _)| files.iter().any(|file| file.path == *path));
    let unused = unused.filter(|pair| !meant_otherwise.contains(*pair));
    found.extend(unused.map(|pair| format!("take {pair:?} out of NOT_THE_TOOL")));
    found
}

fn problems(rules: &Rules, files: &[File]) -> Vec<String> {
    let place = |module: &str| rules.order.iter().position(|m| *m == module);
    let mut found = Vec::new();
    let mut needed = BTreeSet::new();
    let modules: BTreeSet<&str> = files
        .iter()
        .filter_map(|file| Some(file.module.first()?.as_str()))
        .collect();
    for module in &modules {
        if place(module).is_none() {
            found.push(format!(
                "Put {module} in the list in crates/core/tests/modules.rs, after all that it uses"
            ));
        }
    }
    let gone = rules.order.iter().filter(|m| !modules.contains(*m));
    found.extend(gone.map(|m| format!("Take {m} out of the list, as there is no such module")));
    for file in files {
        for used in uses(file) {
            let (Some(from), Some(to)) = (file.module.first(), used.first()) else {
                continue;
            };
            let (Some(own), Some(other)) = (place(from), place(to)) else {
                continue;
            };
            if other <= own {
                continue;
            }
            let used = used.join("::");
            let exception = rules.exceptions.iter().find(|(module, what)| {
                let rest = used.strip_prefix(what);
                from == module && rest.is_some_and(|r| r.is_empty() || r.starts_with("::"))
            });
            match exception {
                Some(exception) => _ = needed.insert(exception),
                None => found.push(format!(
                    "{} uses {used}, but {to} comes after {from} in the list. Move what both \
                     need to a module before them, or let the caller pass it in",
                    file.path
                )),
            }
        }
    }
    let unused = rules.exceptions.iter().filter(|e| !needed.contains(e));
    found.extend(unused.map(|e| format!("Take {e:?} out of the exceptions, as nothing needs it")));
    found
}

struct File {
    path: String,
    /// Such as `["fit", "guess"]`. Empty for the crate's own file.
    module: Vec<String>,
    /// Without comments and tests.
    tokens: Vec<Token>,
}

#[derive(Clone, Debug, PartialEq)]
enum Token {
    Word(String),
    Text(String),
    Sign(char),
}

fn root() -> &'static Path {
    Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."))
}

fn read(path: &str) -> String {
    fs::read_to_string(root().join(path)).unwrap_or_else(|why| panic!("{path}: {why}"))
}

/// Every file of a crate that is not only for tests.
fn read_crate(folder: &str) -> Vec<File> {
    let start = ["lib.rs", "main.rs"].map(|name| format!("{folder}/src/{name}"));
    let start = start.into_iter().find(|path| root().join(path).is_file());
    let mut files = Vec::new();
    read_module(start.unwrap(), Vec::new(), &mut files);
    files
}

fn read_module(path: String, module: Vec<String>, files: &mut Vec<File>) {
    let file = file(&path, module, &read(&path));
    let (folder, name) = path.rsplit_once('/').unwrap();
    let folder = match name {
        "lib.rs" | "main.rs" | "mod.rs" => folder.to_owned(),
        _ => path.strip_suffix(".rs").unwrap().to_owned(),
    };
    for part in file.tokens.windows(3) {
        if let [Token::Word(first), Token::Word(name), Token::Sign(';')] = part
            && first == "mod"
        {
            let paths = ["", "/mod"].map(|end| format!("{folder}/{name}{end}.rs"));
            let path = paths.into_iter().find(|path| root().join(path).is_file());
            let path = path.unwrap_or_else(|| panic!("no file for {folder}/{name}"));
            let module = [&file.module[..], std::slice::from_ref(name)].concat();
            read_module(path, module, files);
        }
    }
    files.push(file);
}

fn file(path: &str, module: Vec<String>, source: &str) -> File {
    File {
        path: path.to_owned(),
        module,
        tokens: without_tests(&tokens(source)),
    }
}

fn tokens(source: &str) -> Vec<Token> {
    let is_word = |c: char| c.is_alphanumeric() || c == '_';
    let mut found = Vec::new();
    let mut rest = source;
    while let Some(first) = rest.chars().next() {
        let after = &rest[first.len_utf8()..];
        if rest.starts_with("//") {
            rest = rest.find('\n').map_or("", |end| &rest[end..]);
        } else if rest.starts_with("/*") {
            rest = after_comment(rest);
        } else if is_word(first) {
            let end = rest.find(|c| !is_word(c)).unwrap_or(rest.len());
            let word = &rest[..end];
            rest = &rest[end..];
            let opening = rest.trim_start_matches('#');
            let marks = &rest[..rest.len() - opening.len()];
            if matches!(word, "r" | "br" | "cr") && opening.starts_with('"') {
                let (text, after) = opening[1..].split_once(&format!("\"{marks}")).unwrap();
                found.push(Token::Text(text.to_owned()));
                rest = after;
            } else {
                found.push(Token::Word(word.to_owned()));
            }
        } else if first == '"' {
            let mut escaped = false;
            let end = after.find(|c| {
                let ends = c == '"' && !escaped;
                escaped = c == '\\' && !escaped;
                ends
            });
            let end = end.expect("every string has an end");
            found.push(Token::Text(after[..end].to_owned()));
            rest = &after[end + 1..];
        } else if first == '\'' {
            // A letter in quotes, or else the name of a lifetime.
            let mut letters = after.char_indices();
            let letter = letters.next().map(|(_, c)| c);
            rest = match (letter, letters.next()) {
                // What comes after the stroke may be a quote.
                (Some('\\'), Some((at, c))) => {
                    let after = &after[at + c.len_utf8()..];
                    after.split_once('\'').unwrap().1
                }
                (_, Some((at, '\''))) => &after[at + 1..],
                _ => after,
            };
        } else {
            if !first.is_whitespace() {
                found.push(Token::Sign(first));
            }
            rest = after;
        }
    }
    found
}

/// One comment can hold others.
fn after_comment(mut rest: &str) -> &str {
    let mut depth = 0;
    loop {
        let (step, change) = match rest {
            r if r.starts_with("/*") => (2, 1),
            r if r.starts_with("*/") => (2, -1),
            r => (r.chars().next().map_or(0, char::len_utf8), 0),
        };
        depth += change;
        rest = &rest[step..];
        if depth == 0 || rest.is_empty() {
            return rest;
        }
    }
}

/// Leaves out everything marked `#[cfg(test)]`.
fn without_tests(tokens: &[Token]) -> Vec<Token> {
    let mark = self::tokens("#[cfg(test)]");
    let mut kept = Vec::new();
    let mut rest = tokens;
    while let Some(first) = rest.first() {
        if rest.starts_with(&mark) {
            rest = after_item(&rest[mark.len()..]);
        } else {
            kept.push(first.clone());
            rest = &rest[1..];
        }
    }
    kept
}

/// An item ends with `;` or with the bracket that closes its body.
fn after_item(tokens: &[Token]) -> &[Token] {
    let mut depth = 0;
    for (at, token) in tokens.iter().enumerate() {
        match token {
            Token::Sign('(' | '[' | '{') => depth += 1,
            Token::Sign(')' | ']' | '}') => depth -= 1,
            _ => {}
        }
        if depth == 0 && matches!(token, Token::Sign(';' | '}')) {
            return &tokens[at + 1..];
        }
    }
    &[]
}

/// All that a file names with `crate::`, `super::` or `self::`, counted from the crate.
fn uses(file: &File) -> Vec<Vec<String>> {
    let mut found = Vec::new();
    for at in 0..file.tokens.len() {
        // The rest of a path that began earlier.
        if file.tokens[..at].ends_with(&[Token::Sign(':'), Token::Sign(':')]) {
            continue;
        }
        let mut rest = &file.tokens[at..];
        let mut from = None;
        while let Some((word, after)) = step(rest) {
            let here: &[String] = from.unwrap_or(&file.module);
            from = Some(match word {
                "crate" => &[],
                "self" => here,
                "super" => &here[..here.len().saturating_sub(1)],
                _ => break,
            });
            rest = after;
        }
        if let Some(from) = from {
            read_path(from.to_vec(), rest, &mut found);
        }
    }
    found
}

/// The first part of a path and what comes after its `::`.
fn step(tokens: &[Token]) -> Option<(&str, &[Token])> {
    match tokens {
        [
            Token::Word(word),
            Token::Sign(':'),
            Token::Sign(':'),
            rest @ ..,
        ] => Some((word, rest)),
        _ => None,
    }
}

/// Reads one path, or every path inside `{}`, and gives what comes after.
fn read_path<'a>(
    mut path: Vec<String>,
    mut tokens: &'a [Token],
    found: &mut Vec<Vec<String>>,
) -> &'a [Token] {
    while let Some((word, rest)) = step(tokens) {
        path.push(word.to_owned());
        tokens = rest;
    }
    match tokens {
        [Token::Sign('{'), rest @ ..] => {
            tokens = rest;
            while !matches!(tokens, [] | [Token::Sign('}'), ..]) {
                tokens = match tokens {
                    [Token::Sign(','), rest @ ..] => rest,
                    [Token::Word(word), Token::Word(_), rest @ ..] if word == "as" => rest,
                    _ => read_path(path.clone(), tokens, found),
                };
            }
            tokens.get(1..).unwrap_or(&[])
        }
        [last, rest @ ..] => {
            match last {
                Token::Word(word) if word != "self" => path.push(word.clone()),
                Token::Sign('*') => path.push("*".into()),
                _ => {}
            }
            found.push(path);
            rest
        }
        [] => {
            found.push(path);
            tokens
        }
    }
}

const MADE_UP: Rules = Rules {
    folder: "",
    order: &["low", "high"],
    exceptions: &[("low", "high::old")],
};

fn made_up(low: &str, high: &str) -> Vec<File> {
    vec![
        file("low.rs", vec!["low".into()], low),
        file("high.rs", vec!["high".into()], high),
    ]
}

#[test]
fn a_use_against_the_order_is_found_however_it_is_written() {
    let old = "use crate::high::old;";
    for new in [
        "use crate::high;",
        "use crate::high::older;",
        "use crate::high::*;",
        "use crate::{image::{A as B, C}, high::new};",
        "pub use super::high::{self as other, old};",
        "fn f<'a>(c: char) -> bool { c == '\\'' || c == '\"' || crate::high::new::<u8>(\"\") }",
        "const A: &str = r#\"\"#; /* /* */ */ const B: crate::high::New = 1;",
        "#[cfg(test)] use crate::a::{b, c}; #[cfg(test)] mod tests; use crate::high::new;",
        "#[cfg(test)] mod tests { fn f() {} } use crate::high::new;",
    ] {
        let found = problems(&MADE_UP, &made_up(&format!("{old}\n{new}"), ""));
        assert_eq!(found.len(), 1, "{new}: {found:?}");
        assert!(found[0].starts_with("low.rs uses high"), "{found:?}");
    }
}

#[test]
fn comments_tests_and_the_right_order_are_no_problem() {
    let low = "//! [`New`](crate::high::New)
        use crate::high::old; /* crate::high::new */
        const A: &str = \"crate::high::new\"; // crate::high::new
        #[cfg(test)] #[allow(unused)] mod tests { use crate::high::new; }";
    let files = made_up(low, "use crate::low::{A, B}; use super::low::C;");
    assert_eq!(problems(&MADE_UP, &files), Vec::<String>::new());
}

#[test]
fn an_exception_that_nothing_needs_has_to_go() {
    let found = problems(&MADE_UP, &made_up("", ""));
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].contains("high::old"), "{found:?}");
}

#[test]
fn modules_and_the_list_have_to_agree() {
    let mut files = made_up("use crate::high::old;", "");
    files.push(file("new.rs", vec!["new".into()], ""));
    files.remove(1);
    let found = problems(&MADE_UP, &files);
    assert_eq!(found.len(), 2, "{found:?}");
    assert!(found[0].starts_with("Put new"), "{found:?}");
    assert!(found[1].starts_with("Take high"), "{found:?}");
}

#[test]
fn a_tool_named_elsewhere_is_found() {
    let tools = BTreeSet::from(["lamp".to_owned(), "rope".to_owned()]);
    let found = |path: &str, module: &[&str], source: &str| {
        let module = module.iter().map(|m| (*m).to_owned()).collect();
        named_tools(&tools, &[file(path, module, source)]).len()
    };
    let list = "crates/app/src/tools/mod.rs";
    let of_list = "mod lamp; fn all() { Box::<lamp::Lamp>::default(); }";
    assert_eq!(found(list, &["tools"], of_list), 0);
    assert_eq!(found(list, &["tools"], "pub use lamp::KEY;"), 1);
    assert_eq!(found(list, &["tools"], "pub use self::lamp::KEY;"), 1);
    let ui = "crates/app/src/ui/chart.rs";
    assert_eq!(found(ui, &["ui"], "use crate::tools::Plugin;"), 0);
    assert_eq!(found(ui, &["ui"], "use crate::tools::lamp::KEY;"), 1);
    assert_eq!(found(ui, &["ui"], "s.in_hand() == Some(\"lamp\")"), 1);
    let lamp = "crates/app/src/tools/lamp/mod.rs";
    let own = "use super::lamp::model; const KEY: &str = \"lamp\";";
    assert_eq!(found(lamp, &["tools", "lamp"], own), 0);
    assert_eq!(
        found(lamp, &["tools", "lamp"], "use super::super::rope::A;"),
        0
    );
    assert_eq!(found(lamp, &["tools", "lamp"], "use super::rope::A;"), 1);
}
