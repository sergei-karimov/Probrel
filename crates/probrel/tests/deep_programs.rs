//! The deepest programs the parser accepts (issue #11), through the facade,
//! called from a thread with a small stack: what a host does when it embeds
//! the library and calls it from a worker thread (512 KiB is the stack of a
//! secondary thread on macOS). P0012 promises that a tree this deep is safe
//! for every pass and for its destructor; here every pass runs.

mod deep;

use deep::{Outcome, Shape};
use probrel::{Diagnostic, DumpStage, Engine, RunOptions, Source, Status};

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

fn codes(diagnostics: &[Diagnostic]) -> Vec<&str> {
    diagnostics.iter().map(|d| d.code).collect()
}

/// Runs every pass on the deepest program of `shape`. All reports are made,
/// used and dropped on the host thread: the trees behind them are destroyed
/// there too.
fn through_every_pass(shape: &Shape) {
    let name = shape.name;
    on_a_host_thread(|| {
        let engine = Engine::new();
        // One repetition more and the parser refuses: this is the deepest.
        let deeper = Source::new("deeper.probrel", shape.too_deep_source());
        let report = engine.check(deeper);
        assert_eq!(codes(&report.diagnostics), ["P0012"], "{name}");

        let source = Source::new("deep.probrel", shape.deepest_source());
        let ast = engine.dump(source.clone(), DumpStage::Ast);
        assert_eq!(ast.status, Status::Ok, "{name}: {:?}", ast.diagnostics);
        assert!(!ast.output.is_empty(), "{name}");

        let check = engine.check(source.clone());
        let compile = engine.compile(source.clone());
        let hir = engine.dump(source.clone(), DumpStage::Hir);
        let core = engine.dump(source.clone(), DumpStage::Core);
        let run = engine.check_and_run(source.clone(), RunOptions::default());
        match shape.outcome {
            Outcome::Prints(line) => {
                assert_eq!(check.status, Status::Ok, "{name}: {:?}", check.diagnostics);
                assert_eq!(hir.status, Status::Ok, "{name}: {:?}", hir.diagnostics);
                assert!(!hir.output.is_empty(), "{name}");
                assert_eq!(core.status, Status::Ok, "{name}: {:?}", core.diagnostics);
                assert!(!core.output.is_empty(), "{name}");
                assert_eq!(run.status, Status::Ok, "{name}: {:?}", run.diagnostics);
                assert_eq!(run.output, [line], "{name}");

                let program = compile.program.expect("the program compiles");
                let again = engine.run(&program, RunOptions::default());
                assert_eq!(again.status, Status::Ok, "{name}: {:?}", again.diagnostics);
                assert_eq!(again.output, [line], "{name}");
                // The last handle to the program goes away here, on this thread.
                drop(program);
            }
            Outcome::TypeError(code) => {
                for (pass, status, diagnostics) in [
                    ("check", check.status, &check.diagnostics),
                    ("compile", compile.status, &compile.diagnostics),
                    ("dump hir", hir.status, &hir.diagnostics),
                    ("dump core", core.status, &core.diagnostics),
                    ("run", run.status, &run.diagnostics),
                ] {
                    assert_eq!(status, Status::CompileError, "{name}: {pass}");
                    assert_eq!(codes(diagnostics), [code], "{name}: {pass}");
                }
                assert!(compile.program.is_none(), "{name}");
            }
        }
    });
}

#[test]
fn the_deepest_chains_pass_through_the_engine_on_a_host_thread() {
    deep::CHAINS.iter().for_each(through_every_pass);
}

#[test]
fn the_deepest_nesting_passes_through_the_engine_on_a_host_thread() {
    deep::NESTING.iter().for_each(through_every_pass);
}

#[test]
fn the_deepest_types_pass_through_the_engine_on_a_host_thread() {
    deep::TYPES.iter().for_each(through_every_pass);
}

#[test]
#[ignore = "the type checker takes tens of seconds on each of these in a debug build"]
fn the_deepest_slow_shapes_pass_through_the_engine_on_a_host_thread() {
    deep::SLOW.iter().for_each(through_every_pass);
}
