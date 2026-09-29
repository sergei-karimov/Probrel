//! A witness program for every error code (plan-6 spec § 4, task 5).
//!
//! The registries say which codes exist; this file says how to produce each one. A
//! code with no witness is a gap that has to be written down with a reason, not left
//! for someone to notice — and the test at the bottom walks the registries, so a code
//! added tomorrow fails this file until it has either a witness or a recorded reason.
//!
//! Note what holds this together. For `Builtin` and `Strategy` the compiler enforces
//! completeness, because they are enums and the matrix matches on them. Codes are
//! strings, so no `match` over them can be exhaustive: here completeness is held by a
//! **test** that compares the witness table against the registry. That is weaker than
//! a compile error and stronger than a convention, and the difference is worth
//! knowing.

use kestrel_infer::{Limits, run_program};

/// The first stage that produced a diagnostic, and the codes it produced.
fn diagnose(src: &str, limits: &Limits) -> Vec<&'static str> {
    let parsed = kestrel_syntax::parse(src);
    if !parsed.diagnostics.is_empty() {
        return parsed.diagnostics.iter().map(|d| d.code).collect();
    }
    let checked = kestrel_types::check(&parsed.program);
    if !checked.diagnostics.is_empty() {
        return checked.diagnostics.iter().map(|d| d.code).collect();
    }
    let program = kestrel_core::lower(&checked.hir.expect("no diagnostics, so HIR exists"));
    let mut out = Vec::new();
    match run_program(&program, &mut out, limits, 0) {
        Ok(()) => Vec::new(),
        Err(e) => vec![e.code],
    }
}

/// How a code is produced: a program, and the limits it needs.
struct Witness {
    code: &'static str,
    src: String,
    limits: Limits,
}

fn w(code: &'static str, src: impl Into<String>) -> Witness {
    Witness {
        code,
        src: src.into(),
        limits: Limits::default(),
    }
}

fn w_limits(code: &'static str, src: impl Into<String>, limits: Limits) -> Witness {
    Witness {
        code,
        src: src.into(),
        limits,
    }
}

/// Codes with no witness here, each with the reason. A reason is not an excuse: it
/// says where the code *is* covered, or why it cannot be reached from a program.
const GAPS: &[(&str, &str)] = &[(
    "K0505",
    "«вероятностная конструкция без драйвера вывода» недостижима из программы: \
     через `kestrel run` драйвер есть всегда, а машина без него запускается только \
     из тестов самой машины — свидетель живёт в `kestrel-machine/tests/errors.rs`",
)];

