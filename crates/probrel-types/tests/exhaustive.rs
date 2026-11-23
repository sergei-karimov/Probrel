//! Exhaustiveness (K0401), unreachable arms (K0402, a warning) and
//! refutable `let`/`for` patterns (K0403) — spec § 7.

mod common;
use common::diags;

#[test]
fn a_missing_enum_variant_is_named() {
    insta::assert_snapshot!(diags("enum R { A, B, C }\nlet x = A\nlet n = match x { A => 1, B => 2 }"), @"K0401 `match` не покрывает все случаи: например, `C` @37..63");
}

#[test]
fn a_missing_bool_is_named() {
    insta::assert_snapshot!(diags("let n = match true { true => 1 }"), @"K0401 `match` не покрывает все случаи: например, `false` @8..32");
}

#[test]
fn nested_tuples_produce_a_concrete_witness() {
    insta::assert_snapshot!(diags("enum R { A, B, C }\nlet n = match (A, true) { (A, _) => 1, (B, true) => 2, (C, _) => 3 }"), @"K0401 `match` не покрывает все случаи: например, `(B, false)` @27..87");
}

#[test]
fn literals_of_infinite_types_need_a_catch_all() {
    insta::assert_snapshot!(diags("let s = match 3 { 1 => \"a\", 2 => \"b\" }"), @"K0401 `match` не покрывает все случаи: например, `_` @8..38");
    insta::assert_snapshot!(diags("let f = |p| match p { (0, _) => 1, (_, \"x\") => 2 }"), @"K0401 `match` не покрывает все случаи: например, `(_, _)` @12..50");
}

#[test]
fn types_fixed_after_the_match_are_used() {
    insta::assert_snapshot!(diags("fn g(b: Bool) -> Int {\n    let h = |x| match x { true => 1 }\n    h(b)\n}"), @"K0401 `match` не покрывает все случаи: например, `false` @39..60");
}

#[test]
fn unreachable_arms_are_warnings_only() {
    insta::assert_snapshot!(diags("enum R { A, B }\nlet x = A\nlet n = match x { _ => 1, A => 2 }\nlet m = match x { A => 1, A => 2, _ => 3 }"), @r"
    warning K0402 ветка никогда не выполнится: предыдущие ветки покрывают все её значения @52..53
    warning K0402 ветка никогда не выполнится: предыдущие ветки покрывают все её значения @87..88
    ");
}

#[test]
fn refutable_let_and_for_patterns_are_rejected() {
    insta::assert_snapshot!(diags("let (a, true) = (1, false)"), @"K0403 образец в `let` может не совпасть: например, `(_, false)` @4..13");
    insta::assert_snapshot!(diags("enum Obs { Call(Int), Quiet }\nfor Call(n) in [Quiet] { print(n) }"), @"K0403 образец в `for` может не совпасть: например, `Quiet` @34..41");
}

#[test]
fn irrefutable_and_exhaustive_patterns_are_accepted() {
    insta::assert_snapshot!(diags("enum W { Wrap(Int) }\nlet (a, ()) = (1, ())\nlet Wrap(v) = Wrap(1)\nlet k = match (true, Wrap(2)) { (true, Wrap(n)) => n, (false, _) => 0 }"), @"");
}

#[test]
fn an_earlier_error_does_not_cascade_into_pattern_checks() {
    insta::assert_snapshot!(diags("let x = undefined_name\nlet n = match x { 1 => 1, 2 => 2 }\nlet (a, b) = x"), @"K0101 неизвестное имя `undefined_name` @8..22");
}

#[test]
fn an_enum_with_a_broken_field_type_does_not_cascade() {
    insta::assert_snapshot!(diags("enum Bad { V(Nope), W }\nlet b = W\nlet n = match b { W => 2 }"), @"K0103 неизвестный тип `Nope` @13..17");
}

/// `Some(_)` after `Some(None)` and `Some(Some(_))` is unreachable: the payload's
/// own constructors come from the `Option` parameter, not from the enum table
/// (stage-1 spec § 3.1).
#[test]
fn option_payload_constructors_make_a_later_arm_unreachable() {
    insta::assert_snapshot!(diags("fn f(o: Option<Option<Int>>) -> Int {\n    match o {\n        Some(None) => 0\n        Some(Some(_)) => 1\n        Some(_) => 2\n        None => 3\n    }\n}"), @"warning K0402 ветка никогда не выполнится: предыдущие ветки покрывают все её значения @111..118");
}

/// `Some(nope)` reports the unknown name once and no spurious K0401. Like
/// `List`, `Option` needs no arm in `contains_error`: unifying with an error
/// type binds nothing, so `Option(Error)` never forms.
#[test]
fn an_option_of_an_error_type_does_not_cascade() {
    insta::assert_snapshot!(diags("let o = Some(nope)\nlet n = match o { Some(x) => 1 }"), @r"
    K0101 неизвестное имя `nope` @13..17
      note: возможно, имелось в виду `None`
    ");
}
