//! The CEK machine that runs Kestrel Core
//! (plan-3 spec: `docs/superpowers/specs/2026-09-23-kestrel-plan-3-core-machine-design.md`).
//!
//! This crate does not depend on `kestrel-types`: lowering has already turned
//! built-in functions into `PrimOp`, so the machine knows nothing about types.

pub mod addr;
pub mod dist;
pub mod error;
#[cfg(test)]
mod libm_corpus;
mod list;
mod machine;
pub mod num;
mod prim;
pub mod value;

pub use addr::Addr;
pub use dist::{Builtin, Dist};
pub use error::{RuntimeError, codes};
pub use machine::{Machine, Resume, Step, run, run_program};
pub use value::{Closure, ModelValue, Value, print_value};
