//! Diagnostics intégrés (aucune extension) :
//!  1. erreurs de syntaxe exactes via tree-sitter (Rust, JS, TS/TSX, Python, Java, CSS), y compris les éléments manquants ( ; ) } ;
//!  2. fautes de frappe : mots-clés (« fucntion », « retrun »), API connues (« consol.lg », « pritn »), noms utilisés une seule fois
//!     et très proches d'un nom utilisé ailleurs (« userNmae » → « userName ») ;
//!  3. erreurs de logique courantes : affectation dans une condition (`if (a = b)`), `==` au lieu de `===`.
//! Chaque diagnostic peut porter une correction rapide (⌘.).
use std::collections::{HashMap, HashSet};
use tree_sitter::{Language, Node, Parser};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sev {
    Error,
    Warning,
    Info,
}

#[derive(Clone, Debug)]
pub struct Fix {
    pub title: String,
    pub line: usize,
    pub col: usize,
    pub end_col: usize,
    pub text: String,
}

#[derive(Clone, Debug)]
pub struct Diag {
    pub line: usize,
    pub col: usize,
    pub end_col: usize,
    pub sev: Sev,
    pub msg: String,
    pub source: &'static str,
    pub fix: Option<Fix>,
}

// ---------------- distance d'édition (Damerau, avec transposition) ----------------
pub fn edit_distance(a: &[char], b: &[char], max: usize) -> Option<usize> {
    let (mut a, mut b) = (a, b);
    let p = a.iter().zip(b.iter()).take_while(|(x, y)| x == y).count();
    a = &a[p..];
    b = &b[p..];
    let s = a
        .iter()
        .rev()
        .zip(b.iter().rev())
        .take_while(|(x, y)| x == y)
        .count();
    a = &a[..a.len() - s];
    b = &b[..b.len() - s];
    if a.len().abs_diff(b.len()) > max {
        return None;
    }
    if a.is_empty() || b.is_empty() {
        let d = a.len().max(b.len());
        return (d <= max).then_some(d);
    }
    let (n, m) = (a.len(), b.len());
    let mut d = vec![vec![0usize; m + 1]; n + 1];
    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }
    for j in 0..=m {
        d[0][j] = j;
    }
    for i in 1..=n {
        for j in 1..=m {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut v = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                v = v.min(d[i - 2][j - 2] + 1);
            }
            d[i][j] = v;
        }
    }
    (d[n][m] <= max).then_some(d[n][m])
}

fn threshold(len: usize) -> usize {
    if len >= 8 {
        2
    } else {
        1
    }
}

fn closest<'a>(name: &str, cands: &[&'a str]) -> Option<&'a str> {
    let nc: Vec<char> = name.chars().collect();
    let th = threshold(nc.len());
    let mut best: Option<(usize, &str)> = None;
    for c in cands {
        let cc: Vec<char> = c.chars().collect();
        if let Some(d) = edit_distance(&nc, &cc, th) {
            if d > 0 && best.map_or(true, |(bd, _)| d < bd) {
                best = Some((d, c));
            }
        }
    }
    best.map(|(_, c)| c)
}

