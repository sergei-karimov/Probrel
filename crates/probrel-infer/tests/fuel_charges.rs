//! An `infer` pays its caller one unit of fuel per execution it asks for, before
//! it starts any (issue #15).
//!
//! The fuel limit is per execution, so a strategy count on its own was bounded
//! by nothing: `Forward(10000000000000)` reserved 400 TB up front and aborted
//! the process. Charging the count to the execution that calls `infer` bounds
//! the samples, chain steps and particles of one execution by its fuel.

mod common;

use std::time::{Duration, Instant};

use common::run_with;
use probrel_infer::Limits;
use probrel_machine::codes;

fn limits(fuel: u64) -> Limits {
    Limits {
        fuel,
        ..Limits::default()
    }
}

fn program(strategy: &str) -> String {
    format!("model m() -> Int {{\n    1\n}}\n\nlet d = infer({strategy}, m())\n")
}

/// The least fuel `src` finishes with.
fn fuel_used(src: &str) -> u64 {
    let (mut low, mut high) = (0, Limits::default().fuel);
    assert_eq!(run_with(src, &limits(high), 0).1.map(|e| e.code), None);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        match run_with(src, &limits(mid), 0).1 {
            None => high = mid,
            Some(e) => {
                assert_eq!(e.code, codes::OUT_OF_FUEL, "{e:?}");
                low = mid;
            }
        }
    }
    high
}

#[test]
fn a_huge_strategy_count_runs_out_of_fuel_before_anything_runs() {
    for strategy in [
        "Forward(10000000000000)",
        "Importance(10000000000000)",
        "MH(10000000000000, 0)",
        "MH(1, 9223372036854775807)",
        "SMC(40000000000000)",
    ] {
        let started = Instant::now();
        let (_, error) = run_with(&program(strategy), &Limits::default(), 0);
        assert_eq!(
            error.map(|e| e.code),
            Some(codes::OUT_OF_FUEL),
            "{strategy}"
        );
        assert!(started.elapsed() < Duration::from_secs(2), "{strategy}");
    }
}

#[test]
fn each_execution_a_strategy_asks_for_costs_one_unit() {
    let used = |strategy: &str| fuel_used(&program(strategy));
    assert_eq!(used("Forward(1000)") - used("Forward(1)"), 999);
    assert_eq!(used("Importance(1000)") - used("Importance(1)"), 999);
    assert_eq!(used("SMC(1000)") - used("SMC(1)"), 999);
    // A chain pays for its burn-in too.
    assert_eq!(used("MH(1000, 500)") - used("MH(1, 0)"), 1499);
}

/// The limit is per execution: an `infer` inside a model is paid by that
/// model's execution, not by the program around it.
#[test]
fn a_nested_infer_pays_the_execution_that_calls_it() {
    let nested = |k: u64| {
        format!(
            "model inner() -> Int {{\n    1\n}}\n\
             model outer() -> Int {{\n    let d = infer(Forward({k}), inner())\n    1\n}}\n\
             let d = infer(Forward(3), outer())\n"
        )
    };
    let used = fuel_used(&nested(5000));
    assert!((5000..5100).contains(&used), "{used}");
    assert_eq!(fuel_used(&nested(6000)) - used, 1000);
}
