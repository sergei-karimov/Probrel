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
//!
//! Two more things a witness has to earn, not just its code:
//!
//! - **its code first.** A program that raises the right code *and* a spurious one
//!   ahead of it is not a witness for the right code — it is a witness for whichever
//!   diagnostic the pipeline reports first. So the check is `codes.first()`, not
//!   `codes.contains`; a witness whose diagnostics legitimately cascade would need a
//!   declared list compared whole, not a relaxed `contains` — none of the 34 below
//!   needed that, checked by dumping every diagnostic of every witness once while
//!   writing this file;
//! - **the message names something.** Where the message quotes a culprit — a name, a
//!   type, a count, a distribution — `contains` holds that culprit, read off the
//!   *program* (what identifier it used, what counts its call/definition imply), never
//!   copied from the message text itself. Where the message is the same words
//!   regardless of the program (an unterminated comment, a one-element tuple, a
//!   step limit), `contains` holds a subject word instead — not "message is
//!   non-empty", because a message rewritten to a different topic still has to fail
//!   this. Every needle is at least three characters and, where the source writes the
//!   name in backticks, includes them — a bare `"a"` would be satisfied by the letter
//!   inside `` `Gamma` `` (task 3 already paid for that lesson once).

use probrel_infer::{Limits, run_program};

/// The first stage that produced a diagnostic, and every code and message it gave, in
/// order. Only the first pair is what a witness is judged by; the rest is context for
/// a failure message, and the eventual home of a witness whose stage legitimately
/// cascades.
fn diagnose(src: &str, limits: &Limits) -> Vec<(&'static str, String)> {
    let parsed = probrel_syntax::parse(src);
    if !parsed.diagnostics.is_empty() {
        return parsed
            .diagnostics
            .iter()
            .map(|d| (d.code, d.message.clone()))
            .collect();
    }
    let checked = probrel_types::check(&parsed.program);
    if !checked.diagnostics.is_empty() {
        return checked
            .diagnostics
            .iter()
            .map(|d| (d.code, d.message.clone()))
            .collect();
    }
    let program = probrel_core::lower(&checked.hir.expect("no diagnostics, so HIR exists"));
    let mut out = Vec::new();
    match run_program(&program, &mut out, limits, 0) {
        Ok(()) => Vec::new(),
        Err(e) => vec![(e.code, e.message)],
    }
}

/// How a code is produced: a program, the limits it needs, and the substrings its
/// message is required to contain — the culprit the message names, or the subject
/// word that stands in for one when the message is static (see the file docs).
struct Witness {
    code: &'static str,
    src: String,
    limits: Limits,
    contains: Vec<&'static str>,
}

fn w(code: &'static str, src: impl Into<String>, contains: &[&'static str]) -> Witness {
    Witness {
        code,
        src: src.into(),
        limits: Limits::default(),
        contains: contains.to_vec(),
    }
}

