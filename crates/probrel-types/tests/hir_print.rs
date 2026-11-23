use std::collections::HashMap;

use probrel_syntax::Span;
use probrel_syntax::ast::{BinOp, FnKind, Lit};
use probrel_syntax::parse;
use probrel_types::check;
use probrel_types::hir::*;
use probrel_types::hir_print::program_to_sexpr;
use probrel_types::prelude::builtins;
use probrel_types::ty::{GenInfo, Scheme, Ty};

fn sp() -> Span {
    Span::default()
}

fn e(kind: ExprKind, ty: Ty) -> Expr {
    Expr {
        kind,
        ty,
        span: sp(),
    }
}

fn local(name: &str, scheme: Scheme) -> LocalInfo {
    LocalInfo {
        name: name.into(),
        scheme,
        span: sp(),
    }
}

/// enum Role { Victim, Call(Int) }
/// fn id<T>(x: T) -> T { x }
/// let twice = |y| y + y            -- monomorphic, defaulted to Int
/// let pair = id((twice(2), Victim))
#[test]
fn prints_declarations_statements_and_types() {
    let strategy = HashMap::from([("Strategy".to_string(), 0)]);
    let role = Ty::Enum(1);
    let program = Program {
        enums: vec![
            EnumDef {
                name: "Strategy".into(),
                variants: vec![],
                prelude: true,
            },
            EnumDef {
                name: "Role".into(),
                variants: vec![
                    VariantDef {
                        name: "Victim".into(),
                        fields: vec![],
                        field_names: vec![],
                    },
                    VariantDef {
                        name: "Call".into(),
                        fields: vec![Ty::Int],
                        field_names: vec![],
                    },
                ],
                prelude: false,
            },
        ],
        globals: vec![GlobalDef {
            name: "id".into(),
            kind: FnKind::Fn,
            scheme: Scheme {
                gens: vec![(0, GenInfo::default())],
                ty: Ty::func(vec![Ty::Gen(0)], Ty::Gen(0)),
            },
            gen_names: vec!["T".into()],
            params: vec![0],
            body: Block {
                stmts: vec![],
                tail: Some(Box::new(e(ExprKind::Local(0), Ty::Gen(0)))),
                span: sp(),
            },
            span: sp(),
        }],
        builtins: builtins(&strategy),
        locals: vec![
            local("x", Scheme::mono(Ty::Gen(0))),
            local("twice", Scheme::mono(Ty::func(vec![Ty::Int], Ty::Int))),
            local("y", Scheme::mono(Ty::Int)),
            local("pair", Scheme::mono(Ty::Tuple(vec![Ty::Int, role.clone()]))),
        ],
        main: Block {
            stmts: vec![
                Stmt::Let {
                    pat: Pattern {
                        kind: PatternKind::Bind(1),
                        ty: Ty::func(vec![Ty::Int], Ty::Int),
                        span: sp(),
                    },
                    value: e(
                        ExprKind::Lambda {
                            params: vec![2],
                            body: Box::new(e(
                                ExprKind::Binary {
                                    op: BinOp::Add,
                                    lhs: Box::new(e(ExprKind::Local(2), Ty::Int)),
                                    rhs: Box::new(e(ExprKind::Local(2), Ty::Int)),
                                },
                                Ty::Int,
                            )),
                        },
                        Ty::func(vec![Ty::Int], Ty::Int),
                    ),
                },
                Stmt::Let {
                    pat: Pattern {
                        kind: PatternKind::Bind(3),
                        ty: Ty::Tuple(vec![Ty::Int, role.clone()]),
                        span: sp(),
                    },
                    value: e(
                        ExprKind::Call {
                            callee: Box::new(e(ExprKind::Global(0), Ty::Error)),
                            args: vec![e(
                                ExprKind::Tuple(vec![
                                    e(
                                        ExprKind::Call {
                                            callee: Box::new(e(ExprKind::Local(1), Ty::Error)),
                                            args: vec![e(ExprKind::Lit(Lit::Int(2)), Ty::Int)],
                                        },
                                        Ty::Int,
                                    ),
                                    e(ExprKind::Ctor(1, 0), role.clone()),
                                ]),
                                Ty::Tuple(vec![Ty::Int, role.clone()]),
                            )],
                        },
                        Ty::Tuple(vec![Ty::Int, role]),
                    ),
                },
            ],
            tail: None,
            span: sp(),
        },
    };
    insta::assert_snapshot!(program_to_sexpr(&program), @r"
    (enum Role (Victim) (Call Int))
    (fn id <T> ((x : T)) -> T (block x))
    (let (twice : (Int) -> Int) (lambda ((y : Int)) (+ : Int y y)))
    (let (pair : (Int, Role)) (call : (Int, Role) id (tuple : (Int, Role) (call : Int twice 2) Victim)))
    ");
}

/// `program_to_sexpr` must run on its own big stack, the same way `parse`
/// and `check` do: it recurses once per HIR level, over a tree the parser
/// allows to be 1024 deep, and an ordinary ~2 MiB test-thread stack
/// overflows on that before the fix (an unrecoverable process abort, not a
/// catchable panic).
#[test]
fn deep_programs_print_from_an_ordinary_test_thread() {
    let src = format!("let x = {}1", "-".repeat(1000));
    let parsed = parse(&src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        parsed.diagnostics
    );
    let r = check(&parsed.program);
    assert!(r.diagnostics.is_empty(), "check: {:#?}", r.diagnostics);
    let out = program_to_sexpr(&r.hir.expect("no errors, so HIR exists"));
    assert!(!out.is_empty());
    assert!(out.contains("(- : Int"), "{out}");
}
