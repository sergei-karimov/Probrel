use kestrel_syntax::ast::*;
use kestrel_syntax::{Span, program_to_sexpr};

fn sp() -> Span {
    Span::default()
}

fn ident(name: &str) -> Ident {
    Ident {
        name: name.into(),
        span: sp(),
    }
}

fn e(kind: ExprKind) -> Expr {
    Expr { kind, span: sp() }
}

fn named(name: &str, args: Vec<TypeExpr>) -> TypeExpr {
    TypeExpr {
        kind: TypeKind::Named {
            name: ident(name),
            args,
        },
        span: sp(),
    }
}

#[test]
fn renders_declarations_and_expressions() {
    let body = Block {
        stmts: vec![
            Stmt {
                kind: StmtKind::Let {
                    pat: Pattern {
                        kind: PatternKind::Var("y".into()),
                        span: sp(),
                    },
                    ty: None,
                    value: e(ExprKind::Binary {
                        op: BinOp::Add,
                        lhs: Box::new(e(ExprKind::Var("x".into()))),
                        rhs: Box::new(e(ExprKind::Lit(Lit::Float(1.0)))),
                    }),
                },
                span: sp(),
            },
            Stmt {
                kind: StmtKind::Expr(e(ExprKind::Method {
                    receiver: Box::new(e(ExprKind::Var("y".into()))),
                    name: ident("abs"),
                    args: None,
                })),
                span: sp(),
            },
        ],
        span: sp(),
    };
    let program = Program {
        items: vec![
            TopLevel::Enum(EnumDecl {
                name: ident("Obs"),
                variants: vec![
                    Variant {
                        name: ident("Call"),
                        fields: vec![named("Int", vec![])],
                        span: sp(),
                    },
                    Variant {
                        name: ident("Quiet"),
                        fields: vec![],
                        span: sp(),
                    },
                ],
                span: sp(),
            }),
            TopLevel::Record(RecordDecl {
                name: ident("Company"),
                fields: vec![RecordField {
                    name: ident("revenue"),
                    ty: named("Float", vec![]),
                    span: sp(),
                }],
                span: sp(),
            }),
            TopLevel::Fn(FnDecl {
                kind: FnKind::Fn,
                name: ident("f"),
                generics: vec![ident("T")],
                params: vec![Param {
                    name: ident("x"),
                    ty: named("List", vec![named("T", vec![])]),
                    span: sp(),
                }],
                ret: named("Float", vec![]),
                body,
                span: sp(),
            }),
        ],
    };
    insta::assert_snapshot!(program_to_sexpr(&program), @r"
    (enum Obs (Call Int) (Quiet))
    (record Company (revenue Float))
    (fn f <T> ((x (List T))) -> Float (block (let y (+ x 1.0)) (get y abs)))
    ");
}
