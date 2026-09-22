//! Name resolution, type inference and effect checking for Kestrel
//! (plan-2 spec: `docs/superpowers/specs/2026-09-22-kestrel-plan-2-types-design.md`).

pub mod annot;
pub mod codes;
mod exhaustive;
mod finish;
pub mod hir;
pub mod hir_print;
mod infer;
pub mod prelude;
pub mod ty;
pub mod unify;

use kestrel_syntax::ast::Program;
use kestrel_syntax::{Diagnostic, with_big_stack};

pub struct CheckResult {
    /// `Some` exactly when no error was reported (warnings are allowed).
    pub hir: Option<hir::Program>,
    pub diagnostics: Vec<Diagnostic>,
}

/// Resolves names, infers and checks types and effects of a parsed program.
/// Runs on a big stack: the AST may be up to 1024 levels deep.
pub fn check(program: &Program) -> CheckResult {
    with_big_stack(|| {
        let mut checker = infer::Checker::new();
        let hir = checker.check_program(program);
        let failed = checker.diags.iter().any(Diagnostic::is_error);
        CheckResult {
            hir: (!failed).then_some(hir),
            diagnostics: checker.diags,
        }
    })
}
