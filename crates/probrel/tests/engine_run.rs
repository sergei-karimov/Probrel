use std::sync::Arc;
use std::time::{Duration, Instant};

use probrel::output::split_output;
use probrel::{CancelToken, CompiledProgram, Engine, Limits, RunOptions, Source, Status};

const COIN: &str = include_str!("../../../examples/coin.probrel");
const NESTED_AGENTS: &str = include_str!("../../../examples/nested_agents.probrel");
const RECURSIVE_TREE: &str = include_str!("../../../examples/recursive_tree.probrel");

fn opts(seed: u64) -> RunOptions {
    RunOptions {
        seed,
        ..RunOptions::default()
    }
}

fn compile(name: &str, text: &str) -> CompiledProgram {
    Engine::new()
        .compile(Source::new(name, text))
        .program
        .expect("program compiles")
}

fn printing(n: u32) -> String {
    format!("for i in range(0, {n}) {{\n  print(i)\n}}\n")
}

fn sha256_hex_of(text: &str) -> String {
    use sha2::{Digest, Sha256};
    Sha256::digest(text.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

#[test]
fn run_captures_output_and_metadata() {
    let report = Engine::new().check_and_run(Source::new("coin.probrel", COIN), opts(7));
    assert_eq!(report.status, Status::Ok, "{:?}", report.diagnostics);
    let mut expected = Vec::new();
    // The same program, lowered without the facade.
    let parsed = probrel_syntax::parse(COIN);
    let hir = probrel_types::check(&parsed.program)
        .hir
        .expect("coin checks");
    probrel_infer::run_program(
        &probrel_core::lower(&hir),
        &mut expected,
        &probrel_infer::Limits::default(),
        7,
    )
    .unwrap();
    assert_eq!(
        report.output,
        split_output(&String::from_utf8(expected).unwrap())
    );
    let e = report.execution.expect("execution");
    assert_eq!(e.seed, 7);
    assert_eq!(e.limits, Limits::default());
    assert_eq!(e.source_sha256, sha256_hex_of(COIN));
    assert_eq!(
        e.source_sha256,
        compile("coin.probrel", COIN).source_sha256()
    );
    assert_eq!(e.source_sha256.len(), 64);
    assert_eq!(e.engine_version, env!("CARGO_PKG_VERSION"));
    assert!(e.input_sha256.is_none());
}

#[test]
fn compile_error_has_no_execution_and_no_output() {
    let report = Engine::new().check_and_run(
        Source::new("bad.probrel", "let x: Int = true\n"),
        RunOptions::default(),
    );
    assert_eq!(report.status, Status::CompileError);
    assert!(report.execution.is_none());
    assert!(report.output.is_empty());
    assert_eq!(report.diagnostics[0].code, "P0201");
}

#[test]
fn runtime_error_keeps_output_before_it() {
    let report = Engine::new().check_and_run(
        Source::new("e.probrel", "print(1)\nprint(1 / 0)\n"),
        RunOptions::default(),
    );
    assert_eq!(report.status, Status::RuntimeError);
    assert_eq!(report.output, vec!["1".to_owned()]);
    assert_eq!(report.diagnostics.last().unwrap().code, "P0501");
    assert!(report.execution.is_some());
}

#[test]
fn zero_limit_is_p9008() {
    let program = compile("coin.probrel", COIN);
    let d = Limits::default();
    let cases = [
        (
            Limits { fuel: 0, ..d },
            "лимит `fuel` должен быть больше нуля",
        ),
        (
            Limits { max_paths: 0, ..d },
            "лимит `max-paths` должен быть больше нуля",
        ),
        (
            Limits { max_depth: 0, ..d },
            "лимит `max-depth` должен быть больше нуля",
        ),
        (
            Limits {
                max_depth: probrel::MAX_DEPTH + 1,
                ..d
            },
            "лимит `max-depth` не может быть больше 512",
        ),
        (
            Limits {
                max_depth: u32::MAX,
                ..d
            },
            "лимит `max-depth` не может быть больше 512",
        ),
    ];
    for (limits, message) in cases {
        let report = Engine::new().run(
            &program,
            RunOptions {
                limits,
                ..RunOptions::default()
            },
        );
        assert_eq!(report.status, Status::UsageError);
        assert_eq!(report.diagnostics[0].code, "P9008");
        assert_eq!(report.diagnostics[0].message, message);
        assert!(report.execution.is_none());
    }
}

#[test]
fn max_depth_is_applied() {
    let report = Engine::new().check_and_run(
        Source::new("n.probrel", NESTED_AGENTS),
        RunOptions {
            limits: Limits {
                max_depth: 1,
                ..Limits::default()
            },
            ..RunOptions::default()
        },
    );
    assert_eq!(report.status, Status::RuntimeError);
    assert_eq!(report.diagnostics.last().unwrap().code, "P0509");
}

#[test]
fn output_limit_is_inclusive_at_10000_lines() {
    let engine = Engine::new();
    let ok = engine.check_and_run(Source::new("a.probrel", printing(10_000)), opts(1));
    assert_eq!(ok.status, Status::Ok, "{:?}", ok.diagnostics);
    assert_eq!(ok.output.len(), 10_000);
    let over = engine.check_and_run(Source::new("b.probrel", printing(10_001)), opts(1));
    assert_eq!(over.status, Status::RuntimeError);
    assert_eq!(over.diagnostics.last().unwrap().code, "P9002");
    assert_eq!(over.output.len(), 10_000);
}

#[test]
fn output_byte_limit_is_p9002() {
    let line = "x".repeat(1024 * 1024);
    let text = format!("for i in range(0, 9) {{\n  print(\"{line}\")\n}}\n");
    let report = Engine::new().check_and_run(Source::new("big.probrel", text), opts(1));
    assert_eq!(report.status, Status::RuntimeError);
    assert_eq!(report.diagnostics.last().unwrap().code, "P9002");
    let total: usize = report.output.iter().map(|l| l.len() + 1).sum();
    assert!(total <= 8 * 1024 * 1024, "{total}");
}

#[test]
fn cancel_stops_a_long_run() {
    let program = compile("t.probrel", RECURSIVE_TREE);
    let token = CancelToken::default();
    let t = token.clone();
    let handle = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        t.cancel();
    });
    let start = Instant::now();
    let report = Engine::new().run(
        &program,
        RunOptions {
            limits: Limits {
                fuel: u64::MAX,
                ..Limits::default()
            },
            cancel: Some(token.clone()),
            ..RunOptions::default()
        },
    );
    handle.join().unwrap();
    assert!(token.is_cancelled());
    assert_eq!(report.status, Status::RuntimeError);
    assert_eq!(report.diagnostics.last().unwrap().code, "P9020");
    assert!(start.elapsed() < Duration::from_secs(2));
}

