//! Helpers shared by the type checker's integration tests.

#![allow(dead_code)]

use probrel_syntax::parse;
use probrel_types::check;
use probrel_types::hir_print::program_to_sexpr;

/// Parses and checks `src`, requires no diagnostics at all, returns HIR.
pub fn hir(src: &str) -> String {
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        parsed.diagnostics
    );
    let r = check(&parsed.program);
    assert!(r.diagnostics.is_empty(), "check: {:#?}", r.diagnostics);
    program_to_sexpr(&r.hir.expect("no errors, so HIR exists"))
}

/// Parses (without errors) and checks `src`; renders every diagnostic as
/// `CODE message @start..end` plus indented labels and notes.
pub fn diags(src: &str) -> String {
    let parsed = parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        parsed.diagnostics
    );
    let r = check(&parsed.program);
    let has_error = r.diagnostics.iter().any(|d| d.is_error());
    assert_eq!(
        r.hir.is_none(),
        has_error,
        "HIR must exist exactly when there are no errors"
    );
    let mut lines = Vec::new();
    for d in &r.diagnostics {
        let level = if d.is_error() { "" } else { "warning " };
        lines.push(format!(
            "{level}{} {} @{}..{}",
            d.code, d.message, d.span.start, d.span.end
        ));
        for (s, m) in &d.labels {
            lines.push(format!("  label @{}..{}: {m}", s.start, s.end));
        }
        for n in &d.notes {
            lines.push(format!("  note: {n}"));
        }
    }
    lines.join("\n")
}