fn w_limits(
    code: &'static str,
    src: impl Into<String>,
    limits: Limits,
    contains: &[&'static str],
) -> Witness {
    Witness {
        code,
        src: src.into(),
        limits,
        contains: contains.to_vec(),
    }
}

/// Codes with no witness here, each with the reason. A reason is not an excuse: it
/// says where the code *is* covered, or why it cannot be reached from a program. A
/// recorded gap has no `contains` for the same reason it has no program: there is no
/// message to check.
const GAPS: &[(&str, &str)] = &[(
    "P0505",
    "«вероятностная конструкция без драйвера вывода» недостижима из программы: \
     через `probrel run` драйвер есть всегда, а машина без него запускается только \
     из тестов самой машины — свидетель живёт в `probrel-machine/tests/errors.rs`",
)];

fn witnesses() -> Vec<Witness> {
    let deep = format!("let x = 1{}\n", " + 1".repeat(50_000));
    vec![
        // --- Syntax, P00xx ---
        w("P0001", "let x = §\n", &["`§`"]),
        w(
            "P0002",
            "/* не закрыт\nlet x = 1\n",
            // Static message (`lexer.rs`): fixed text, no program content quoted.
            &["комментарий"],
        ),
        w(
            "P0003",
            "let x = 99999999999999999999999\n",
            &["`99999999999999999999999`"],
        ),
        w(
            "P0004",
            "let s = \"\\q\"\n",
            // Static message: it lists the escapes that *are* valid, never the one
            // the program wrote (`\q` never appears in the text).
            &["escape-последовательность"],
        ),
        w(
            "P0010",
            "let x =\n",
            // Dynamic: "выражение" is what this call site expects, "конец файла" is
            // `TokenKind::Eof::describe()` — both follow from the program's shape.
            &["выражение", "конец файла"],
        ),
        w(
            "P0011",
            "let x = (1,)\n",
            // Static message (`expr.rs`): fixed text regardless of the element.
            &["кортеж"],
        ),
        w(
            "P0012",
            deep,
            // Static message: names the fixed nesting bound, not this program's depth.
            &["вложенность"],
        ),
        // --- Checking, P01xx–P04xx ---
        w("P0101", "print(nope)\n", &["`nope`"]),
        w(
            "P0102",
            "fn f() -> Int {\n    1\n}\nfn f() -> Int {\n    2\n}\nprint(1)\n",
            &["`f`"],
        ),
        w(
            "P0103",
            "fn f(x: Nope) -> Int {\n    1\n}\nprint(1)\n",
            &["`Nope`"],
        ),
        w(
            "P0104",
            "fn f(x: List) -> Int {\n    1\n}\nprint(1)\n",
            // `List` takes 1 argument; the program gives it none.
            &["`List`", "передано 0"],
        ),
        w(
            "P0105",
            "let a = 1\nfn f() -> Int {\n    a\n}\nprint(1)\n",
            &["`a`"],
        ),
        // A model or an effect used as a value — *not* an enum constructor, which is
        // a perfectly good function value. The first version of this witness assumed
        // otherwise and produced no diagnostic at all, which is how the table earns
        // its keep: it makes you learn what a code means instead of what you assumed.
        w(
            "P0106",
            "model m() -> Int {\n    1\n}\nlet x = m\nprint(1)\n",
            &["модель `m`"],
        ),
        w(
            "P0107",
            "record Company { revenue: Float }\nlet c = Company { revenue: 1.0 }\nlet x = c.revenu\n",
            &["`revenu`", "поле"],
        ),
        w(
            "P0108",
            "record Company { country: String, revenue: Float }\nlet c = Company { country: \"EE\" }\n",
            &["`revenue`", "поле"],
        ),
        w(
            "P0109",
            "record Company { country: String, country: String }\nprint(1)\n",
            &["`country`", "дважды"],
        ),
        w(
            "P0110",
            "record Company { revenue: Float }\nlet c = Company(1.0)\n",
            &["`Company`", "позиционного"],
        ),
        w(
            "P0201",
            "let x: Int = true\nprint(1)\n",
            &["`Int`", "`Bool`"],
        ),
        w(
            "P0202",
            "fn f(a: Int) -> Int {\n    a\n}\nprint(f(1, 2))\n",
            // `f` takes 1 argument (from its definition); the call passes 2.
            &["ожидалось 1", "передано 2"],
        ),
        w(
            "P0203",
            "let x = 1\nprint(x(2))\n",
            // `x` is `Int` (from the literal `1`), and that is what gets called.
            &["`Int`"],
        ),
        w(
            "P0204",
            "let f = |x| x(x)\nprint(1)\n",
            // Static in spirit: the type variables named in the message are fresh
            // internal names, not anything the program wrote, so the check names the
            // shape of the failure instead of pinning names an allocator assigns.
            &["бесконечный"],
        ),
        w(
            "P0205",
            "print(Bernoulli(0.3).mean)\n",
            // `mean` needs `Dist<N: Num>`; `Bernoulli` builds a `Dist<Bool>`, and
            // `Bool` is not `Num` — the culprit type follows from that signature.
            &["`Bool`"],
        ),
        w(
            "P0206",
            "fn f(company: Int) -> Int { company }\nprint(f(revenue: 1))\n",
            &["`revenue`", "такого параметра"],
        ),
        w(
            "P0207",
            // Each line doubles the depth of the type: `w11` maps `'a` to a
            // list 2048 levels deep, one level past the bound with its arrow.
            (1..=11).fold("let w0 = |x| [x]\n".to_owned(), |src, i| {
                src + &format!("let w{i} = |x| w{}(w{}(x))\n", i - 1, i - 1)
            }) + "print(1)\n",
            &["2048"],
        ),
        w(
            "P0208",
            // Each line doubles the size of the type: `p13` has 32 767 nodes,
            // past the bound of 16 384, in only 14 levels.
            (1..=13).fold("let p0 = (1, 1)\n".to_owned(), |src, i| {
                src + &format!("let p{i} = (p{}, p{})\n", i - 1, i - 1)
            }) + "print(1)\n",
            &["16384"],
        ),
        w("P0301", "print(sample(Bernoulli(0.5)))\n", &["`sample`"]),
        w(
            "P0401",
            "enum E { A, B }\nlet x = match A {\n    A => 1\n}\nprint(x)\n",
            // The match covers `A`; `B` is the enum's only other variant.
            &["`B`"],
        ),
        w(
            "P0402",
            "enum E { A, B }\nlet x = match A {\n    A => 1\n    A => 2\n    B => 3\n}\nprint(x)\n",
            // Static message (`exhaustive.rs`): fixed text, no arm is named.
            &["ветка"],
        ),
        w(
            "P0403",
            "enum E { A, B }\nlet A = A\nprint(1)\n",
            // Same exhaustiveness check as P0401, over the pattern's type: `B` is the
            // variant the irrefutable `let` does not cover.
            &["`B`"],
        ),
        w(
            "P0404",
            format!(
                "let ({}) = ({})\n",
                vec!["_"; 4097].join(", "),
                vec!["0"; 4097].join(", ")
            ),
            &["4096"],
        ),
        // --- Runtime, P05xx ---
        w(
            "P0501",
            "print(1 / 0)\n",
            // One of three fixed strings, picked by which arithmetic op failed; `/`
            // with a zero divisor selects "деление на ноль".
            &["деление"],
        ),
        w(
            "P0502",
            "let xs: List<Int> = []\nprint(head(xs))\n",
            &["`head`"],
        ),
        w(
            "P0503",
            "let a = Normal(0.0, 1.0)\nlet b = Normal(0.0, 1.0)\nprint(a == b)\n",
            // Static message: fixed text, no type is named.
            &["сравнивать"],
        ),
        w_limits(
            "P0504",
            "fn countdown(n: Int) -> Int {\n    if n == 0 {\n        0\n    } else {\n        countdown(n - 1)\n    }\n}\nprint(countdown(1000))\n",
            Limits {
                fuel: 100,
                ..Limits::default()
            },
            // Static message: names the exhausted limit, not a step count.
            &["лимит шагов"],
        ),
        w(
            "P0506",
            "print(Normal(0.0, -1.0).mean)\n",
            &["`Normal`", "`σ`"],
        ),
        w(
            "P0507",
            "model m() -> Int {\n    sample(Poisson(2.0))\n}\nlet d = infer(Enumerate, m())\nprint(d.mean)\n",
            &["`Enumerate`", "`Poisson`"],
        ),
        w(
            "P0508",
            "print(len(Binomial(100000000, 0.5).table))\n",
            &["`table`", "`Binomial`"],
        ),
        w_limits(
            "P0509",
            "model inner() -> Int {\n    sample(UniformInt(1, 2))\n}\nmodel outer(depth: Int) -> Int {\n    if depth == 0 {\n        sample(UniformInt(1, 2))\n    } else {\n        sample(infer(Forward(1), outer(depth - 1)))\n    }\n}\nlet d = infer(Forward(1), outer(5))\nprint(d.mean)\n",
            Limits {
                max_depth: 2,
                ..Limits::default()
            },
            // `max_depth` is this witness's own limit, not a value read off the
            // program's structure — declared here, not guessed from the output.
            &["глубже 2 уровней"],
        ),
        w(
            "P0510",
            "print(Beta(2.0, 3.0).quantile(0.5))\n",
            // `Beta` is a `Dist::Builtin`, hence "встроенного" (§ `Dist::kind`).
            &["`quantile`", "встроенного"],
        ),
        // Observing a continuous value against a distribution of samples. § 7.2 has
        // promised this error since v0.1 and nothing raised it until the conformance
        // frame asked for a witness — the code was added because this table demanded
        // one, which is the mechanism working as designed.
        w(
            "P0513",
            "model inner() -> Float {\n    sample(Normal(0.0, 1.0))\n}\nmodel m() -> Int {\n    let d = infer(Forward(4), inner())\n    observe(d, 0.5)\n    1\n}\nlet r = infer(Forward(2), m())\nprint(r.mean)\n",
            // Static message: names the topic (a distribution of samples, a
            // continuous observation), not anything this program contributes.
            &["эмпирическом", "непрерывном"],
        ),
        w(
            "P0512",
            "model m() -> Int {\n    let x = sample(UniformInt(1, 2))\n    condition(false)\n    x\n}\nlet d = infer(Importance(10), m())\nprint(d.mean)\n",
            // `Importance(10)` is 10 executions, named in the message.
            &["`Importance`", "10 выполнениях"],
        ),
        // A computation with no admissible number (stage 2 spec § 3.5): the message
        // names the operation and the argument the program gave it.
        w("P0514", "print(log(-1.0))\n", &["`log`", "-1.0"]),
    ]
}

#[test]
fn every_witness_produces_its_code_first() {
    let mut wrong = Vec::new();
    for witness in witnesses() {
        let diags = diagnose(&witness.src, &witness.limits);
        let first = diags.first().map(|(c, _)| *c);
        if first != Some(witness.code) {
            wrong.push(format!(
                "{}: первая диагностика {:?} (все коды: {:?})\n    программа: {}",
                witness.code,
                first,
                diags.iter().map(|(c, _)| c).collect::<Vec<_>>(),
                witness.src.replace('\n', " ⏎ ")
            ));
        }
    }
    assert!(
        wrong.is_empty(),
        "свидетели, чья первая диагностика — не их код:\n{}",
        wrong.join("\n")
    );
}

#[test]
fn every_witness_names_its_culprit_or_its_subject() {
    let mut wrong = Vec::new();
    for witness in witnesses() {
        assert!(
            !witness.contains.is_empty(),
            "{}: у свидетеля нет ни одной подстроки — проверка сообщения для него \
             ничего не требует",
            witness.code
        );
        for needle in &witness.contains {
            assert!(
                needle.chars().count() >= 3,
                "{}: подстрока {needle:?} короче трёх символов — она проверила бы \
                 не то, что задумано",
                witness.code
            );
        }
        let diags = diagnose(&witness.src, &witness.limits);
        let Some((_, message)) = diags.first() else {
            wrong.push(format!("{}: свидетель не дал диагностики", witness.code));
            continue;
        };
        for needle in &witness.contains {
            if !message.contains(needle) {
                wrong.push(format!(
                    "{}: сообщение не содержит {needle:?}: {message:?}",
                    witness.code
                ));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "свидетели, чьё сообщение не называет виновника/предмет:\n{}",
        wrong.join("\n")
    );
}

/// The completeness check: every code in every registry has either a witness or a
/// recorded gap, and no witness names a code that no registry declares.
#[test]
fn every_code_has_a_witness_or_a_recorded_gap() {
    let registered: Vec<&str> = probrel_syntax::codes::ALL
        .iter()
        .chain(probrel_types::codes::ALL)
        .chain(probrel_machine::codes::ALL)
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