// ---------------- vocabulaire ----------------
const JS_KW: &[&str] = &[
    "break",
    "case",
    "catch",
    "class",
    "const",
    "continue",
    "debugger",
    "default",
    "delete",
    "else",
    "export",
    "extends",
    "finally",
    "for",
    "function",
    "import",
    "instanceof",
    "let",
    "new",
    "return",
    "super",
    "switch",
    "this",
    "throw",
    "try",
    "typeof",
    "var",
    "void",
    "while",
    "yield",
    "async",
    "await",
    "static",
    "null",
    "true",
    "false",
    "undefined",
    "interface",
    "implements",
    "enum",
    "namespace",
    "readonly",
    "abstract",
    "declare",
    "private",
    "protected",
    "public",
];
const PY_KW: &[&str] = &[
    "and", "assert", "async", "await", "break", "class", "continue", "def", "elif", "else",
    "except", "finally", "for", "from", "global", "import", "lambda", "nonlocal", "not", "pass",
    "raise", "return", "try", "while", "with", "yield", "None", "True", "False",
];
const RS_KW: &[&str] = &[
    "async", "await", "break", "const", "continue", "crate", "else", "enum", "extern", "false",
    "for", "impl", "let", "loop", "match", "mod", "move", "mut", "pub", "return", "self", "Self",
    "static", "struct", "super", "trait", "true", "type", "unsafe", "use", "where", "while",
];
const JAVA_KW: &[&str] = &[
    "abstract",
    "assert",
    "boolean",
    "break",
    "byte",
    "case",
    "catch",
    "char",
    "class",
    "continue",
    "default",
    "double",
    "else",
    "enum",
    "extends",
    "final",
    "finally",
    "float",
    "for",
    "implements",
    "import",
    "instanceof",
    "interface",
    "long",
    "native",
    "new",
    "package",
    "private",
    "protected",
    "public",
    "return",
    "short",
    "static",
    "super",
    "switch",
    "synchronized",
    "this",
    "throw",
    "throws",
    "transient",
    "try",
    "void",
    "volatile",
    "while",
    "null",
    "true",
    "false",
];
const JS_GLOBALS: &[&str] = &[
    "console",
    "setTimeout",
    "setInterval",
    "clearTimeout",
    "clearInterval",
    "parseInt",
    "parseFloat",
    "fetch",
    "require",
    "Promise",
    "Array",
    "Object",
    "JSON",
    "Math",
    "Date",
    "Number",
    "String",
    "Boolean",
    "Map",
    "Set",
    "Symbol",
    "Error",
    "RegExp",
    "document",
    "window",
    "process",
    "module",
    "exports",
    "encodeURIComponent",
    "decodeURIComponent",
];
const PY_BUILTINS: &[&str] = &[
    "print",
    "len",
    "range",
    "input",
    "open",
    "int",
    "str",
    "float",
    "list",
    "dict",
    "set",
    "tuple",
    "enumerate",
    "zip",
    "map",
    "filter",
    "sorted",
    "sum",
    "min",
    "max",
    "abs",
    "isinstance",
    "type",
    "bool",
    "reversed",
    "any",
    "all",
    "round",
    "repr",
    "super",
    "getattr",
    "setattr",
    "hasattr",
];
const RS_MACROS: &[&str] = &[
    "println",
    "print",
    "eprintln",
    "eprint",
    "format",
    "vec",
    "panic",
    "assert",
    "assert_eq",
    "assert_ne",
    "debug_assert",
    "write",
    "writeln",
    "todo",
    "unimplemented",
    "unreachable",
    "matches",
    "dbg",
    "include_str",
];
const JAVA_GLOBALS: &[&str] = &[
    "System",
    "String",
    "Integer",
    "Math",
    "List",
    "ArrayList",
    "HashMap",
    "Optional",
    "Arrays",
    "Collections",
    "Objects",
    "Double",
    "Boolean",
    "StringBuilder",
];

fn keywords(k: &str) -> &'static [&'static str] {
    match k {
        "js" | "ts" => JS_KW,
        "py" => PY_KW,
        "rust" => RS_KW,
        "java" => JAVA_KW,
        _ => &[],
    }
}
fn globals(k: &str) -> &'static [&'static str] {
    match k {
        "js" | "ts" => JS_GLOBALS,
        "py" => PY_BUILTINS,
        "java" => JAVA_GLOBALS,
        _ => &[],
    }
}

