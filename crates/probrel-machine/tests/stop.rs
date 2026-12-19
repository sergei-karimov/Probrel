//! The host stops a run from outside: a request, the first one wins, a cancel flag.

mod common;

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use common::compile;
use probrel_machine::{Machine, Step, Stop, run_with_stop};

const ENDLESS: &str = "\
fn loop_(n: Int) -> Int { loop_(n + 1) }
print(loop_(0))
";

fn error_of(stop: &Stop) -> (String, String) {
    let program = compile(ENDLESS);
    let mut fuel = u64::MAX;
    let mut out = Vec::new();
    match run_with_stop(Machine::new(&program), &mut fuel, &mut out, stop) {
        Step::Error(e) => (e.code.to_string(), e.message),
        _ => panic!("the run was expected to end with an error"),
    }
}

#[test]
fn a_requested_stop_ends_the_run_with_its_code() {
    let stop = Stop::new();
    stop.request("X0001", "стоп");
    assert_eq!(error_of(&stop), ("X0001".to_string(), "стоп".to_string()));
}

#[test]
fn the_first_request_wins() {
    let stop = Stop::new();
    stop.request("X0001", "первый");
    stop.request("X0002", "второй");
    assert_eq!(stop.reason(), Some(("X0001", "первый".to_string())));
}

#[test]
fn a_cancel_flag_set_from_another_thread_stops_an_endless_program() {
    let flag = Arc::new(AtomicBool::new(false));
    let stop = Stop::with_cancel(flag.clone(), "X0002", "отмена");
    let setter = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        flag.store(true, Ordering::Relaxed);
    });
    let started = Instant::now();
    assert_eq!(error_of(&stop), ("X0002".to_string(), "отмена".to_string()));
    assert!(started.elapsed() < Duration::from_secs(2));
    setter.join().unwrap();
}

/// Sets the cancel flag on the first output.
struct CancelOnWrite(Arc<AtomicBool>);

impl std::io::Write for CancelOnWrite {
    fn write(&mut self, buf: &[u8]) -> std::io::Result<usize> {
        self.0.store(true, Ordering::Relaxed);
        Ok(buf.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// A step that costs more than one unit of fuel must not jump over the point
/// where the machine looks at the cancel flag: a loop whose every iteration
/// jumps over it the same way would never be cancelled (issue #15). Each `k`
/// shifts where the costly step falls, so one of them lines it up.
#[test]
fn costly_steps_do_not_skip_the_cancel_check() {
    for k in 1000..1100 {
        let source = format!(
            "fn loop_(n: Int) -> Int {{\n  let xs = range(0, {k})\n  loop_(n + len(xs))\n}}\n\
             print(0)\nprint(loop_(0))\n"
        );
        let program = compile(&source);
        let flag = Arc::new(AtomicBool::new(false));
        let stop = Stop::with_cancel(flag.clone(), "X0002", "отмена");
        let mut fuel = 1_000_000;
        let mut out = CancelOnWrite(flag);
        match run_with_stop(Machine::new(&program), &mut fuel, &mut out, &stop) {
            Step::Error(e) => assert_eq!(e.code, "X0002", "k = {k}"),
            _ => panic!("k = {k}: the run was not cancelled"),
        }
        assert!(
            fuel > 1_000_000 - 4096,
            "k = {k}: cancelled late, fuel {fuel}"
        );
    }
}
