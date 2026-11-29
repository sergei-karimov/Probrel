//! Patterns are checked against the type they match (spec § 6.2).
//! Exhaustiveness and refutability are checked later, on HIR (§ 7).

use probrel_syntax::Diagnostic;
use probrel_syntax::ast::{self, PatternKind};

use super::expr::lit_ty;
use super::{Checker, R, closest};
use crate::codes;
use crate::hir;
use crate::prelude::{OPTION_ENUM, SOME_TAG};
use crate::ty::{Scheme, Ty};

impl Checker {
    /// Checks `p` against `expected`, binding its names in the current scope.
    pub fn pattern(&mut self, p: &ast::Pattern, expected: &Ty) -> R<hir::Pattern> {
        let span = p.span;
        let kind = match &p.kind {
            PatternKind::Wildcard => hir::PatternKind::Wildcard,
            PatternKind::Var(name) => {
                hir::PatternKind::Bind(self.bind_local(name, Scheme::mono(expected.clone()), span))
            }
            PatternKind::Lit(l) => {
                self.unify_at(expected, &lit_ty(l), span, &None)?;
                hir::PatternKind::Lit(l.clone())
            }
            PatternKind::Ctor { name, args } => {
                if let Some(&en) = self.enum_ids.get(&name.name)
                    && self.enums[en as usize].record_fields().is_some()
                {
                    return Err(self.error(Diagnostic::new(
                        codes::RECORD_POSITIONAL,
                        format!("запись `{}` не имеет позиционного конструктора; используйте `{}` {{ ... }}", name.name, name.name),
                        name.span,
                    )));
                }
                let Some(&(en, tag)) = self.ctors.get(&name.name) else {
                    let mut d = Diagnostic::new(
                        codes::UNKNOWN_NAME,
                        format!("неизвестный конструктор `{}`", name.name),
                        name.span,
                    );
                    if let Some(hint) = closest(&name.name, self.ctors.keys().map(String::as_str)) {
                        d = d.with_note(format!("возможно, имелось в виду `{hint}`"));
                    }
                    return Err(self.error(d));
                };
                let fields = if en == OPTION_ENUM {
                    let t = self.fresh();
                    self.unify_at(expected, &Ty::option(t.clone()), name.span, &None)?;
                    if tag == SOME_TAG { vec![t] } else { Vec::new() }
                } else {
                    self.unify_at(expected, &Ty::Enum(en), name.span, &None)?;
                    self.enums[en as usize].variants[tag as usize]
                        .fields
                        .clone()
                };
                if fields.len() != args.len() {
                    let d = Diagnostic::new(
                        codes::ARG_COUNT,
                        format!(
                            "у конструктора `{}` полей: {}, в образце: {}",
                            name.name,
                            fields.len(),
                            args.len()
                        ),
                        span,
                    );
                    return Err(self.error(d));
                }
                let args = args
                    .iter()
                    .zip(&fields)
                    .map(|(a, f)| self.pattern(a, f))
                    .collect::<R<Vec<_>>>()?;
                hir::PatternKind::Ctor(en, tag, args)
            }
            PatternKind::Tuple(ps) => {
                let elems: Vec<Ty> = ps.iter().map(|_| self.fresh()).collect();
                self.unify_at(expected, &Ty::Tuple(elems.clone()), span, &None)?;
                let ps = ps
                    .iter()
                    .zip(&elems)
                    .map(|(a, t)| self.pattern(a, t))
                    .collect::<R<Vec<_>>>()?;
                hir::PatternKind::Tuple(ps)
            }
        };
        Ok(hir::Pattern {
            kind,
            ty: expected.clone(),
            span,
        })
    }
}