fn members(k: &str, recv: &str) -> Option<&'static [&'static str]> {
    Some(match (k, recv) {
        ("js" | "ts", "console") => &[
            "log", "error", "warn", "info", "debug", "table", "time", "timeEnd", "trace", "assert",
            "group", "groupEnd", "dir", "clear", "count",
        ],
        ("js" | "ts", "Math") => &[
            "abs", "ceil", "floor", "round", "max", "min", "pow", "sqrt", "random", "trunc",
            "sign", "log", "exp", "sin", "cos", "tan", "hypot", "cbrt",
        ],
        ("js" | "ts", "JSON") => &["parse", "stringify"],
        ("js" | "ts", "Object") => &[
            "keys",
            "values",
            "entries",
            "assign",
            "freeze",
            "create",
            "fromEntries",
            "defineProperty",
            "getPrototypeOf",
        ],
        ("js" | "ts", "Array") => &["isArray", "from", "of"],
        ("js" | "ts", "Promise") => &["all", "allSettled", "race", "any", "resolve", "reject"],
        ("js" | "ts", "Number") => &["isInteger", "isNaN", "parseFloat", "parseInt", "isFinite"],
        ("java", "out") => &["println", "print", "printf", "format", "flush"],
        ("py", "math") => &[
            "sqrt",
            "floor",
            "ceil",
            "sin",
            "cos",
            "tan",
            "log",
            "exp",
            "pow",
            "factorial",
            "gcd",
            "isnan",
        ],
        ("py", "json") => &["dumps", "loads", "dump", "load"],
        ("py", "sys") => &[
            "argv", "exit", "path", "stdin", "stdout", "stderr", "platform", "version",
        ],
        ("py", "random") => &[
            "randint", "random", "choice", "shuffle", "sample", "uniform", "seed",
        ],
        ("py", "os") => &[
            "getcwd", "listdir", "environ", "remove", "mkdir", "makedirs", "system",
        ],
        _ => return None,
    })
}

const HTML_TAGS: &[&str] = &[
    "a",
    "abbr",
    "address",
    "article",
    "aside",
    "audio",
    "b",
    "body",
    "br",
    "button",
    "canvas",
    "caption",
    "code",
    "col",
    "colgroup",
    "data",
    "details",
    "div",
    "dl",
    "dt",
    "dd",
    "em",
    "embed",
    "fieldset",
    "figcaption",
    "figure",
    "footer",
    "form",
    "h1",
    "h2",
    "h3",
    "h4",
    "h5",
    "h6",
    "head",
    "header",
    "hr",
    "html",
    "i",
    "iframe",
    "img",
    "input",
    "label",
    "legend",
    "li",
    "link",
    "main",
    "meta",
    "nav",
    "noscript",
    "object",
    "ol",
    "optgroup",
    "option",
    "p",
    "picture",
    "pre",
    "progress",
    "script",
    "section",
    "select",
    "small",
    "source",
    "span",
    "strong",
    "style",
    "sub",
    "summary",
    "sup",
    "table",
    "tbody",
    "td",
    "template",
    "textarea",
    "tfoot",
    "th",
    "thead",
    "time",
    "title",
    "tr",
    "track",
    "u",
    "ul",
    "video",
    "svg",
    "g",
    "path",
    "circle",
    "rect",
    "line",
    "polyline",
    "polygon",
    "ellipse",
    "text",
    "defs",
    "use",
    "symbol",
    "lineargradient",
    "radialgradient",
    "stop",
    "clippath",
    "mask",
    "tspan",
    "math",
    "mark",
    "menu",
    "dialog",
    "slot",
    "kbd",
    "samp",
    "var",
    "wbr",
    "bdi",
    "bdo",
    "cite",
    "del",
    "dfn",
    "ins",
    "q",
    "rp",
    "rt",
    "ruby",
    "s",
    "map",
    "area",
    "base",
    "datalist",
    "output",
    "meter",
    "hgroup",
    "search",
    "center",
    "font",
];

