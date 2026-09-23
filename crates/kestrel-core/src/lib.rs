//! Core IR of Kestrel and the translation from HIR
//! (plan-3 spec: `docs/superpowers/specs/2026-09-23-kestrel-plan-3-core-machine-design.md`).

pub mod ir;
pub mod prim;
pub mod print;

pub use ir::Program;
pub use prim::PrimOp;
pub use print::program_to_text;
