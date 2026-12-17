//! Record update `R { ..base, f: v }` (issue #10). A field that is not written
//! out is read from the base, and by then the base is no longer where it was:
//! every copied field binds a temporary, and so does every field whose value
//! has to be computed.
//!
//! The tests read the lowered program symbolically, so they say which binding
//! each field of the result comes from, whatever slot it took to get there.
//! Running the same shapes is left to the golden programs of `probrel-cli`
//! (`record_update_*.probrel`): this crate has no machine.

use std::fmt;

use probrel_core::ir::{Arm, Atom, Comp, CompKind, Expr, Lam, Pat, Program, SYNTHETIC_COUNT, Tag};
use probrel_core::{lower, program_to_text};
use probrel_syntax::Span;
use probrel_syntax::ast::Lit;

/// Parses, checks and lowers; panics with the diagnostics if any appear.
fn lowered(src: &str) -> Program {
    let parsed = probrel_syntax::parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        parsed.diagnostics
    );
    let checked = probrel_types::check(&parsed.program);
    assert!(
        checked.diagnostics.is_empty(),
        "check: {:#?}",
        checked.diagnostics
    );
    lower(&checked.hir.expect("no errors, so HIR exists"))
}

/// The printed `main` of the program, without the functions before it.
fn main_text(src: &str) -> String {
    let text = program_to_text(&lowered(src));
    let start = text.find("(main").expect("main is printed last");
    text[start..].to_string()
}

/// What a binding holds, as far as it can be told without running the program.
#[derive(Clone, Debug, PartialEq)]
enum Sym {
    /// A value the reader does not look into, called by the name of the
    /// binding that holds it: a parameter, a call, a primitive, an `if`.
    Opaque(String),
    Lit(String),
    /// A record or a tuple built from these values.
    Built(Vec<Sym>),
    /// A field, by index, of a value that is not known to be `Built`.
    Field(Box<Sym>, usize),
    /// A function whose body has this value.
    Returns(Box<Sym>),
}

impl fmt::Display for Sym {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Sym::Opaque(name) => write!(f, "{name}"),
            Sym::Lit(text) => write!(f, "{text}"),
            Sym::Built(fields) => {
                let fields: Vec<String> = fields.iter().map(Sym::to_string).collect();
                write!(f, "{{{}}}", fields.join(", "))
            }
            Sym::Field(of, index) => write!(f, "{of}.{index}"),
            Sym::Returns(value) => write!(f, "=> {value}"),
        }
    }
}

fn field(of: &Sym, index: usize) -> Sym {
    match of {
        Sym::Built(fields) => {
            assert!(index < fields.len(), "field {index} of {of}");
            fields[index].clone()
        }
        other => Sym::Field(Box::new(other.clone()), index),
    }
}

/// Reads a lowered program the way the machine would run a straight line of
/// it: follows `let`, the construction of records and tuples, and the one-arm
/// `match` that takes a value apart. Everything else stays opaque.
struct Reader<'p> {
    program: &'p Program,
    /// The environment, newest binding last: `Local(k)` is the k-th from the end.
    env: Vec<Sym>,
    /// Every `let` and every function with what it holds, in program order.
    held: Vec<(String, Sym)>,
}