const CSS_PROPS: &[&str] = &[
    "align-content",
    "align-items",
    "align-self",
    "animation",
    "aspect-ratio",
    "background",
    "background-color",
    "background-image",
    "background-position",
    "background-repeat",
    "background-size",
    "border",
    "border-bottom",
    "border-color",
    "border-left",
    "border-radius",
    "border-right",
    "border-style",
    "border-top",
    "border-width",
    "bottom",
    "box-shadow",
    "box-sizing",
    "color",
    "column-gap",
    "content",
    "cursor",
    "display",
    "filter",
    "flex",
    "flex-basis",
    "flex-direction",
    "flex-grow",
    "flex-shrink",
    "flex-wrap",
    "float",
    "font",
    "font-family",
    "font-size",
    "font-style",
    "font-weight",
    "gap",
    "grid",
    "grid-area",
    "grid-column",
    "grid-gap",
    "grid-row",
    "grid-template",
    "grid-template-areas",
    "grid-template-columns",
    "grid-template-rows",
    "height",
    "justify-content",
    "justify-items",
    "justify-self",
    "left",
    "letter-spacing",
    "line-height",
    "list-style",
    "margin",
    "margin-bottom",
    "margin-left",
    "margin-right",
    "margin-top",
    "max-height",
    "max-width",
    "min-height",
    "min-width",
    "object-fit",
    "opacity",
    "order",
    "outline",
    "overflow",
    "overflow-x",
    "overflow-y",
    "padding",
    "padding-bottom",
    "padding-left",
    "padding-right",
    "padding-top",
    "pointer-events",
    "position",
    "right",
    "row-gap",
    "text-align",
    "text-decoration",
    "text-overflow",
    "text-transform",
    "top",
    "transform",
    "transition",
    "user-select",
    "vertical-align",
    "visibility",
    "white-space",
    "width",
    "word-break",
    "z-index",
];

// ---------------- langages ----------------
fn language_for(ext: &str) -> Option<(Language, &'static str)> {
    Some(match ext {
        "rs" => (tree_sitter_rust::LANGUAGE.into(), "rust"),
        "js" | "jsx" | "mjs" | "cjs" => (tree_sitter_javascript::LANGUAGE.into(), "js"),
        "ts" => (tree_sitter_typescript::LANGUAGE_TYPESCRIPT.into(), "ts"),
        "tsx" => (tree_sitter_typescript::LANGUAGE_TSX.into(), "ts"),
        "py" => (tree_sitter_python::LANGUAGE.into(), "py"),
        "java" => (tree_sitter_java::LANGUAGE.into(), "java"),
        "css" => (tree_sitter_css::LANGUAGE.into(), "css"),
        "html" | "htm" => (tree_sitter_html::LANGUAGE.into(), "html"),
        _ => return None,
    })
}

struct Ident {
    name: String,
    line: usize,
    col: usize,
    end: usize,
    group: u8,
    next: Option<char>,
    prev_dot: bool,
    receiver: Option<String>,
    first_in_line: bool,
    in_err: bool,
}

fn ccol(lines: &[&str], row: usize, bcol: usize) -> usize {
    let l = lines.get(row).copied().unwrap_or("");
    let mut b = bcol.min(l.len());
    while !l.is_char_boundary(b) {
        b -= 1;
    }
    l[..b].chars().count()
}

