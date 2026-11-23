//! The Core printer on a hand-built program: every node kind prints, and
//! `Local(k)` resolves to the debug name of the k-th binding from the top.

use probrel_core::ir::*;
use probrel_core::program_to_text;
use probrel_syntax::Span;
use probrel_syntax::ast::{FnKind, Lit};

fn c(kind: CompKind) -> Comp {
    Comp {
        kind,
        span: Span::default(),
    }
}

fn int(n: i64) -> Atom {
    Atom::Lit(Lit::Int(n))
}

fn let_(name: &str, kind: CompKind, body: Expr) -> Expr {
    Expr::Let {
        name: name.into(),
        comp: c(kind),
        body: Box::new(body),
    }
}

fn role(variant: u32) -> Tag {
    Tag {
        enum_id: 1,
        variant,
    }
}

fn enums() -> Vec<EnumInfo> {
    vec![
        EnumInfo {
            name: "Strategy".into(),
            variants: vec![
                VariantInfo {
                    name: "Forward".into(),
                    arity: 1,
                    field_names: vec![],
                },
                VariantInfo {
                    name: "Enumerate".into(),
                    arity: 0,
                    field_names: vec![],
                },
            ],
        },
        EnumInfo {
            name: "Role".into(),
            variants: vec![
                VariantInfo {
                    name: "Victim".into(),
                    arity: 0,
                    field_names: vec![],
                },
                VariantInfo {
                    name: "Call".into(),
                    arity: 1,
                    field_names: vec![],
                },
            ],
        },
    ]
}

/// fn fact(n: Int) -> Int { if n <= 1 { 1 } else { n * fact(n - 1) } }
fn fact() -> CoreFn {
    CoreFn {
        name: "fact".into(),
        kind: FnKind::Fn,
        lam: Lam {
            arity: 1,
            params: vec!["n".into()],
            body: let_(
                "le",
                CompKind::Prim(PrimOp::IntLe, vec![Atom::Local(0), int(1)]),
                Expr::If(
                    Atom::Local(0),
                    Box::new(Expr::Ret(int(1))),
                    Box::new(let_(
                        "m1",
                        CompKind::Prim(PrimOp::IntSub, vec![Atom::Local(1), int(1)]),
                        let_(
                            "r",
                            CompKind::App(Atom::Global(0), vec![Atom::Local(0)]),
                            Expr::Tail(c(CompKind::Prim(
                                PrimOp::IntMul,
                                vec![Atom::Local(3), Atom::Local(0)],
                            ))),
                        ),
                    )),
                ),
            ),
        },
        span: Span::default(),
    }
}

/// model guess(p: Float) -> Bool — sample, observe, factor and a model call.
fn guess() -> CoreFn {
    CoreFn {
        name: "guess".into(),
        kind: FnKind::Model,
        lam: Lam {
            arity: 1,
            params: vec!["p".into()],
            body: let_(
                "d",
                CompKind::Prim(PrimOp::Bernoulli, vec![Atom::Local(0)]),
                let_(
                    "x",
                    CompKind::Sample(Atom::Local(0), 0),
                    let_(
                        "o",
                        CompKind::Observe(Atom::Local(1), Atom::Lit(Lit::Bool(true)), 1),
                        let_(
                            "w",
                            CompKind::Factor(Atom::Lit(Lit::Float(0.0))),
                            let_(
                                "inner",
                                CompKind::RunModel(1, vec![Atom::Local(4)], 2),
                                Expr::Tail(c(CompKind::Atom(Atom::Local(0)))),
                            ),
                        ),
                    ),
                ),
            ),
        },
        span: Span::default(),
    }
}

