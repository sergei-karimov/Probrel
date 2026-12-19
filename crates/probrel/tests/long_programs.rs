//! Long programs through the facade, called from a thread with a small stack:
//! what a host does when it embeds the library and calls it from a worker
//! thread (512 KiB is the stack of a secondary thread on macOS).

use probrel::{CompiledProgram, Engine, RunOptions, Source, Status};

/// More statements than a pass that used a stack frame per statement survives,
/// on the compiler's own 16 MiB thread or on the host's.
const LONG: usize = 50_000;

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

fn long_program() -> Source {
    let mut text: String = (0..LONG).map(|i| format!("let x{i} = {i}\n")).collect();
    text.push_str(&format!("print(x{})\n", LONG - 1));
    Source::new("long.probrel", text)
}

fn compile(source: Source) -> CompiledProgram {
    let report = Engine::new().compile(source);
    assert_eq!(report.status, Status::Ok, "{:?}", report.diagnostics);
    report.program.expect("program compiles")
}

#[test]
fn a_long_program_runs_and_is_dropped_on_a_host_thread() {
    let output = on_a_host_thread(|| {
        let program = compile(long_program());
        let report = Engine::new().run(&program, RunOptions::default());
        assert_eq!(report.status, Status::Ok, "{:?}", report.diagnostics);
        // The last handle to the program goes away here, on this thread.
        drop(program);
        report.output
    });
    assert_eq!(output, vec![(LONG - 1).to_string()]);
}

#[test]
fn check_and_run_of_a_long_program_works_on_a_host_thread() {
    let report =
        on_a_host_thread(|| Engine::new().check_and_run(long_program(), RunOptions::default()));
    assert_eq!(report.status, Status::Ok, "{:?}", report.diagnostics);
    assert_eq!(report.output, vec![(LONG - 1).to_string()]);
}

#[test]
fn a_wide_expression_runs_and_is_dropped_on_a_host_thread() {
    // One statement whose operands are all temporaries: the chain is as deep
    // as the list is long without a single extra statement.
    const WIDE: usize = 20_000;
    let text = format!(
        "let xs = [{}]\nprint(len(xs))\n",
        vec!["1 + 1"; WIDE].join(", ")
    );
    let output = on_a_host_thread(|| {
        let program = compile(Source::new("wide.probrel", text));
        let report = Engine::new().run(&program, RunOptions::default());
        assert_eq!(report.status, Status::Ok, "{:?}", report.diagnostics);
        drop(program);
        report.output
    });
    assert_eq!(output, vec![WIDE.to_string()]);
}

#[test]
fn debug_text_of_a_compiled_program_does_not_walk_it() {
    let text = on_a_host_thread(|| {
        let report = Engine::new().compile(long_program());
        assert_eq!(report.status, Status::Ok, "{:?}", report.diagnostics);
        format!("{report:?}")
    });
    assert!(text.contains("long.probrel"), "{text}");
    assert!(text.len() < 1_000, "{} bytes", text.len());
}