pub fn analyze(ext: &str, text: &str) -> Vec<Diag> {
    let Some((lang, k)) = language_for(ext) else {
        return vec![];
    };
    let mut parser = Parser::new();
    if parser.set_language(&lang).is_err() {
        return vec![];
    }
    let Some(tree) = parser.parse(text, None) else {
        return vec![];
    };
    let lines: Vec<&str> = text.split('\n').collect();
    let llen = |r: usize| lines.get(r).map_or(0, |l| l.chars().count());
    let mut out: Vec<Diag> = vec![];
    let mut ids: Vec<Ident> = vec![];
    let mut cursor = tree.walk();
    let mut in_err: Vec<bool> = vec![false];

    'walk: loop {
        let node = cursor.node();
        let parent_err = *in_err.last().unwrap();
        let st = node.start_position();
        let en = node.end_position();

        if node.is_missing() {
            let kind = node.kind();
            let col = ccol(&lines, st.row, st.column);
            let ll = llen(st.row);
            let (c0, c1) = if ll == 0 {
                (0, 1)
            } else if col >= ll {
                (ll - 1, ll)
            } else {
                (col, col + 1)
            };
            let punct = kind.chars().count() <= 2 && !kind.chars().any(|c| c.is_alphanumeric());
            out.push(Diag {
                line: st.row,
                col: c0,
                end_col: c1,
                sev: Sev::Error,
                msg: if punct {
                    format!("Missing `{kind}`")
                } else {
                    format!("Missing {}", kind.replace('_', " "))
                },
                source: "syntax",
                fix: punct.then(|| Fix {
                    title: format!("Insert `{kind}`"),
                    line: st.row,
                    col,
                    end_col: col,
                    text: kind.to_string(),
                }),
            });
        } else if node.is_error() && !parent_err {
            let t = &text[node.byte_range()];
            let snippet: String = t
                .lines()
                .next()
                .unwrap_or("")
                .trim()
                .chars()
                .take(24)
                .collect();
            let c0 = ccol(&lines, st.row, st.column);
            let c1 = if en.row == st.row {
                ccol(&lines, en.row, en.column)
            } else {
                llen(st.row)
            };
            let c1 = c1.max(c0 + 1);
            let msg = if snippet.chars().count() == 1 && ")]}".contains(&snippet) {
                format!("Unmatched `{snippet}` — there is no matching opening bracket")
            } else if snippet.is_empty() {
                "Syntax error".to_string()
            } else {
                format!("Syntax error: unexpected `{snippet}`")
            };
            out.push(Diag {
                line: st.row,
                col: c0,
                end_col: c1,
                sev: Sev::Error,
                msg,
                source: "syntax",
                fix: None,
            });
        }
        let here_err = parent_err || node.is_error();

        // ---- collecte des identifiants (feuilles)
        if node.child_count() == 0 && st.row == en.row {
            let kind = node.kind();
            let group = match kind {
                "identifier" => Some(0u8),
                "property_identifier" | "field_identifier" | "shorthand_property_identifier" => {
                    Some(1)
                }
                "type_identifier" => Some(2),
                _ => None,
            };
            if let Some(group) = group {
                let l = lines.get(st.row).copied().unwrap_or("");
                let (bs, be) = (st.column.min(l.len()), en.column.min(l.len()));
                let before = l.get(..bs).unwrap_or("");
                let after = l.get(be..).unwrap_or("");
                let tb = before.trim_end();
                let prev_dot = tb.ends_with('.');
                let receiver = prev_dot.then(|| {
                    let r: String = tb[..tb.len() - 1]
                        .chars()
                        .rev()
                        .take_while(|c| c.is_alphanumeric() || *c == '_' || *c == '$')
                        .collect::<Vec<_>>()
                        .into_iter()
                        .rev()
                        .collect();
                    r
                });
                ids.push(Ident {
                    name: text[node.byte_range()].to_string(),
                    line: st.row,
                    col: ccol(&lines, st.row, st.column),
                    end: ccol(&lines, en.row, en.column),
                    group,
                    next: after.chars().next(),
                    prev_dot,
                    receiver,
                    first_in_line: before.trim().is_empty(),
                    in_err: here_err,
                });
            } else if k == "html" && kind == "tag_name" {
                let name = text[node.byte_range()].to_lowercase();
                if !name.contains('-') && !name.contains(':') && !HTML_TAGS.contains(&name.as_str())
                {
                    if let Some(best) = closest(&name, HTML_TAGS) {
                        let (c0, c1) = (
                            ccol(&lines, st.row, st.column),
                            ccol(&lines, en.row, en.column),
                        );
                        out.push(Diag {
                            line: st.row,
                            col: c0,
                            end_col: c1,
                            sev: Sev::Warning,
                            msg: format!("Unknown HTML tag `<{name}>` — did you mean `<{best}>`?"),
                            source: "typo",
                            fix: Some(Fix {
                                title: format!("Change to `{best}`"),
                                line: st.row,
                                col: c0,
                                end_col: c1,
                                text: best.into(),
                            }),
                        });
                    }
                }
            } else if k == "css" && kind == "property_name" {
                let name = &text[node.byte_range()];
                if !name.starts_with('-') && !CSS_PROPS.contains(&name) {
                    if let Some(best) = closest(name, CSS_PROPS) {
                        let (c0, c1) = (
                            ccol(&lines, st.row, st.column),
                            ccol(&lines, en.row, en.column),
                        );
                        out.push(Diag {
                            line: st.row,
                            col: c0,
                            end_col: c1,
                            sev: Sev::Warning,
                            msg: format!("Unknown CSS property `{name}` — did you mean `{best}`?"),
                            source: "typo",
                            fix: Some(Fix {
                                title: format!("Change to `{best}`"),
                                line: st.row,
                                col: c0,
                                end_col: c1,
                                text: best.into(),
                            }),
                        });
                    }
                }
            }
        }

        // ---- erreurs de logique courantes
        if matches!(k, "js" | "ts" | "java") {
            if node.kind() == "assignment_expression" {
                let cond = node
                    .parent()
                    .filter(|p| p.kind() == "parenthesized_expression")
                    .and_then(|p| p.parent())
                    .map_or(false, |pp| {
                        matches!(
                            pp.kind(),
                            "if_statement" | "while_statement" | "do_statement"
                        )
                    });
                if cond {
                    if let Some(op) = (0..node.child_count())
                        .filter_map(|i| node.child(i as u32))
                        .find(|c| c.kind() == "=")
                    {
                        let (c0, c1) = (
                            ccol(&lines, op.start_position().row, op.start_position().column),
                            ccol(&lines, op.end_position().row, op.end_position().column),
                        );
                        let eq = if k == "java" { "==" } else { "===" };
                        out.push(Diag {
                            line: op.start_position().row,
                            col: c0,
                            end_col: c1,
                            sev: Sev::Warning,
                            msg: "Assignment inside a condition — did you mean a comparison?"
                                .into(),
                            source: "logic",
                            fix: Some(Fix {
                                title: format!("Change `=` to `{eq}`"),
                                line: op.start_position().row,
                                col: c0,
                                end_col: c1,
                                text: eq.into(),
                            }),
                        });
                    }
                }
            }
            if k != "java" && node.kind() == "binary_expression" {
                if let Some(op) = (0..node.child_count())
                    .filter_map(|i| node.child(i as u32))
                    .find(|c| c.kind() == "==" || c.kind() == "!=")
                {
                    let strict = if op.kind() == "==" { "===" } else { "!==" };
                    let (r, c0, c1) = (
                        op.start_position().row,
                        ccol(&lines, op.start_position().row, op.start_position().column),
                        ccol(&lines, op.end_position().row, op.end_position().column),
                    );
                    out.push(Diag {
                        line: r,
                        col: c0,
                        end_col: c1,
                        sev: Sev::Info,
                        msg: format!("Loose comparison `{}` — prefer `{strict}`", op.kind()),
                        source: "logic",
                        fix: Some(Fix {
                            title: format!("Use `{strict}`"),
                            line: r,
                            col: c0,
                            end_col: c1,
                            text: strict.into(),
                        }),
                    });
                }
            }
        }

        if node.child_count() > 0 && cursor.goto_first_child() {
            in_err.push(here_err);
            continue;
        }
        loop {
            if cursor.goto_next_sibling() {
                break;
            }
            if !cursor.goto_parent() {
                break 'walk;
            }
            in_err.pop();
        }
    }

    typo_pass(k, &ids, &mut out);
    out.sort_by_key(|d| (d.line, d.col));
    out.dedup_by_key(|d| (d.line, d.col, d.msg.clone()));
    out.truncate(500);
    out
}

