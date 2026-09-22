//! Name resolution, type inference and effect checking for Kestrel
//! (plan-2 spec: `docs/superpowers/specs/2026-09-22-kestrel-plan-2-types-design.md`).

pub mod annot;
pub mod codes;
pub mod hir;
pub mod hir_print;
pub mod prelude;
pub mod ty;
pub mod unify;
