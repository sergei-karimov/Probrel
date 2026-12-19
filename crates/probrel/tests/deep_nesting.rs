//! Nested `infer` at the largest `max_depth` (issue #16). Each level takes
//! Rust stack; the run goes to a big stack of its own, so the host may call
//! from a thread with a small one: 512 KiB is the stack of a secondary thread
//! on macOS.

use std::time::Duration;

use probrel::{CancelToken, Engine, Limits, MAX_DEPTH, RunOptions, Source, Status};

fn on_a_host_thread<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn_scoped(scope, f)
            .expect("spawn")
            .join()
            .expect("no panic")
    })
}

/// A model that nests `infer` with `strategy` `n` levels deep.
fn nested(strategy: &str, n: u32) -> String {
    format!(
        "model deep(n: Int) -> Int {{\n    if n == 0 {{\n        0\n    }} else {{\n        let d = infer({strategy}, deep(n - 1))\n        sample(d)\n    }}\n}}\n\nprint(infer({strategy}, deep({n})))\n"
    )
}

fn options(max_depth: u32) -> RunOptions {
    RunOptions {
        limits: Limits {
            max_depth,
            ..Limits::default()
        },
        ..RunOptions::default()
    }
}

#[test]
fn the_largest_depth_fits_for_every_strategy_that_finishes() {
    for strategy in ["Forward(1)", "Importance(1)", "SMC(1)", "Enumerate"] {
        // The outer `infer` is one level, the model `MAX_DEPTH - 1` more.
        let src = nested(strategy, MAX_DEPTH - 1);
        let report = on_a_host_thread(|| {
            Engine::new().check_and_run(Source::new("deep.probrel", src), options(MAX_DEPTH))
        });
        assert_eq!(
            report.status,
            Status::Ok,
            "{strategy}: {:?}",
            report.diagnostics
        );
        assert!(!report.output.is_empty(), "{strategy}");
    }
}

#[test]
fn one_level_more_is_p0509() {
    let src = nested("Forward(1)", MAX_DEPTH);
    let report = on_a_host_thread(|| {
        Engine::new().check_and_run(Source::new("deep.probrel", src), options(MAX_DEPTH))
    });
    assert_eq!(report.status, Status::RuntimeError);
    assert_eq!(report.diagnostics[0].code, "P0509");
}

/// `MH(1, 0)` runs its model twice on every level, so a deep nesting never
/// finishes; it takes the most stack of all strategies, though, and reaches the
/// bottom on its first descent. Cancelled after that, it reports the cancel.
#[test]
fn mh_reaches_the_largest_depth_without_overflowing() {
    let src = nested("MH(1, 0)", MAX_DEPTH - 1);
    let token = CancelToken::new();
    let cancel = token.clone();
    let canceller = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs(3));
        cancel.cancel();
    });
    let report = on_a_host_thread(|| {
        Engine::new().check_and_run(
            Source::new("deep.probrel", src),
            RunOptions {
                cancel: Some(token),
                ..options(MAX_DEPTH)
            },
        )
    });
    canceller.join().unwrap();
    assert_eq!(
        report.status,
        Status::RuntimeError,
        "{:?}",
        report.diagnostics
    );
    assert_eq!(report.diagnostics[0].code, "P9020");
}