fn typo_pass(k: &str, ids: &[Ident], out: &mut Vec<Diag>) {
    let mut counts: HashMap<(u8, &str), usize> = HashMap::new();
    for i in ids {
        *counts.entry((i.group, i.name.as_str())).or_default() += 1;
    }
    let mut done: HashSet<(usize, usize)> = HashSet::new();
    let mk = |i: &Ident, msg: String, sev: Sev, best: &str| Diag {
        line: i.line,
        col: i.col,
        end_col: i.end,
        sev,
        msg,
        source: "typo",
        fix: Some(Fix {
            title: format!("Rename to `{best}`"),
            line: i.line,
            col: i.col,
            end_col: i.end,
            text: best.to_string(),
        }),
    };
    let kws: Vec<&str> = keywords(k)
        .iter()
        .copied()
        .filter(|w| w.len() >= 3)
        .collect();
    let paren_kws = ["if", "for", "while", "switch", "catch", "elif", "with"];

    for i in ids {
        if i.name.chars().count() < 2 {
            continue;
        }
        let n = counts
            .get(&(i.group, i.name.as_str()))
            .copied()
            .unwrap_or(0);

        // API connue : console.lg, Math.flor, System.out.printn …
        if i.prev_dot {
            if let Some(ms) = i.receiver.as_deref().and_then(|r| members(k, r)) {
                if !ms.contains(&i.name.as_str()) {
                    if let Some(best) = closest(&i.name, ms) {
                        let r = i.receiver.clone().unwrap_or_default();
                        out.push(mk(
                            i,
                            format!(
                                "`{r}.{}` does not exist — did you mean `{r}.{best}`?",
                                i.name
                            ),
                            Sev::Warning,
                            best,
                        ));
                        done.insert((i.line, i.col));
                    }
                }
            }
            continue;
        }
        if i.name.chars().count() < 3 || i.group != 0 || n != 1 {
            continue;
        }

        // macros Rust : printl!(…)
        if k == "rust" && i.next == Some('!') {
            if !RS_MACROS.contains(&i.name.as_str()) {
                if let Some(best) = closest(&i.name, RS_MACROS) {
                    out.push(mk(
                        i,
                        format!("Unknown macro `{}!` — did you mean `{best}!`?", i.name),
                        Sev::Error,
                        best,
                    ));
                    done.insert((i.line, i.col));
                }
            }
            continue;
        }
        // mot-clé mal écrit en début d'instruction
        if (i.first_in_line || i.in_err)
            && !kws.contains(&i.name.as_str())
            && (i.next != Some('(') || kws.iter().any(|w| paren_kws.contains(w)))
        {
            let cands: Vec<&str> = if i.next == Some('(') {
                kws.iter()
                    .copied()
                    .filter(|w| paren_kws.contains(w) || *w == "function" || *w == "return")
                    .collect()
            } else {
                kws.clone()
            };
            if let Some(best) = closest(&i.name, &cands) {
                out.push(mk(
                    i,
                    format!("`{}` is not a keyword — did you mean `{best}`?", i.name),
                    Sev::Warning,
                    best,
                ));
                done.insert((i.line, i.col));
                continue;
            }
        }
        // fonction / objet global mal écrit
        if matches!(i.next, Some('(') | Some('.')) {
            let g = globals(k);
            if !g.contains(&i.name.as_str()) {
                if let Some(best) = closest(&i.name, g) {
                    out.push(mk(
                        i,
                        format!("Unknown name `{}` — did you mean `{best}`?", i.name),
                        Sev::Warning,
                        best,
                    ));
                    done.insert((i.line, i.col));
                }
            }
        }
    }

    // nom utilisé une seule fois, quasi identique à un nom utilisé ailleurs
    let mut by_group: [Vec<(&str, usize)>; 3] = [vec![], vec![], vec![]];
    for ((g, name), c) in &counts {
        if *c >= 2 {
            by_group[*g as usize].push((name, *c));
        }
    }
    let singles = ids
        .iter()
        .filter(|i| counts.get(&(i.group, i.name.as_str())) == Some(&1))
        .count();
    let multis: usize = by_group.iter().map(|v| v.len()).sum();
    if singles.saturating_mul(multis) > 4_000_000 {
        return;
    }
    for i in ids {
        let len = i.name.chars().count();
        if len < 4
            || i.prev_dot && len < 6
            || done.contains(&(i.line, i.col))
            || counts.get(&(i.group, i.name.as_str())) != Some(&1)
        {
            continue;
        }
        let a: Vec<char> = i.name.chars().collect();
        let th = threshold(len);
        let mut best: Option<(usize, usize, &str)> = None;
        for (m, c) in &by_group[i.group as usize] {
            let b: Vec<char> = m.chars().collect();
            if a.len().abs_diff(b.len()) > th || i.name.eq_ignore_ascii_case(m) {
                continue;
            }
            if a.len() == b.len()
                && a.iter()
                    .zip(&b)
                    .filter(|(x, y)| x != y)
                    .all(|(x, y)| x.is_ascii_digit() && y.is_ascii_digit())
            {
                continue; // x1 / x2
            }
            let plural =
                |s: &str, t: &str| t.strip_prefix(s).map_or(false, |r| r == "s" || r == "es");
            if plural(&i.name, m) || plural(m, &i.name) {
                continue; // item / items
            }
            if let Some(d) = edit_distance(&a, &b, th) {
                if d > 0
                    && best.map_or(true, |(bd, bc, _)| {
                        (d, std::cmp::Reverse(*c)) < (bd, std::cmp::Reverse(bc))
                    })
                {
                    best = Some((d, *c, m));
                }
            }
        }
        if let Some((_, _, m)) = best {
            out.push(mk(
                i,
                format!(
                    "`{}` is used only once — possible typo, did you mean `{m}`?",
                    i.name
                ),
                Sev::Info,
                m,
            ));
        }
    }
}