impl Reader<'_> {
    fn atom(&self, a: &Atom) -> Sym {
        match a {
            Atom::Local(slot) => {
                let slot = *slot as usize;
                assert!(
                    slot < self.env.len(),
                    "slot {slot} is outside an environment of {}",
                    self.env.len()
                );
                self.env[self.env.len() - 1 - slot].clone()
            }
            Atom::Lit(l) => Sym::Lit(match l {
                Lit::Int(n) => n.to_string(),
                Lit::Float(x) => format!("{x:?}"),
                Lit::Bool(b) => b.to_string(),
                Lit::Str(s) => format!("{s:?}"),
                Lit::Unit => "()".to_owned(),
            }),
            Atom::Global(g) => Sym::Opaque(format!("@{}", self.program.globals[*g as usize].name)),
            Atom::Builtin(_) | Atom::Ctor(..) => Sym::Opaque("<constant>".to_owned()),
        }
    }

    /// The value of `e`, which goes to the binding `name`. The bindings `e`
    /// adds are gone from the environment afterwards.
    fn expr(&mut self, e: &Expr, name: &str) -> Sym {
        let depth = self.env.len();
        let mut e = e;
        // In a loop: an update of a wide record is a chain as long as the
        // record is wide.
        let value = loop {
            match e {
                Expr::Let {
                    name: bound,
                    comp,
                    body,
                } => {
                    let value = self.comp(comp, bound);
                    self.held.push((bound.clone(), value.clone()));
                    self.env.push(value);
                    e = body;
                }
                Expr::For {
                    name: element,
                    body,
                    rest,
                    ..
                } => {
                    self.env.push(Sym::Opaque(element.clone()));
                    self.expr(body, "<loop>");
                    self.env.pop();
                    e = rest;
                }
                Expr::Ret(a) => break self.atom(a),
                Expr::Tail(comp) => break self.comp(comp, name),
                Expr::If(_, then, else_) => {
                    self.expr(then, name);
                    self.expr(else_, name);
                    break Sym::Opaque(name.to_owned());
                }
                Expr::Match(scrutinee, arms) => {
                    let scrutinee = self.atom(scrutinee);
                    break match arms.as_slice() {
                        // One arm always matches (the checker saw to it), so
                        // its pattern names the parts of the value.
                        [only] => self.arm(only, Some(&scrutinee), name),
                        several => {
                            for arm in several {
                                self.arm(arm, None, name);
                            }
                            Sym::Opaque(name.to_owned())
                        }
                    };
                }
            }
        };
        self.env.truncate(depth);
        value
    }

    fn arm(&mut self, arm: &Arm, scrutinee: Option<&Sym>, name: &str) -> Sym {
        let mut bound = Vec::new();
        bindings(&arm.pat, scrutinee, &mut bound);
        assert_eq!(bound.len(), arm.binds as usize);
        let depth = self.env.len();
        // The pattern's bindings enter in reverse: the first one is `Local(0)`.
        self.env.extend(bound.into_iter().rev());
        let value = self.expr(&arm.body, name);
        self.env.truncate(depth);
        value
    }

    fn comp(&mut self, comp: &Comp, name: &str) -> Sym {
        match &comp.kind {
            CompKind::Atom(a) => self.atom(a),
            CompKind::CtorApp(_, args) | CompKind::Tuple(args) => {
                Sym::Built(args.iter().map(|a| self.atom(a)).collect())
            }
            CompKind::Nested(e) => self.expr(e, name),
            CompKind::Lam(lam) => Sym::Returns(Box::new(self.body(&lam.params, &lam.body, name))),
            _ => Sym::Opaque(name.to_owned()),
        }
    }

    /// A function body: the arguments enter in reverse, so `Local(0)` is the
    /// first parameter, on top of whatever the function closes over.
    fn body(&mut self, params: &[String], body: &Expr, name: &str) -> Sym {
        let depth = self.env.len();
        self.env
            .extend(params.iter().rev().map(|p| Sym::Opaque(p.clone())));
        let value = self.expr(body, name);
        self.env.truncate(depth);
        value
    }
}

/// The values a pattern binds, in order of appearance. Without a scrutinee
/// (an arm that may not be the one taken) they are opaque.
fn bindings(pat: &Pat, value: Option<&Sym>, out: &mut Vec<Sym>) {
    match pat {
        Pat::Wildcard | Pat::Lit(_) => {}
        Pat::Bind => out.push(match value {
            Some(value) => value.clone(),
            None => Sym::Opaque("<pattern>".to_owned()),
        }),
        Pat::Ctor(_, items) | Pat::Tuple(items) => {
            for (index, item) in items.iter().enumerate() {
                let part = value.map(|v| field(v, index));
                bindings(item, part.as_ref(), out);
            }
        }
    }
}

