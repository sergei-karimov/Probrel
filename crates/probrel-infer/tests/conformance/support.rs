//! What the conformance tests share: the mirror of `Builtin`, and one way to run a
//! program (plan-6 spec § 3.1).
//!
//! Two test binaries include this module — `matrix.rs` and `boundaries.rs` — and they
//! must agree on what the ten distributions are. If each declared its own list, the
//! next distribution would have to be remembered twice; declared here once, it is
//! remembered by the compiler, because `mirror` matches on `Builtin` exhaustively.
#![allow(dead_code)] // An item used by only one of the two binaries is not dead code.

use probrel_infer::{Limits, run_program};
use probrel_machine::Builtin;

/// Declares a mirror of an enum in the machine, together with the list of its
/// variants, so the two cannot drift apart.
///
/// Brought into the binary with `#[macro_use] mod conformance;`, so each test file
/// declares its own mirrors — of queries, of strategies — with the same macro.
macro_rules! mirror_enum {
    ($name:ident { $($(#[$meta:meta])* $variant:ident),* $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum $name {
            // A variant carries its own documentation: in the behaviour axis the
            // description of the class *is* the specification of the row.
            $($(#[$meta])* $variant),*
        }

        impl $name {
            pub(crate) const ALL: &'static [$name] = &[$($name::$variant),*];
        }
    };
}

mirror_enum!(Kind {
    Bernoulli,
    Categorical,
    UniformInt,
    Binomial,
    Poisson,
    Normal,
    Uniform,
    Beta,
    Gamma,
    Exponential,
});

/// Ties `Kind` to `Builtin`: exhaustive, so a new distribution in the machine stops
/// the conformance tests compiling until it has a row in each of them.
pub(crate) fn mirror(b: &Builtin<'_>) -> Kind {
    match b {
        Builtin::Bernoulli(..) => Kind::Bernoulli,
        Builtin::Categorical(..) => Kind::Categorical,
        Builtin::UniformInt(..) => Kind::UniformInt,
        Builtin::Binomial(..) => Kind::Binomial,
        Builtin::Poisson(..) => Kind::Poisson,
        Builtin::Normal(..) => Kind::Normal,
        Builtin::Uniform(..) => Kind::Uniform,
        Builtin::Beta(..) => Kind::Beta,
        Builtin::Gamma(..) => Kind::Gamma,
        Builtin::Exponential(..) => Kind::Exponential,
    }
}

/// Runs a program the way `probrel run` does, with the default limits: what it printed,
/// or the code **and message** of the first diagnostic.
///
/// The message travels with the code because § 3.3 requires a cell with an error to
/// check that the text names the culprit. One of the four defects the reconnaissance
/// found was in a message while its code was right, so a cell that checks only the code
/// would have passed it.
pub(crate) fn run(src: &str) -> Result<String, (&'static str, String)> {
    run_with(src, &Limits::default())
}

/// The same, with the limits a cell needs: the depth and fuel axes are a *limit* against
/// a program, and a cell that cannot set the limit cannot test them (§ 8).
pub(crate) fn run_with(src: &str, limits: &Limits) -> Result<String, (&'static str, String)> {
    let parsed = probrel_syntax::parse(src);
    if let Some(d) = parsed.diagnostics.first() {
        return Err((d.code, d.message.clone()));
    }
    let checked = probrel_types::check(&parsed.program);
    if let Some(d) = checked.diagnostics.first() {
        return Err((d.code, d.message.clone()));
    }
    let program = probrel_core::lower(&checked.hir.expect("no diagnostics"));
    let mut out = Vec::new();
    match run_program(&program, &mut out, limits, 0) {
        Ok(()) => Ok(String::from_utf8(out).expect("utf-8")),
        Err(e) => Err((e.code, e.message)),
    }
}