#[test]
fn prints_every_node_kind() {
    // Top-level bindings, bottom to top: xs t f nm role k m dist flag big fy.
    let main = let_(
        "xs",
        CompKind::List(vec![int(1), int(2), int(3)]),
        let_(
            "t",
            CompKind::Tuple(vec![Atom::Lit(Lit::Bool(true)), int(2)]),
            let_(
                "f",
                CompKind::Lam(Box::new(Lam {
                    arity: 1,
                    params: vec!["y".into()],
                    body: Expr::Tail(c(CompKind::Prim(
                        PrimOp::IntAdd,
                        vec![Atom::Local(0), int(1)],
                    ))),
                })),
                let_(
                    "nm",
                    CompKind::Atom(Atom::Builtin(PrimOp::ToString)),
                    let_(
                        "role",
                        CompKind::CtorApp(role(1), vec![int(7)]),
                        let_(
                            "k",
                            CompKind::Atom(Atom::Ctor(role(1), 1)),
                            let_(
                                "m",
                                CompKind::MkModel(1, vec![Atom::Lit(Lit::Float(0.5))]),
                                let_(
                                    "dist",
                                    CompKind::Infer(
                                        Atom::Ctor(
                                            Tag {
                                                enum_id: 0,
                                                variant: 1,
                                            },
                                            0,
                                        ),
                                        Atom::Local(0),
                                        4,
                                    ),
                                    let_(
                                        "flag",
                                        CompKind::Prim(PrimOp::IntLe, vec![int(1), int(2)]),
                                        let_(
                                            "big",
                                            CompKind::Nested(Box::new(Expr::If(
                                                Atom::Local(0),
                                                Box::new(Expr::Ret(int(1))),
                                                Box::new(Expr::Ret(int(2))),
                                            ))),
                                            let_(
                                                "fy",
                                                CompKind::App(Atom::Local(7), vec![Atom::Local(0)]),
                                                loop_and_match(),
                                            ),
                                        ),
                                    ),
                                ),
                            ),
                        ),
                    ),
                ),
            ),
        ),
    );
    let program = Program {
        enums: enums(),
        globals: vec![fact(), guess()],
        main,
    };
    insta::assert_snapshot!(program_to_text(&program), @r#"
    (fn fact/1 (n)
      (let le (prim int_le %n 1)
        (if %le
          (ret 1)
          (let m1 (prim int_sub %n 1)
            (let r (call @fact %m1)
              (tail (prim int_mul %n %r)))))))
    (model guess/1 (p)
      (let d (prim Bernoulli %p)
        (let x (sample %d @site0)
          (let o (observe %d true @site1)
            (let w (factor 0.0)
              (let inner (run-model @guess @site2 %p)
                (tail %inner)))))))
    (main
      (let xs (list 1 2 3)
        (let t (tuple true 2)
          (let f (lam (y)
              (tail (prim int_add %y 1)))
            (let nm #to_string
              (let role (ctor Call 7)
                (let k Call/1
                  (let m (make-model @guess 0.5)
                    (let dist (infer Enumerate/0 %m @site4)
                      (let flag (prim int_le 1 2)
                        (let big (nested
                            (if %flag
                              (ret 1)
                              (ret 2)))
                          (let fy (call %f %big)
                            (for it %xs
                              (let u (prim print %it)
                                (ret ()))
                              (match %role
                                ((Call b0) =>
                                  (match %t
                                    ((tuple true _) =>
                                      (ret 5))
                                    (_ =>
                                      (ret %b0))))
                                (Victim =>
                                  (ret 0))
                                (_ =>
                                  (tail (prim concat "a" "b")))))))))))))))))
    "#);
}

/// `for it in xs { print(it) }` followed by two `match`es.
fn loop_and_match() -> Expr {
    Expr::For {
        list: Atom::Local(10),
        name: "it".into(),
        body: Box::new(let_(
            "u",
            CompKind::Prim(PrimOp::Print, vec![Atom::Local(0)]),
            Expr::Ret(Atom::Lit(Lit::Unit)),
        )),
        rest: Box::new(Expr::Match(
            Atom::Local(6),
            vec![
                Arm {
                    pat: Pat::Ctor(role(1), vec![Pat::Bind]),
                    binds: 1,
                    body: Expr::Match(
                        Atom::Local(10),
                        vec![
                            Arm {
                                pat: Pat::Tuple(vec![Pat::Lit(Lit::Bool(true)), Pat::Wildcard]),
                                binds: 0,
                                body: Expr::Ret(int(5)),
                            },
                            Arm {
                                pat: Pat::Wildcard,
                                binds: 0,
                                body: Expr::Ret(Atom::Local(0)),
                            },
                        ],
                    ),
                },
                Arm {
                    pat: Pat::Ctor(role(0), vec![]),
                    binds: 0,
                    body: Expr::Ret(int(0)),
                },
                Arm {
                    pat: Pat::Wildcard,
                    binds: 0,
                    body: Expr::Tail(c(CompKind::Prim(
                        PrimOp::Concat,
                        vec![
                            Atom::Lit(Lit::Str("a".into())),
                            Atom::Lit(Lit::Str("b".into())),
                        ],
                    ))),
                },
            ],
        )),
    }
}