/// The bindings of a program, read symbolically.
struct Read(Vec<(String, Sym)>);

fn read(src: &str) -> Read {
    read_program(&lowered(src))
}

fn read_program(program: &Program) -> Read {
    let mut reader = Reader {
        program,
        env: Vec::new(),
        held: Vec::new(),
    };
    // The program's own functions follow the synthetic ones.
    for f in program.globals.iter().skip(SYNTHETIC_COUNT as usize) {
        let value = reader.body(&f.lam.params, &f.lam.body, &f.name);
        reader
            .held
            .push((f.name.clone(), Sym::Returns(Box::new(value))));
    }
    reader.expr(&program.main, "<main>");
    Read(reader.held)
}

impl Read {
    /// What every binding called `name` holds, in program order.
    fn each(&self, name: &str) -> Vec<String> {
        self.0
            .iter()
            .filter(|(n, _)| n == name)
            .map(|(_, value)| value.to_string())
            .collect()
    }

    /// What the only binding called `name` holds.
    fn held(&self, name: &str) -> String {
        let mut all = self.each(name);
        assert_eq!(all.len(), 1, "bindings called `{name}`: {all:?}");
        all.remove(0)
    }
}

const R: &str = "record R { a: Int, b: Int, c: Int }\n";

fn with_r(rest: &str) -> String {
    format!("{R}{rest}")
}

// --- the reader itself ----------------------------------------------------

/// The reader has to tell a right slot from a wrong one, or nothing below
/// means anything. Here the Core is written by hand, slot by slot, after the
/// invariants `ir.rs` states for the machine.
#[test]
fn the_reader_follows_slots_the_way_the_machine_does() {
    let tag = Tag {
        enum_id: 0,
        variant: 0,
    };
    let int = |n| Atom::Lit(Lit::Int(n));
    let comp = |kind| Comp {
        kind,
        span: Span::default(),
    };
    let record = |a, b, c| CompKind::CtorApp(tag, vec![int(a), int(b), int(c)]);
    // Field `index` of the record in `slot`: inside the arm the fields are
    // slots 0 to 2, first field first.
    let project = |slot, index| {
        CompKind::Nested(Box::new(Expr::Match(
            Atom::Local(slot),
            vec![Arm {
                pat: Pat::Ctor(tag, vec![Pat::Bind, Pat::Bind, Pat::Bind]),
                binds: 3,
                body: Expr::Ret(Atom::Local(index)),
            }],
        )))
    };
    let lam = CompKind::Lam(Box::new(Lam {
        arity: 2,
        params: vec!["p".to_owned(), "q".to_owned()],
        // p = 0, q = 1, and below them what the lambda closes over:
        // y = 2, x = 3, s = 4, r = 5
        body: Expr::Tail(comp(CompKind::Tuple(vec![
            Atom::Local(0),
            Atom::Local(1),
            Atom::Local(2),
            Atom::Local(5),
        ]))),
    }));
    let lets = [
        ("r", record(1, 2, 3)),
        ("s", record(10, 20, 30)),
        // s = 0, r = 1
        ("x", project(1, 2)),
        // x = 0, s = 1, r = 2
        ("y", project(1, 0)),
        ("f", lam),
        // f = 0, y = 1, x = 2, s = 3, r = 4
        (
            "z",
            CompKind::Tuple(vec![Atom::Local(4), Atom::Local(2), Atom::Local(1)]),
        ),
    ];
    let main =
        lets.into_iter()
            .rev()
            .fold(Expr::Ret(Atom::Lit(Lit::Unit)), |body, (name, kind)| {
                Expr::Let {
                    name: name.to_owned(),
                    comp: comp(kind),
                    body: Box::new(body),
                }
            });
    let read = read_program(&Program {
        enums: Vec::new(),
        globals: Vec::new(),
        main,
    });
    assert_eq!(read.held("x"), "3");
    assert_eq!(read.held("y"), "10");
    assert_eq!(read.held("f"), "=> {p, q, 10, {1, 2, 3}}");
    assert_eq!(read.held("z"), "{{1, 2, 3}, 3, 10}");
}

