//! Compiles a program from source and runs it, the way `kestrel run` does.

#![allow(dead_code)]

use kestrel_core::Program;
use kestrel_machine::{RuntimeError, run_program};

/// Enough for every test here; the fuel tests pass their own limit.
pub const FUEL: u64 = 100_000_000;

/// Parses, checks and lowers; panics with the diagnostics if any appear.
pub fn compile(src: &str) -> Program {
    let parsed = kestrel_syntax::parse(src);
    assert!(
        parsed.diagnostics.is_empty(),
        "parse: {:#?}",
        parsed.diagnostics
    );
    let checked = kestrel_types::check(&parsed.program);
    assert!(
        checked.diagnostics.is_empty(),
        "check: {:#?}",
        checked.diagnostics
    );
    kestrel_core::lower(&checked.hir.expect("no errors, so HIR exists"))
}

/// Output and the error, if the program stopped with one.
pub fn run_with_fuel(src: &str, fuel: u64) -> (String, Option<RuntimeError>) {
    let program = compile(src);
    let mut out = Vec::new();
    let result = run_program(&program, &mut out, fuel);
    let text = String::from_utf8(out).expect("output is UTF-8");
    (text, result.err())
}

/// The program's output; panics if it stops with an error.
pub fn out(src: &str) -> String {
    let (text, error) = run_with_fuel(src, FUEL);
    assert!(error.is_none(), "unexpected error: {:#?}", error);
    text
}

/// The error the program stops with; panics if it succeeds.
pub fn err(src: &str) -> RuntimeError {
    let (_, error) = run_with_fuel(src, FUEL);
    error.expect("the program was expected to fail")
}
