//! Addresses (plan-3 spec § 6, § 10 row "адреса").
//!
//! The machine-level tests use a minimal inference driver: run the program to
//! its `infer`, then run that model and record the address of every stop. This
//! is exactly the transitional interface plan 4 builds on.

mod common;

use common::compile;
use probrel_core::Program;
use probrel_machine::{Machine, Step, Value, run};

const FUEL: u64 = 10_000_000;

/// The model the program's `infer` was given.
fn model_of<'p>(program: &'p Program, fuel: &mut u64) -> Machine<'p> {
    let mut sink = Vec::new();
    match run(Machine::new(program), fuel, &mut sink) {
        Step::Infer { model, .. } => match model {
            Value::Model(model) => Machine::start_model(program, &model),
            _ => panic!("`infer` takes a model"),
        },
        _ => panic!("the program must reach `infer`"),
    }
}

/// Runs the machine to the end, recording every stop as `kind@address`.
fn collect(mut machine: Machine<'_>, fuel: &mut u64) -> Vec<String> {
    let mut sink = Vec::new();
    let mut seen = Vec::new();
    loop {
        match run(machine, fuel, &mut sink) {
            Step::Done(_) => return seen,
            Step::Factor { k, .. } => {
                seen.push(format!("factor@{}", k.addr()));
                machine = k.resume(Value::Unit);
            }
            Step::Sample { addr, k, .. } => {
                seen.push(format!("sample@{addr}"));
                machine = k.resume(Value::Int(0));
            }
            Step::Observe { addr, k, .. } => {
                seen.push(format!("observe@{addr}"));
                machine = k.resume(Value::Unit);
            }
            Step::Infer { addr, k, .. } => {
                seen.push(format!("infer@{addr}"));
                machine = k.resume(Value::Unit);
            }
            Step::Error(e) => panic!("{}: {}", e.code, e.message),
            Step::OutOfFuel(_) => panic!("out of fuel"),
        }
    }
}

fn stops(src: &str) -> String {
    let program = compile(src);
    let mut fuel = FUEL;
    let machine = model_of(&program, &mut fuel);
    collect(machine, &mut fuel).join("\n")
}

const LEAF: &str = "model leaf(k: Int) -> Int {\n    factor(0.0)\n    k\n}\n";

/// Entering a model adds a level, returning from it restores the previous one,
/// and repeated calls from one site differ by the entry number.
#[test]
fn levels_follow_model_calls() {
    let src = format!(
        "{LEAF}\
model mid(k: Int) -> Int {{\n\
    let a = leaf(k)\n\
    let b = leaf(k + 1)\n\
    a + b\n\
}}\n\
model root() -> Int {{\n\
    let x = mid(1)\n\
    let y = mid(2)\n\
    for i in range(0, 2) {{\n\
        let z = leaf(i)\n\
    }}\n\
    x + y\n\
}}\n\
let d = infer(Enumerate, root())\n"
    );
    insta::assert_snapshot!(stops(&src), @r#"
    factor@site2#0/site0#0
    factor@site2#0/site1#0
    factor@site3#0/site0#0
    factor@site3#0/site1#0
    factor@site4#0
    factor@site4#1
    "#);
}

/// Different branches reach different sites, so their addresses differ.
#[test]
fn branches_give_different_addresses() {
    let src = format!(
        "{LEAF}\
model branch(flag: Bool) -> Int {{\n\
    if flag {{ leaf(1) }} else {{ leaf(2) }}\n\
}}\n\
model root() -> Int {{\n\
    let a = branch(true)\n\
    let b = branch(false)\n\
    a + b\n\
}}\n\
let d = infer(Enumerate, root())\n"
    );
    insta::assert_snapshot!(stops(&src), @r#"
    factor@site2#0/site0#0
    factor@site3#0/site1#0
    "#);
}

/// A model that returns from inside a branch still restores the caller's level:
/// `PopModelK` is on the continuation even for a tail call.
#[test]
fn an_early_return_restores_the_level() {
    let src = format!(
        "{LEAF}\
model early(flag: Bool) -> Int {{\n\
    if flag {{ leaf(1) }} else {{ 0 }}\n\
}}\n\
model root() -> Int {{\n\
    let a = early(true)\n\
    factor(1.0)\n\
    a\n\
}}\n\
let d = infer(Enumerate, root())\n"
    );
    insta::assert_snapshot!(stops(&src), @r#"
    factor@site1#0/site0#0
    factor@<корень>
    "#);
}

/// `sample`, `observe` and `infer` take the number of the access to their own
/// site on the current level.
#[test]
fn counters_are_per_site_and_per_level() {
    let src = "model inner() -> Int {\n\
    1\n\
}\n\
model root() -> Int {\n\
    for i in range(0, 2) {\n\
        let d = infer(Enumerate, inner())\n\
    }\n\
    let s = sample(infer(Enumerate, inner()))\n\
    observe(infer(Enumerate, inner()), s)\n\
    s\n\
}\n\
let d = infer(Enumerate, root())\n";
    insta::assert_snapshot!(stops(src), @r#"
    infer@site0#0
    infer@site0#1
    infer@site1#0
    sample@site2#0
    infer@site3#0
    observe@site4#0
    "#);
}

/// Copying machine state is O(1) and the copies are independent: resuming the
/// same stop twice replays the same addresses.
#[test]
fn copies_of_a_stop_replay_independently() {
    let src = format!(
        "{LEAF}\
model root() -> Int {{\n\
    let a = leaf(1)\n\
    let b = leaf(2)\n\
    for i in range(0, 2) {{\n\
        let c = leaf(i)\n\
    }}\n\
    a + b\n\
}}\n\
let d = infer(Enumerate, root())\n"
    );
    let program = compile(&src);
    let mut fuel = FUEL;
    let mut sink = Vec::new();
    let machine = model_of(&program, &mut fuel);
    // Stop at the first `factor`, then continue from it twice.
    let (prefix, k) = match run(machine, &mut fuel, &mut sink) {
        Step::Factor { k, .. } => (format!("factor@{}", k.addr()), k),
        _ => panic!("the first stop is a factor"),
    };
    let first = collect(k.clone().resume(Value::Unit), &mut fuel);
    let second = collect(k.resume(Value::Unit), &mut fuel);
    assert_eq!(first, second, "the copies must see the same addresses");
    let all = std::iter::once(prefix).chain(first).collect::<Vec<_>>();
    insta::assert_snapshot!(all.join("\n"), @r#"
    factor@site0#0
    factor@site1#0
    factor@site2#0
    factor@site2#1
    "#);
}
