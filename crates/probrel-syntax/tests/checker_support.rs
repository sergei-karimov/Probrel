//! API the type checker (plan 2) relies on: `parse_type`, `with_big_stack`,
//! warnings and secondary labels in diagnostics, spans of constructor and type
//! names.

use probrel_syntax::ast::{PatternKind, StmtKind, TopLevel, TypeKind};
use probrel_syntax::{Diagnostic, Severity, Span, parse, parse_type, with_big_stack};

#[test]
fn parse_type_reads_one_whole_type() {
    let ty = parse_type("(List<A>, (A) -> B) -> List<B>").expect("valid type");
    let TypeKind::Fn { params, ret } = ty.kind else {
        panic!("expected a function type, got {ty:?}");
    };
    assert_eq!(params.len(), 2);
    assert!(
        matches!(&ret.kind, TypeKind::Named { name, args } if name.name == "List" && args.len() == 1)
    );
}

#[test]
fn parse_type_rejects_trailing_input_and_broken_types() {
    let trailing = parse_type("Int Bool").expect_err("two types");
    assert_eq!(trailing[0].code, "P0010");
    assert!(trailing[0].message.contains("конец типа"), "{trailing:?}");
    let broken = parse_type("List<").expect_err("unfinished type");
    assert_eq!(broken[0].code, "P0010");
}

#[test]
fn with_big_stack_runs_deep_recursion_and_returns_the_result() {
    fn depth(n: u32) -> u32 {
        let pad = [n; 64]; // make each frame big enough to matter
        if n == 0 { pad[0] } else { depth(n - 1) + 1 }
    }
    assert_eq!(with_big_stack(|| depth(20_000)), 20_000);
}

#[test]
fn with_big_stack_keeps_the_original_panic_payload() {
    let caught = std::panic::catch_unwind(|| with_big_stack(|| panic!("исходная паника")))
        .expect_err("must panic");
    assert_eq!(caught.downcast_ref::<&str>(), Some(&"исходная паника"));
}

#[test]
fn constructor_and_type_names_carry_their_own_spans() {
    let src = "let p: List<Int> = xs\nlet Pair(a, b) = q";
    let r = parse(src);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let TopLevel::Stmt(first) = &r.program.items[0] else {
        panic!()
    };
    let StmtKind::Let { ty: Some(ty), .. } = &first.kind else {
        panic!()
    };
    let TypeKind::Named { name, .. } = &ty.kind else {
        panic!()
    };
    assert_eq!((name.name.as_str(), name.span), ("List", Span::new(7, 11)));
    let TopLevel::Stmt(second) = &r.program.items[1] else {
        panic!()
    };
    let StmtKind::Let { pat, .. } = &second.kind else {
        panic!()
    };
    let PatternKind::Ctor { name, .. } = &pat.kind else {
        panic!()
    };
    assert_eq!((name.name.as_str(), name.span), ("Pair", Span::new(26, 30)));
}

#[test]
fn diagnostics_default_to_errors_and_warnings_render_as_warnings() {
    let src = "let x = 1\n";
    let error = Diagnostic::new("P0201", "плохо", Span::new(4, 5));
    assert_eq!(error.severity, Severity::Error);
    assert!(error.is_error());
    let warning = Diagnostic::warning("P0402", "ветка недостижима", Span::new(4, 5));
    assert!(!warning.is_error());
    let out = warning.render("m.probrel", src, false);
    assert!(out.contains("[P0402] Warning: ветка недостижима"), "{out}");
}

#[test]
fn secondary_labels_are_rendered_with_their_messages() {
    let src = "fn f(x: Float) -> Float { 1 }\n";
    let d = Diagnostic::new("P0201", "ожидался `Float`, найден `Int`", Span::new(26, 27))
        .with_label(Span::new(18, 23), "так объявлен тип результата");
    let out = d.render("m.probrel", src, false);
    assert!(out.contains("ожидался `Float`, найден `Int`"), "{out}");
    assert!(out.contains("так объявлен тип результата"), "{out}");
}
