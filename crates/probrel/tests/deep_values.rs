//! Deeply nested runtime values through the facade, called from a thread with
//! the stack of a secondary thread on macOS (512 KiB): the programs of issue
//! #12, and every inference strategy returning, observing and holding such a
//! value. The machine and inference run on the caller's thread, so nothing they
//! do with a value may take a stack frame per level of it.

use probrel::{Engine, RunOptions, Source, Status};

/// Far deeper than the 10 000 constructors that aborted a debug build.
const DEEP: usize = 100_000;

const NAT: &str = "\
enum N { Z, S(N) }
fn b(n: Int, a: N) -> N { if n == 0 { a } else { b(n - 1, S(a)) } }
fn depth(n: N, k: Int) -> Int { match n { Z => k, S(m) => depth(m, k + 1) } }
";

fn run_on_a_host_thread(text: String) -> Vec<String> {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(512 * 1024)
            .spawn_scoped(scope, move || {
                let report = Engine::new()
                    .check_and_run(Source::new("deep.probrel", text), RunOptions::default());
                assert_eq!(report.status, Status::Ok, "{:?}", report.diagnostics);
                report.output
            })
            .expect("spawn")
            .join()
            .expect("no panic")
    })
}

#[test]
fn a_deep_value_is_built_and_destroyed() {
    let out = run_on_a_host_thread(format!("{NAT}let v = b(1000000, Z)\nprint(1)\n"));
    assert_eq!(out, ["1"]);
}

#[test]
fn a_deep_value_is_printed_compared_and_matched() {
    let out = run_on_a_host_thread(format!(
        "{NAT}let v = b({DEEP}, Z)\n\
         print(to_string(v) == to_string(b({DEEP}, Z)))\n\
         print(v == b({DEEP}, Z))\n\
         print(v == S(b({DEEP}, Z)))\n\
         print(depth(v, 0))\n"
    ));
    assert_eq!(out, ["true", "true", "false", &DEEP.to_string()]);
}

/// Each strategy builds a distribution over two deep values: the outcomes are
/// compared, sorted and canonicalised, then held in traces, chains or
/// particles and destroyed with them.
#[test]
fn every_strategy_returns_deep_values() {
    for strategy in [
        "Forward(4)",
        "Importance(4)",
        "Enumerate",
        "MH(4, 1)",
        "SMC(4)",
    ] {
        let out = run_on_a_host_thread(format!(
            "{NAT}model m() -> N {{\n\
                 let c = sample(Bernoulli(0.5))\n\
                 let v = if c {{ b({DEEP}, Z) }} else {{ b({}, Z) }}\n\
                 observe(Bernoulli(0.5), true)\n\
                 v\n\
             }}\n\
             let d = infer({strategy}, m())\n\
             print(len(table(d)) <= 2)\n\
             print(prob(d, b({DEEP}, Z)) >= 0.0)\n",
            DEEP + 1
        ));
        assert_eq!(out, ["true", "true"], "{strategy}");
    }
}

#[test]
fn a_deep_value_is_observed_against_a_table() {
    let out = run_on_a_host_thread(format!(
        "{NAT}model m(big: N) -> Int {{\n\
             let c = sample(Categorical([(big, 0.5), (Z, 0.5)]))\n\
             observe(Categorical([(big, 0.9), (Z, 0.1)]), c)\n\
             depth(c, 0)\n\
         }}\n\
         print(infer(Enumerate, m(b({DEEP}, Z))).mean > 0.0)\n"
    ));
    assert_eq!(out, ["true"]);
}

#[test]
fn closure_and_model_chains_are_destroyed() {
    let out = run_on_a_host_thread(
        "fn build(n: Int, f: (Int) -> Int) -> (Int) -> Int {\n\
             if n == 0 { f } else { build(n - 1, |x| f(x) + 1) }\n\
         }\n\
         model base() -> Int { 1 }\n\
         model wrap(m: Model<Int>) -> Int { 2 }\n\
         fn models(n: Int, m: Model<Int>) -> Model<Int> {\n\
             if n == 0 { m } else { models(n - 1, wrap(m)) }\n\
         }\n\
         let f = build(1000000, |x| x)\n\
         let m = models(1000000, base())\n\
         print(1)\n"
            .to_string(),
    );
    assert_eq!(out, ["1"]);
}
