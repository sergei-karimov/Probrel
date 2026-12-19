//! The CEK machine that runs Probrel Core
//! (plan-3 spec: `docs/superpowers/specs/2026-09-23-probrel-plan-3-core-machine-design.md`).
//!
//! This crate does not depend on `probrel-types`: lowering has already turned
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
mod stack;
pub mod stop;
pub mod value;

pub use addr::Addr;
pub use dist::{Builtin, Dist};
pub use error::{RuntimeError, codes};
pub use machine::{Machine, Resume, Step, run, run_program, run_with_stop};
pub use prim::WORK_PER_STEP;
pub use stop::Stop;
pub use value::{Closure, ModelValue, Value, print_value};