#[test]
fn compile_once_run_many_with_seeds_is_deterministic() {
    let program = compile("coin.probrel", COIN);
    let engine = Engine::new();
    let mut outputs = Vec::new();
    for seed in 1..=4 {
        let a = engine.run(&program, opts(seed)).output;
        let b = engine.run(&program, opts(seed)).output;
        assert_eq!(a, b);
        outputs.push(a);
    }
    outputs.dedup();
    assert!(outputs.len() >= 2);
}

#[test]
fn overflow_then_another_error_still_reports_p9002() {
    let text = format!("{}print(1 / 0)\n", printing(10_001));
    let report = Engine::new().check_and_run(Source::new("o.probrel", text), opts(1));
    assert_eq!(report.status, Status::RuntimeError);
    assert_eq!(report.diagnostics.len(), 1);
    assert_eq!(report.diagnostics[0].code, "P9002");
    assert_eq!(report.output.len(), 10_000);
}

#[test]
fn parallel_runs_do_not_share_stop() {
    use std::sync::Barrier;
    use std::sync::atomic::{AtomicBool, Ordering};

    let program = Arc::new(compile("coin.probrel", COIN));
    let over = Arc::new(compile("over.probrel", &printing(10_001)));
    let reference = Engine::new().run(&program, opts(7)).output;
    let barrier = Arc::new(Barrier::new(9));
    let overflow_done = Arc::new(AtomicBool::new(false));
    let mut handles = Vec::new();
    for _ in 0..8 {
        let (p, b, d, r) = (
            Arc::clone(&program),
            Arc::clone(&barrier),
            Arc::clone(&overflow_done),
            reference.clone(),
        );
        handles.push(std::thread::spawn(move || {
            b.wait();
            // Keep running until the overflowing run is over, so the runs overlap.
            loop {
                let report = Engine::new().run(&p, opts(7));
                assert_eq!(report.status, Status::Ok);
                assert_eq!(report.output, r);
                if d.load(Ordering::SeqCst) {
                    break;
                }
            }
        }));
    }
    let (o, b, d) = (
        Arc::clone(&over),
        Arc::clone(&barrier),
        Arc::clone(&overflow_done),
    );
    let overflow = std::thread::spawn(move || {
        b.wait();
        let report = Engine::new().run(&o, opts(1));
        d.store(true, Ordering::SeqCst);
        report
    });
    let r = overflow.join().unwrap();
    for h in handles {
        h.join().unwrap();
    }
    assert_eq!(r.status, Status::RuntimeError);
    assert_eq!(r.diagnostics.last().unwrap().code, "P9002");
    assert_eq!(r.output.len(), 10_000);
}

#[test]
fn a_cancelled_run_keeps_its_output_and_p9020_has_no_span() {
    let src =
        "print(1)\nprint(2)\nfn forever(n: Int) -> Int { forever(n + 1) }\nprint(forever(0))\n";
    let token = CancelToken::new();
    let t = token.clone();
    let handle = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(50));
        t.cancel();
    });
    let report = Engine::new().check_and_run(
        Source::new("forever.probrel", src),
        RunOptions {
            limits: Limits {
                fuel: u64::MAX,
                ..Limits::default()
            },
            cancel: Some(token),
            ..RunOptions::default()
        },
    );
    handle.join().unwrap();
    assert_eq!(report.status, Status::RuntimeError);
    assert_eq!(report.output, ["1", "2"]);
    let d = report.diagnostics.last().unwrap();
    assert_eq!(d.code, "P9020");
    assert_eq!(d.primary.span, None);
    assert!(d.labels.is_empty());
    let json = serde_json::to_value(d).unwrap();
    assert_eq!(json["primary"]["span"], serde_json::Value::Null);
    assert_eq!(json["phase"], "host");
    assert_eq!(
        d.render(src, false),
        "[P9020] probrel: выполнение отменено\n"
    );
}

#[test]
fn limits_default_to_the_documented_values() {
    assert_eq!(
        Limits::default(),
        Limits {
            fuel: 100_000_000,
            max_paths: 1_000_000,
            max_depth: 16,
        }
    );
}
