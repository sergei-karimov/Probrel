use std::collections::{HashMap, HashSet};

use kestrel_syntax::ast::{TopLevel, TypeExpr};
use kestrel_syntax::{Span, parse, parse_type};
use kestrel_types::annot::{TypeScope, lower_type};
use kestrel_types::prelude::{BuiltinKind, PRELUDE_SRC, builtins};
use kestrel_types::ty::{GenInfo, Ty, TyNames, TyPrinter};
use kestrel_types::unify::Unifier;

fn strategy() -> HashMap<String, u32> {
    HashMap::from([("Strategy".to_string(), 0)])
}

fn ty(src: &str) -> TypeExpr {
    parse_type(src).expect("valid type syntax")
}

#[test]
fn the_prelude_enum_source_parses() {
    let r = parse(PRELUDE_SRC);
    assert!(r.diagnostics.is_empty(), "{:#?}", r.diagnostics);
    let [TopLevel::Enum(strategy), TopLevel::Enum(option)] = r.program.items.as_slice() else {
        panic!("expected exactly two enums: Strategy, Option");
    };
    assert_eq!(strategy.name.name, "Strategy");
    assert_eq!(option.name.name, "Option");
    // `None` first: canonical tables list it before `Some` (stage-1 spec § 3).
    let option_variants: Vec<&str> = option
        .variants
        .iter()
        .map(|v| v.name.name.as_str())
        .collect();
    assert_eq!(option_variants, ["None", "Some"]);
    let variants: Vec<&str> = strategy
        .variants
        .iter()
        .map(|v| v.name.name.as_str())
        .collect();
    assert_eq!(
        variants,
        ["Forward", "Enumerate", "Importance", "MH", "SMC"]
    );
}

#[test]
fn every_builtin_signature_builds_and_names_are_unique() {
    let all = builtins(&strategy());
    let names: HashSet<&str> = all.iter().map(|b| b.name).collect();
    assert_eq!(names.len(), all.len(), "duplicate builtin name");
    assert_eq!(all.len(), 66);
}

#[test]
fn builtin_kinds_and_num_generics_follow_the_table() {
    let all = builtins(&strategy());
    let find = |n: &str| all.iter().find(|b| b.name == n).unwrap();
    for effect in ["sample", "observe", "factor", "condition"] {
        assert_eq!(find(effect).kind, BuiltinKind::Effect, "{effect}");
    }
    assert_eq!(find("pi").kind, BuiltinKind::Constant);
    assert_eq!(find("pi").scheme.ty, Ty::Float);
    assert_eq!(find("mean").scheme.gens, vec![(0, GenInfo { num: true })]);
    assert_eq!(find("map").scheme.gens.len(), 2);
    assert_eq!(
        find("infer").scheme.ty,
        Ty::func(
            vec![Ty::Enum(0), Ty::model(Ty::Gen(0))],
            Ty::dist(Ty::Gen(0)),
        )
    );
}

#[test]
fn builtin_signatures_print_back_in_kestrel_syntax() {
    let all = builtins(&strategy());
    let u = Unifier::new();
    let enums = vec!["Strategy".to_string()];
    let gens = HashMap::from([(0, "A".to_string()), (1, "B".to_string())]);
    let mut p = TyPrinter::new(
        &u,
        TyNames {
            enums: &enums,
            gens: &gens,
        },
    );
    let find = |n: &str| all.iter().find(|b| b.name == n).unwrap();
    assert_eq!(
        p.print(&find("fold").scheme.ty),
        "(List<A>, B, (B, A) -> B) -> B"
    );
    assert_eq!(
        p.print(&find("Categorical").scheme.ty),
        "(List<(A, Float)>) -> Dist<A>"
    );
}

#[test]
fn annotations_resolve_builtin_types_enums_and_generics() {
    let enums = strategy();
    let gens = HashMap::from([("T".to_string(), 3)]);
    let scope = TypeScope {
        enums: &enums,
        gens: &gens,
    };
    assert_eq!(
        lower_type(&ty("(List<T>, Strategy) -> Dist<(Int, Bool)>"), &scope).unwrap(),
        Ty::func(
            vec![Ty::list(Ty::Gen(3)), Ty::Enum(0)],
            Ty::dist(Ty::Tuple(vec![Ty::Int, Ty::Bool]))
        ),
    );
    assert_eq!(
        lower_type(&ty("() -> String"), &scope).unwrap(),
        Ty::func(vec![], Ty::Str)
    );
}

#[test]
fn unknown_types_are_reported_at_the_name() {
    let enums = strategy();
    let gens = HashMap::new();
    let scope = TypeScope {
        enums: &enums,
        gens: &gens,
    };
    let d = lower_type(&ty("List<Rolee>"), &scope).unwrap_err();
    assert_eq!(
        (d.code, d.message.as_str(), d.span),
        ("K0103", "неизвестный тип `Rolee`", Span::new(5, 10))
    );
}

#[test]
fn wrong_type_argument_counts_are_reported() {
    let enums = strategy();
    let gens = HashMap::new();
    let scope = TypeScope {
        enums: &enums,
        gens: &gens,
    };
    let d = lower_type(&ty("List<Int, Int>"), &scope).unwrap_err();
    assert_eq!(
        (d.code, d.message.as_str()),
        ("K0104", "тип `List` принимает 1 аргумент, передано 2")
    );
    let d = lower_type(&ty("Int<Bool>"), &scope).unwrap_err();
    assert_eq!(
        (d.code, d.message.as_str()),
        ("K0104", "тип `Int` не принимает аргументов")
    );
    let d = lower_type(&ty("Strategy<Int>"), &scope).unwrap_err();
    assert_eq!(d.code, "K0104");
}
