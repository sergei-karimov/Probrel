//! The host stops an inference run from outside.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::compile;
use probrel_infer::{Limits, run_program, run_program_with};
use probrel_machine::Stop;

#[test]
fn cancel_stops_enumerate_over_unbounded_recursion() {
    let src = include_str!("../../../examples/recursive_tree.probrel")
        .replace("Importance(20000)", "Enumerate");
    let program = compile(&src);
    let flag = Arc::new(AtomicBool::new(false));
    let stop = Stop::with_cancel(flag.clone(), "X0002", "отмена");
    let setter = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        flag.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    let mut out = Vec::new();
    let error = run_program_with(&program, &mut out, &Limits::default(), 0, &stop)
        .expect_err("the run was expected to be cancelled");
    assert_eq!(error.code, "X0002");
    assert!(started.elapsed() < Duration::from_secs(2));
    setter.join().unwrap();
}

#[test]
fn run_program_without_a_stop_is_unchanged() {
    let program = compile(include_str!("../../../examples/coin.probrel"));
    let (mut plain, mut with) = (Vec::new(), Vec::new());
    run_program(&program, &mut plain, &Limits::default(), 7).unwrap();
    run_program_with(&program, &mut with, &Limits::default(), 7, &Stop::new()).unwrap();
    assert!(!plain.is_empty());
    assert_eq!(plain, with);
}