#[allow(dead_code)]
fn _unused(_: Node) {}

#[cfg(test)]
mod tests {
    use super::*;

    fn msgs(ext: &str, code: &str) -> Vec<String> {
        analyze(ext, code)
            .into_iter()
            .map(|d| format!("{}:{} {}", d.line, d.col, d.msg))
            .collect()
    }

    #[test]
    fn js_keyword_and_api_typos() {
        let m = msgs(
            "js",
            "fucntion foo() {\n  return 1;\n}\nconsol.log(foo());\nconsole.lg(foo());\n",
        );
        let all = m.join("\n");
        assert!(all.contains("did you mean `function`"), "{all}");
        assert!(all.contains("console.log"), "{all}");
    }

    #[test]
    fn js_identifier_typo_and_logic() {
        let m = msgs("js", "const userName = 'a';\nconsole.log(userName, userName);\nconsole.log(userNmae);\nif (userName = 'b') { }\nif (userName == 'c') { }\n").join("\n");
        assert!(m.contains("did you mean `userName`"), "{m}");
        assert!(m.contains("Assignment inside a condition"), "{m}");
        assert!(m.contains("prefer `===`"), "{m}");
    }

    #[test]
    fn syntax_errors() {
        let m = msgs("rs", "fn main() {\n    let x = (1 + 2;\n}\n").join("\n");
        assert!(!m.is_empty(), "syntax error expected");
        let m = msgs("py", "def f(:\n    pass\n").join("\n");
        assert!(m.contains("Syntax error") || m.contains("Missing"), "{m}");
        let m = msgs("java", "class A { void f() { int x = 1 } }").join("\n");
        assert!(m.contains("Missing `;`"), "{m}");
    }

    #[test]
    fn rust_macro_and_css() {
        let m = msgs("rs", "fn main() {\n    printl!(\"hi\");\n}\n").join("\n");
        assert!(m.contains("println!"), "{m}");
        let m = msgs("css", ".a {\n  colr: red;\n}\n").join("\n");
        assert!(m.contains("`color`"), "{m}");
    }

    #[test]
    fn html_errors_and_typos() {
        let m = msgs("html", "<div>\n  <dvi>hello</dvi>\n  <span>text\n</div>\n").join("\n");
        assert!(m.contains("<div>"), "{m}");
        let clean = msgs("html", "<!doctype html>\n<html>\n<head><title>x</title></head>\n<body><div class=\"a\"><p>hi</p></div></body>\n</html>\n");
        assert!(clean.is_empty(), "{clean:?}");
    }

    #[test]
    fn clean_code_has_no_noise() {
        assert!(msgs("rs", "fn add(a: i32, b: i32) -> i32 {\n    a + b\n}\n").is_empty());
        assert!(msgs(
            "py",
            "def add(a, b):\n    return a + b\n\nprint(add(1, 2))\n"
        )
        .is_empty());
    }
}
