//! The CEK machine that runs Kestrel Core
//! (plan-3 spec: `docs/superpowers/specs/2026-09-23-kestrel-plan-3-core-machine-design.md`).
//!
//! This crate does not depend on `kestrel-types`: lowering has already turned
//! built-in functions into `PrimOp`, so the machine knows nothing about types.

pub mod addr;
pub mod error;
mod list;
// Публичный на один шаг: пока машины нет, `eval` иначе не используется вне
// тестов, и `clippy -D warnings` спотыкается на мёртвом коде. В задаче 5
// модуль снова становится внутренним.
pub mod prim;
pub mod value;

pub use addr::Addr;
pub use error::{RuntimeError, codes};
pub use value::{Closure, ModelValue, Value, print_value};