fn witnesses() -> Vec<Witness> {
    let deep = format!("let x = 1{}\n", " + 1".repeat(50_000));
    vec![
        // --- Syntax, K00xx ---
        w("K0001", "let x = §\n"),
        w("K0002", "/* не закрыт\nlet x = 1\n"),
        w("K0003", "let x = 99999999999999999999999\n"),
        w("K0004", "let s = \"\\q\"\n"),
        w("K0010", "let x =\n"),
        w("K0011", "let x = (1,)\n"),
        w("K0012", deep),
        // --- Checking, K01xx–K04xx ---
        w("K0101", "print(nope)\n"),
        w(
            "K0102",
            "fn f() -> Int {\n    1\n}\nfn f() -> Int {\n    2\n}\nprint(1)\n",
        ),
        w("K0103", "fn f(x: Nope) -> Int {\n    1\n}\nprint(1)\n"),
        w("K0104", "fn f(x: List) -> Int {\n    1\n}\nprint(1)\n"),
        w("K0105", "let a = 1\nfn f() -> Int {\n    a\n}\nprint(1)\n"),
        // A model or an effect used as a value — *not* an enum constructor, which is
        // a perfectly good function value. The first version of this witness assumed
        // otherwise and produced no diagnostic at all, which is how the table earns
        // its keep: it makes you learn what a code means instead of what you assumed.
        w(
            "K0106",
            "model m() -> Int {\n    1\n}\nlet x = m\nprint(1)\n",
        ),
        w("K0201", "let x: Int = true\nprint(1)\n"),
        w("K0202", "fn f(a: Int) -> Int {\n    a\n}\nprint(f(1, 2))\n"),
        w("K0203", "let x = 1\nprint(x(2))\n"),
        w("K0204", "let f = |x| x(x)\nprint(1)\n"),
        w("K0205", "print(Bernoulli(0.3).mean)\n"),
        w("K0301", "print(sample(Bernoulli(0.5)))\n"),
        w(
            "K0401",
            "enum E { A, B }\nlet x = match A {\n    A => 1\n}\nprint(x)\n",
        ),
        w(
            "K0402",
            "enum E { A, B }\nlet x = match A {\n    A => 1\n    A => 2\n    B => 3\n}\nprint(x)\n",
        ),
        w("K0403", "enum E { A, B }\nlet A = A\nprint(1)\n"),
        // --- Runtime, K05xx ---
        w("K0501", "print(1 / 0)\n"),
        w("K0502", "let xs: List<Int> = []\nprint(head(xs))\n"),
        w(
            "K0503",
            "let a = Normal(0.0, 1.0)\nlet b = Normal(0.0, 1.0)\nprint(a == b)\n",
        ),
        w_limits(
            "K0504",
            "fn count(n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        count(n - 1)\n    }\n}\nprint(count(1000))\n",
            Limits {
                fuel: 100,
                ..Limits::default()
            },
        ),
        w("K0506", "print(Normal(0.0, -1.0).mean)\n"),
        w(
            "K0507",
            "model m() -> Int {\n    sample(Poisson(2.0))\n}\nlet d = infer(Enumerate, m())\nprint(d.mean)\n",
        ),
        w("K0508", "print(len(Binomial(100000000, 0.5).table))\n"),
        w_limits(
            "K0509",
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel outer(depth: Int) -> Int {\n    if depth == 0 {\n        sample(UniformInt(1, 2))\n    } else {\n        sample(infer(Forward(1), outer(depth - 1)))\n    }\n}\nlet d = infer(Forward(1), outer(5))\nprint(d.mean)\n",
            Limits {
                max_depth: 2,
                ..Limits::default()
            },
        ),
        w("K0510", "print(Beta(2.0, 3.0).quantile(0.5))\n"),
        w(
            "K0512",
            "model m() -> Int {\n    let x = sample(UniformInt(1, 2))\n    condition(false)\n    x\n}\nlet d = infer(Importance(10), m())\nprint(d.mean)\n",
        ),
    ]
}

#[test]
fn every_witness_produces_its_code() {
    let mut wrong = Vec::new();
    for witness in witnesses() {
        let codes = diagnose(&witness.src, &witness.limits);
        if !codes.contains(&witness.code) {
            wrong.push(format!(
                "{}: получено {:?}\n    программа: {}",
                witness.code,
                codes,
                witness.src.replace('\n', " ⏎ ")
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "свидетели, не дающие своего кода:\n{}",
        wrong.join("\n")
    );
}

/// The completeness check: every code in every registry has either a witness or a
/// recorded gap, and no witness names a code that no registry declares.
#[test]
fn every_code_has_a_witness_or_a_recorded_gap() {
    let registered: Vec<&str> = kestrel_syntax::codes::ALL
        .iter()
        .chain(kestrel_types::codes::ALL)
        .chain(kestrel_machine::codes::ALL)
        .map(|(c, _)| *c)
        .collect();
    let witnessed: Vec<&str> = witnesses().iter().map(|w| w.code).collect();

    let mut missing = Vec::new();
    for code in &registered {
        let covered = witnessed.contains(code) || GAPS.iter().any(|(c, _)| c == code);
        if !covered {
            missing.push(*code);
        }
    }
    assert!(
        missing.is_empty(),
        "коды без свидетеля и без записанного пробела: {missing:?}"
    );

    let mut unknown = Vec::new();
    for code in witnessed.iter().chain(GAPS.iter().map(|(c, _)| c)) {
        if !registered.contains(code) {
            unknown.push(*code);
        }
    }
    assert!(
        unknown.is_empty(),
        "свидетели для кодов, которых нет ни в одном регистре: {unknown:?}"
    );
}
