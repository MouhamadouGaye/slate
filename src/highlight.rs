//! Coloration syntaxique par fenêtre visible : fonctionne sur des fichiers de n'importe quelle taille.
//! Des points de reprise (ParseState) sont mémorisés toutes les STEP lignes ; si on saute très loin,
//! on repart d'un état neuf (coloration approchée plutôt que blocage).
use crate::theme::Kind;
use syntect::parsing::{ParseState, Scope, ScopeStack, SyntaxReference, SyntaxSet};

pub const STEP: usize = 256;
const MAX_GAP: usize = 20_000;
const MAX_LINE: usize = 20_000;

pub type Seg = (usize, usize, Kind);

#[derive(Default)]
pub struct HlCache {
    cps: Vec<(ParseState, ScopeStack)>,
    token: String,
}

impl HlCache {
    pub fn invalidate_from(&mut self, line: usize) {
        self.cps.truncate(line / STEP + 1);
    }
    pub fn reset(&mut self) {
        self.cps.clear();
    }
}

pub struct Hl {
    ss: SyntaxSet,
    comment: Scope,
    string: Scope,
    table: Vec<(Scope, Kind)>,
}

impl Hl {
    pub fn new() -> Self {
        let sc = |s: &str| Scope::new(s).unwrap();
        let t = |s: &str, k: Kind| (sc(s), k);
        Hl {
            ss: SyntaxSet::load_defaults_newlines(),
            comment: sc("comment"),
            string: sc("string"),
            table: vec![
                t("constant.numeric", Kind::Number),
                t("constant.language", Kind::Const),
                t("constant.character", Kind::Const),
                t("support.constant", Kind::Const),
                t("constant", Kind::Const),
                t("keyword.operator", Kind::Punct),
                t("keyword", Kind::Keyword),
                t("storage", Kind::Keyword),
                t("variable.language", Kind::Keyword),
                t("entity.name.function", Kind::Func),
                t("support.function", Kind::Func),
                t("variable.function", Kind::Func),
                t("entity.name.type", Kind::Type),
                t("entity.name.class", Kind::Type),
                t("entity.name.struct", Kind::Type),
                t("entity.name.enum", Kind::Type),
                t("entity.name.trait", Kind::Type),
                t("entity.other.inherited-class", Kind::Type),
                t("support.type", Kind::Type),
                t("support.class", Kind::Type),
                t("variable.parameter", Kind::Param),
                t("entity.name.tag", Kind::Tag),
                t("entity.other.attribute-name", Kind::Attr),
                t("support.type.property-name", Kind::Attr),
                t("punctuation", Kind::Punct),
            ],
        }
    }

    pub fn syntax(&self, token: &str) -> Option<&SyntaxReference> {
        self.ss.find_syntax_by_extension(token)
    }

    fn kind(&self, stack: &ScopeStack) -> Kind {
        let sl = stack.as_slice();
        if sl.iter().any(|s| self.comment.is_prefix_of(*s)) {
            return Kind::Comment;
        }
        if sl.iter().any(|s| self.string.is_prefix_of(*s)) {
            return Kind::Str;
        }
        for s in sl.iter().rev() {
            for (pat, k) in &self.table {
                if pat.is_prefix_of(*s) {
                    return *k;
                }
            }
        }
        Kind::Plain
    }

    fn advance(&self, st: &mut (ParseState, ScopeStack), line: &str) {
        if line.len() > MAX_LINE {
            return;
        }
        if let Ok(ops) = st.0.parse_line(&format!("{line}\n"), &self.ss) {
            for (_, op) in ops {
                let _ = st.1.apply(&op);
            }
        }
    }

    fn segments(&self, st: &mut (ParseState, ScopeStack), line: &str) -> Vec<Seg> {
        if line.len() > MAX_LINE {
            return vec![];
        }
        let Ok(ops) = st.0.parse_line(&format!("{line}\n"), &self.ss) else {
            return vec![];
        };
        let mut out = vec![];
        let mut last = 0usize;
        let push = |out: &mut Vec<Seg>, a: usize, b: usize, k: Kind| {
            let mut k = k;
            if k == Kind::Punct && line[a..b].chars().all(|c| c.is_alphabetic()) {
                k = Kind::Keyword; // opérateurs « mots » : new, typeof, in…
            }
            out.push((a, b, k));
        };
        for (pos, op) in ops {
            let pos = pos.min(line.len());
            if pos > last {
                let k = self.kind(&st.1);
                push(&mut out, last, pos, k);
                last = pos;
            }
            let _ = st.1.apply(&op);
        }
        if last < line.len() {
            let k = self.kind(&st.1);
            push(&mut out, last, line.len(), k);
        }
        out
    }

    /// Segments colorés des lignes [first, first+n).
    pub fn window(
        &self,
        cache: &mut HlCache,
        token: &str,
        lines: &[String],
        first: usize,
        n: usize,
    ) -> Vec<Vec<Seg>> {
        let end = (first + n).min(lines.len());
        let Some(syn) = self.syntax(token) else {
            return vec![vec![]; end.saturating_sub(first)];
        };
        if cache.token != token {
            cache.cps.clear();
            cache.token = token.to_string();
        }
        if cache.cps.is_empty() {
            cache.cps.push((ParseState::new(syn), ScopeStack::new()));
        }
        let target = first / STEP;
        let (mut state, start) = if cache.cps.len() > target {
            (cache.cps[target].clone(), target * STEP)
        } else {
            let last = cache.cps.len() - 1;
            if first.saturating_sub(last * STEP) > MAX_GAP {
                ((ParseState::new(syn), ScopeStack::new()), first)
            } else {
                let mut st = cache.cps[last].clone();
                let mut l = last * STEP;
                while cache.cps.len() <= target {
                    for _ in 0..STEP {
                        if l < lines.len() {
                            self.advance(&mut st, &lines[l]);
                        }
                        l += 1;
                    }
                    cache.cps.push(st.clone());
                }
                (cache.cps[target].clone(), target * STEP)
            }
        };
        let mut out = Vec::with_capacity(n);
        for l in start..end {
            if l < first {
                self.advance(&mut state, &lines[l]);
            } else {
                out.push(self.segments(&mut state, &lines[l]));
            }
        }
        out
    }
}