// --- the programs of the issue ---------------------------------------------

/// The first program of the issue: it printed `(1, 20, 5)`, the second copied
/// field coming from the record bound after the base.
#[test]
fn both_copied_fields_come_from_the_base_not_from_a_later_record() {
    let src = with_r(concat!(
        "let r1 = R { a: 1, b: 2, c: 3 }\n",
        "let r2 = R { a: 10, b: 20, c: 30 }\n",
        "let t = R { ..r1, c: 5 }\n",
    ));
    assert_eq!(read(&src).held("t"), "{1, 2, 5}");
    insta::assert_snapshot!(main_text(&src), @r#"
    (main
      (let r1 (ctor R 1 2 3)
        (let r2 (ctor R 10 20 30)
          (let t0 (nested
              (match %r1
                ((R b0 b1 b2) =>
                  (ret %b0))))
            (let t1 (nested
                (match %r1
                  ((R b0 b1 b2) =>
                    (ret %b1))))
              (let t (ctor R %t0 %t1 5)
                (ret ())))))))
    "#);
}

/// The second program of the issue: with nothing bound after the base, the
/// second field was read from the temporary holding the first one, an `Int`,
/// and the machine panicked on the `match`.
#[test]
fn both_copied_fields_come_from_the_base_not_from_a_temporary() {
    let src = with_r("let r1 = R { a: 1, b: 2, c: 3 }\nlet t = R { ..r1, c: 5 }\n");
    assert_eq!(read(&src).held("t"), "{1, 2, 5}");
}

/// One copied field and nothing computed before it was right all along, and
/// its Core stays what it was.
#[test]
fn one_copied_field_lowers_as_before() {
    let src = concat!(
        "record Company { country: String, revenue: Float }\n",
        "let c = Company { country: \"EE\", revenue: 1.0 }\n",
        "let d = Company { ..c, revenue: 2.0 }\n",
    );
    assert_eq!(read(src).held("d"), "{\"EE\", 2.0}");
    insta::assert_snapshot!(main_text(src), @r#"
    (main
      (let c (ctor Company "EE" 1.0)
        (let t0 (nested
            (match %c
              ((Company b0 b1) =>
                (ret %b0))))
          (let d (ctor Company %t0 2.0)
            (ret ())))))
    "#);
}

// --- how many fields are copied, and which ----------------------------------

#[test]
fn three_copied_fields() {
    let src = concat!(
        "record Q { a: Int, b: Int, c: Int, d: Int }\n",
        "let q = Q { a: 1, b: 2, c: 3, d: 4 }\n",
        "let other = Q { a: 10, b: 20, c: 30, d: 40 }\n",
        "let t = Q { ..q, d: 9 }\n",
    );
    assert_eq!(read(src).held("t"), "{1, 2, 3, 9}");
}

/// A record `width` fields wide, its value `r` with `f{i}: i`, and a second
/// value `s` bound after it with `f{i}: 1000 + i`.
fn wide(width: usize) -> String {
    let fields = |value: &dyn Fn(usize) -> String| -> String {
        (0..width).map(value).collect::<Vec<_>>().join(", ")
    };
    format!(
        "record W {{ {} }}\nlet r = W {{ {} }}\nlet s = W {{ {} }}\n",
        fields(&|i| format!("f{i}: Int")),
        fields(&|i| format!("f{i}: {i}")),
        fields(&|i| format!("f{i}: {}", 1000 + i)),
    )
}

fn built(fields: impl Iterator<Item = String>) -> String {
    format!("{{{}}}", fields.collect::<Vec<_>>().join(", "))
}

#[test]
fn many_copied_fields() {
    const WIDTH: usize = 200;
    for given in [0, 1, WIDTH / 2, WIDTH - 2, WIDTH - 1] {
        let src = format!("{}let t = W {{ ..r, f{given}: 777 }}\n", wide(WIDTH));
        let expected = built((0..WIDTH).map(|i| {
            if i == given {
                "777".to_owned()
            } else {
                i.to_string()
            }
        }));
        assert_eq!(read(&src).held("t"), expected, "f{given} is given");
    }
}

#[test]
fn every_field_copied() {
    let src = with_r(concat!(
        "let r = R { a: 1, b: 2, c: 3 }\n",
        "let s = R { a: 10, b: 20, c: 30 }\n",
        "let t = R { ..r }\n",
    ));
    assert_eq!(read(&src).held("t"), "{1, 2, 3}");

    const WIDTH: usize = 200;
    let src = format!("{}let t = W {{ ..r }}\n", wide(WIDTH));
    assert_eq!(
        read(&src).held("t"),
        built((0..WIDTH).map(|i| i.to_string()))
    );
}

/// Nothing is copied, but the base is still evaluated, once.
#[test]
fn every_field_given() {
    let src = with_r(concat!(
        "fn make() -> R {\n",
        "    R { a: 1, b: 2, c: 3 }\n",
        "}\n",
        "let t = R { ..make(), a: 7, b: 8, c: 9 }\n",
    ));
    assert_eq!(read(&src).held("t"), "{7, 8, 9}");
    assert_eq!(main_text(&src).matches("(call @make)").count(), 1);
}

#[test]
fn the_given_field_is_the_first_the_middle_or_the_last() {
    let base = "let r = R { a: 1, b: 2, c: 3 }\nlet s = R { a: 10, b: 20, c: 30 }\n";
    for (given, expected) in [
        ("a: 7", "{7, 2, 3}"),
        ("b: 7", "{1, 7, 3}"),
        ("c: 7", "{1, 2, 7}"),
        ("a: 7, b: 8", "{7, 8, 3}"),
        ("a: 7, c: 9", "{7, 2, 9}"),
        ("b: 8, c: 9", "{1, 8, 9}"),
        // Written in another order than declared.
        ("c: 9, a: 7", "{7, 2, 9}"),
    ] {
        let src = with_r(&format!("{base}let t = R {{ ..r, {given} }}\n"));
        assert_eq!(read(&src).held("t"), expected, "{given}");
        // The base may be written after the fields as well.
        let src = with_r(&format!("{base}let t = R {{ {given}, ..r }}\n"));
        assert_eq!(read(&src).held("t"), expected, "{given}, base last");
    }
    // Or between them.
    let src = with_r(&format!("{base}let t = R {{ c: 9, ..r, a: 7 }}\n"));
    assert_eq!(read(&src).held("t"), "{7, 2, 9}");
}

/// A computed field binds a temporary of its own, so it moves the base even
/// when a single field is copied after it. The temporaries are numbered in
/// the order of the fields: the computed one is `t0`, `t1` or `t2` here.
#[test]
fn a_computed_field_is_the_first_the_middle_or_the_last() {
    let base = "let r = R { a: 1, b: 2, c: 3 }\nlet s = R { a: 10, b: 20, c: 30 }\n";
    for (given, expected) in [
        ("a: 3 + 4", "{t0, 2, 3}"),
        ("b: 3 + 4", "{1, t1, 3}"),
        ("c: 3 + 4", "{1, 2, t2}"),
        // `t0` is the sum, `t1` the list, `t2` its length: one field is
        // copied, after all three.
        ("a: 3 + 4, b: len([s])", "{t0, t2, 3}"),
    ] {
        let src = with_r(&format!("{base}let t = R {{ ..r, {given} }}\n"));
        assert_eq!(read(&src).held("t"), expected, "{given}");
    }
}

/// The smallest shape that went wrong: one field computed, one copied.
#[test]
fn one_field_computed_and_one_copied() {
    let src = concat!(
        "record P { a: Int, b: Int }\n",
        "let r = P { a: 1, b: 2 }\n",
        "let t = P { ..r, a: 5 + 1 }\n",
    );
    assert_eq!(read(src).held("t"), "{t0, 2}");
}

/// The given field reads the base itself, between two copies of its fields.
#[test]
fn a_given_field_computed_from_the_base() {
    let src = concat!(
        "record T { a: Int, b: (Int, Int), c: Int }\n",
        "let r = T { a: 1, b: (2, 2), c: 3 }\n",
        "let s = T { a: 10, b: (20, 20), c: 30 }\n",
        "let t = T { ..r, b: (r.c, s.a) }\n",
    );
    assert_eq!(read(src).held("t"), "{1, {3, 10}, 3}");
}

// --- what the base is -------------------------------------------------------

#[test]
fn the_base_is_a_parameter() {
    let src = with_r("fn f(p: R) -> R {\n    R { ..p, c: 5 }\n}\n");
    assert_eq!(read(&src).held("f"), "=> {p.0, p.1, 5}");
    // Neither the first parameter nor the last, with the others in use.
    let src = with_r("fn f(x: Int, o: R, p: R, q: R, y: Int) -> R {\n    R { ..p, b: x + y }\n}\n");
    // `t0` is `p.a`, `t1` the sum, `t2` `p.c`.
    assert_eq!(read(&src).held("f"), "=> {p.0, t1, p.2}");
}

/// A function cannot read a top-level binding (P0105), a lambda can: the base
/// is then a slot of the closure's environment, below the lambda's arguments.
#[test]
fn the_base_is_a_top_level_binding_read_inside_a_lambda() {
    let src = with_r(concat!(
        "let r = R { a: 1, b: 2, c: 3 }\n",
        "let s = R { a: 10, b: 20, c: 30 }\n",
        "let f = |x, y| R { ..r, b: y }\n",
        "let g = |x| |y| R { ..s, a: x, }\n",
    ));
    let read = read(&src);
    assert_eq!(read.held("f"), "=> {1, y, 3}");
    assert_eq!(read.held("g"), "=> => {x, 20, 30}");
}

#[test]
fn the_base_is_a_field_of_another_record() {
    let src = with_r(concat!(
        "record Outer { first: R, tag: Int, second: R }\n",
        "let r = R { a: 1, b: 2, c: 3 }\n",
        "let s = R { a: 10, b: 20, c: 30 }\n",
        "let o = Outer { first: r, tag: 0, second: s }\n",
        "let t = R { ..o.second, a: 7 }\n",
        "fn f(o: Outer) -> R {\n",
        "    R { ..o.first, c: 5 }\n",
        "}\n",
    ));
    let read = read(&src);
    assert_eq!(read.held("t"), "{7, 20, 30}");
    assert_eq!(read.held("f"), "=> {o.0.0, o.0.1, 5}");
}

/// A base that has to be computed is bound once (`t0` here), and every copied
/// field is read from that binding.
#[test]
fn the_base_is_a_call_result() {
    let src = with_r(concat!(
        "fn make(n: Int) -> R {\n",
        "    R { a: n, b: n, c: n }\n",
        "}\n",
        "let r = R { a: 1, b: 2, c: 3 }\n",
        "let t = R { ..make(4), c: 5 }\n",
    ));
    assert_eq!(read(&src).held("t"), "{t0.0, t0.1, 5}");
    assert_eq!(main_text(&src).matches("(call @make 4)").count(), 1);
}

#[test]
fn the_base_is_an_if_expression() {
    let src = with_r(concat!(
        "let r1 = R { a: 1, b: 2, c: 3 }\n",
        "let r2 = R { a: 10, b: 20, c: 30 }\n",
        "let flag = true\n",
        "let t = R { ..if flag { r1 } else { r2 }, c: 5 }\n",
    ));
    assert_eq!(read(&src).held("t"), "{t0.0, t0.1, 5}");
    assert_eq!(main_text(&src).matches("(if %flag").count(), 1);
}

#[test]
fn the_base_is_a_match_or_a_block() {
    let src = with_r(concat!(
        "let r1 = R { a: 1, b: 2, c: 3 }\n",
        "let r2 = R { a: 10, b: 20, c: 30 }\n",
        "let n = 1\n",
        "let t = R { ..match n {\n",
        "    0 => r1\n",
        "    _ => r2\n",
        "}, c: 5 }\n",
        "let u = R { ..{\n",
        "    let k = 4\n",
        "    r1\n",
        "}, a: 7 }\n",
    ));
    let read = read(&src);
    assert_eq!(read.held("t"), "{t0.0, t0.1, 5}");
    // The block's value is `r1`, which the reader sees through.
    assert_eq!(read.held("u"), "{7, 2, 3}");
}

#[test]
fn the_base_is_another_record_update() {
    let src = with_r(concat!(
        "let r = R { a: 1, b: 2, c: 3 }\n",
        "let s = R { a: 10, b: 20, c: 30 }\n",
        "let t = R { ..R { ..r, a: 7 }, c: 5 }\n",
        "let u = R { ..R { ..R { ..s }, b: 8 } }\n",
    ));
    let read = read(&src);
    assert_eq!(read.held("t"), "{7, 2, 5}");
    assert_eq!(read.held("u"), "{10, 8, 30}");
}

/// Each update reads the record of the same name bound just before it.
#[test]
fn the_base_is_shadowed_by_the_result() {
    let src = with_r(concat!(
        "let r = R { a: 1, b: 2, c: 3 }\n",
        "let r = R { ..r, a: 7 }\n",
        "let r = R { ..r, b: 8 }\n",
        "let r = R { ..r }\n",
    ));
    assert_eq!(
        read(&src).each("r"),
        ["{1, 2, 3}", "{7, 2, 3}", "{7, 8, 3}", "{7, 8, 3}"]
    );
}

// --- where the update is -----------------------------------------------------

#[test]
fn an_update_inside_a_function() {
    let src = with_r(concat!(
        "fn f(p: R, q: R) -> R {\n",
        "    let before = R { a: 10, b: 20, c: 30 }\n",
        "    let local = R { ..q, a: 4 }\n",
        "    let after = R { a: 100, b: 200, c: 300 }\n",
        "    let t = R { ..local, c: 5 }\n",
        "    R { ..t, a: p.a }\n",
        "}\n",
    ));
    let read = read(&src);
    assert_eq!(read.held("local"), "{4, q.1, q.2}");
    assert_eq!(read.held("t"), "{4, q.1, 5}");
    assert_eq!(read.held("f"), "=> {p.0, q.1, 5}");
}

#[test]
fn an_update_inside_a_lambda() {
    let src = with_r(concat!(
        "fn f(p: R) -> (R, Int) -> R {\n",
        "    let own = R { ..p, a: 4 }\n",
        "    |q, n| R { ..own, c: q.c + n }\n",
        "}\n",
        "let set_b = |p: R, n: Int| R { ..p, b: n }\n",
        "let copy = |p: R| R { ..p }\n",
    ));
    let read = read(&src);
    // Temporaries are numbered through the whole function: `t0` and `t1`
    // are the fields `own` copies, `t4` is `q.c` and `t5` the sum.
    assert_eq!(read.held("f"), "=> => {4, p.1, t5}");
    assert_eq!(read.held("set_b"), "=> {p.0, n, p.2}");
    assert_eq!(read.held("copy"), "=> {p.0, p.1, p.2}");
}

#[test]
fn an_update_inside_a_model_body() {
    let src = with_r(concat!(
        "model noisy(p: R) -> R {\n",
        "    let heads = sample(Bernoulli(0.5))\n",
        "    let n = if heads { 1 } else { 0 }\n",
        "    let q = R { ..p, a: n }\n",
        "    observe(Bernoulli(0.5), heads)\n",
        "    R { ..q, c: n }\n",
        "}\n",
    ));
    let read = read(&src);
    assert_eq!(read.held("q"), "{n, p.1, p.2}");
    assert_eq!(read.held("noisy"), "=> {n, p.1, n}");
}

#[test]
fn an_update_inside_a_loop() {
    let src = with_r(concat!(
        "let r = R { a: 1, b: 2, c: 3 }\n",
        "let rs = [r, r]\n",
        "for i in [4, 5] {\n",
        "    let t = R { ..r, b: i }\n",
        "    for (j, x) in zip([6], rs) {\n",
        "        let u = R { ..x, c: j }\n",
        "        let v = R { ..t, a: j }\n",
        "    }\n",
        "}\n",
    ));
    let read = read(&src);
    assert_eq!(read.held("t"), "{1, i, 3}");
    // `t5` is the pair the inner loop is at; the pattern takes it apart.
    assert_eq!(read.held("u"), "{t5.1.0, t5.1.1, t5.0}");
    assert_eq!(read.held("v"), "{t5.0, i, 3}");
}

#[test]
fn an_update_inside_a_branch() {
    let src = with_r(concat!(
        "fn f(p: R, q: R, n: Int) -> R {\n",
        "    if n > 0 {\n",
        "        let t = R { ..p, a: n }\n",
        "        t\n",
        "    } else {\n",
        "        match n {\n",
        "            0 => {\n",
        "                let u = R { ..q, c: n }\n",
        "                u\n",
        "            }\n",
        "            k => {\n",
        "                let v = R { ..q, b: k }\n",
        "                v\n",
        "            }\n",
        "        }\n",
        "    }\n",
        "}\n",
    ));
    let read = read(&src);
    assert_eq!(read.held("t"), "{n, p.1, p.2}");
    assert_eq!(read.held("u"), "{q.0, q.1, n}");
    assert_eq!(read.held("v"), "{q.0, <pattern>, q.2}");
}

/// Updates as operands of one expression: the temporaries of the first are
/// in scope while the second reads its base.
#[test]
fn several_updates_in_one_expression() {
    let src = with_r(concat!(
        "let r0 = R { a: 100, b: 200, c: 300 }\n",
        "let r1 = R { a: 1, b: 2, c: 3 }\n",
        "let r2 = R { a: 10, b: 20, c: 30 }\n",
        "let both = (R { ..r1, c: 5 }, R { ..r2, a: 7 }, R { ..r0, b: R { ..r1 }.c })\n",
    ));
    assert_eq!(
        read(&src).held("both"),
        "{{1, 2, 5}, {7, 20, 30}, {100, 3, 300}}"
    );
}

/// Records of the same type before and after the base, and other bindings
/// between them: none of them is read.
#[test]
fn other_records_around_the_base_are_left_alone() {
    let src = with_r(concat!(
        "let before = R { a: 100, b: 200, c: 300 }\n",
        "let x = 0\n",
        "let base = R { a: 1, b: 2, c: 3 }\n",
        "let y = (x, x)\n",
        "let after = R { a: 10, b: 20, c: 30 }\n",
        "let z = [after, before]\n",
        "let t = R { ..base, b: 8 }\n",
        "let later = R { a: 1000, b: 2000, c: 3000 }\n",
        "let u = R { ..base, a: 7 }\n",
        "let w = R { ..before }\n",
    ));
    let read = read(&src);
    assert_eq!(read.held("t"), "{1, 8, 3}");
    assert_eq!(read.held("u"), "{7, 2, 3}");
    assert_eq!(read.held("w"), "{100, 200, 300}");
}
