//! Inference (main spec § 7.1): one execution core, over two axes — where a
//! `sample`'s value comes from and where a run may stop — and the five
//! strategies built on it (`Forward`, `Enumerate`, `Importance`, `MH`, `SMC`),
//! plus the recursion that makes a nested `infer` an ordinary deterministic
//! operator of its address (§ 7.5 of the main spec).
//!
//! The machine stops on every probabilistic operation and hands control here;
//! it never generates randomness itself. This crate does not depend on
//! `probrel-types`: a strategy value is decoded from the program's own enum
//! table, by variant name.

mod driver;
mod mh;
mod smc;
mod trace;

use std::io::Write;
use std::rc::Rc;

use probrel_core::ir::Program;
use probrel_machine::value::ModelValue;
use probrel_machine::{Addr, Dist, RuntimeError, Stop, Value, codes};
use probrel_syntax::Span;
use siphasher::sip::SipHasher13;

/// Limits of one inference run (§ 7.6 of the main spec).
#[derive(Clone, Copy, Debug)]
pub struct Limits {
    /// Machine steps for a single execution.
    pub fuel: u64,
    /// Completed `Enumerate` paths, and the largest support it may expand.
    pub max_paths: u64,
    /// How deeply `infer` may nest.
    pub max_depth: u32,
}

impl Default for Limits {
    fn default() -> Limits {
        Limits {
            fuel: 100_000_000,
            max_paths: 1_000_000,
            max_depth: 16,
        }
    }
}

/// The seed of the top-level program, from `--seed` (0 by default).
pub fn program_seed(seed: u64) -> [u8; 32] {
    let mut bytes = [0u8; 32];
    bytes[..8].copy_from_slice(&seed.to_le_bytes());
    bytes
}

/// The seed of one `infer`: `hash(context seed, address)`, expanded to the 32
/// bytes ChaCha20 needs (§ 7.4).
///
/// The address carries the path, the site and the number of the access, so two
/// `infer` calls always get independent streams, while the same address in
/// different executions — different particles, different chain states, different
/// `Enumerate` paths — gets the same one. That is deliberate: it makes `infer` a
/// deterministic function of its address, which is what § 7.5 builds on.
pub fn infer_seed(context: &[u8; 32], addr: &Addr) -> [u8; 32] {
    // Fixed keys: the derivation must not change between runs or versions.
    const K0: u64 = 0x6b65_7374_7265_6c34;
    const K1: u64 = 0x696e_6665_725f_7334;
    let mut seed = [0u8; 32];
    for (block, chunk) in seed.chunks_mut(8).enumerate() {
        let mut hasher = SipHasher13::new_with_keys(K0 ^ block as u64, K1);
        std::hash::Hasher::write(&mut hasher, context);
        std::hash::Hasher::write(&mut hasher, &addr.hash_key().to_le_bytes());
        std::hash::Hasher::write(&mut hasher, &[block as u8]);
        let word = std::hash::Hasher::finish(&hasher);
        chunk.copy_from_slice(&word.to_le_bytes());
    }
    seed
}

/// A strategy, decoded from the prelude enum `Strategy`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    Forward(usize),
    Enumerate,
    Importance(usize),
    /// Plan 5: Metropolis–Hastings.
    Mh(usize, usize),
    /// Plan 5: sequential Monte Carlo.
    Smc(usize),
}

impl Strategy {
    pub fn name(self) -> &'static str {
        match self {
            Strategy::Forward(_) => "Forward",
            Strategy::Enumerate => "Enumerate",
            Strategy::Importance(_) => "Importance",
            Strategy::Mh(..) => "MH",
            Strategy::Smc(_) => "SMC",
        }
    }
}

/// Decodes a `Strategy` value by variant name from the program's enum table:
/// the driver knows nothing about the prelude's numbering.
pub fn decode_strategy(
    program: &Program,
    value: &Value<'_>,
    span: Span,
) -> Result<Strategy, RuntimeError> {
    let (tag, fields) = match value {
        Value::Ctor(tag, fields) => (tag, fields),
        _ => unreachable!("the type checker guarantees a Strategy"),
    };
    let name = program.enums[tag.enum_id as usize].variants[tag.variant as usize]
        .name
        .as_str();
    let count = |index: usize, what: &str| -> Result<usize, RuntimeError> {
        let raw = match &fields[index] {
            Value::Int(n) => *n,
            _ => unreachable!("the type checker guarantees an Int"),
        };
        let bound = if what == "burn" { 0 } else { 1 };
        if raw < bound {
            return Err(RuntimeError::new(
                codes::BAD_PARAMETER,
                format!(
                    "у стратегии `{name}` параметр `{what}` равен {raw}, а должен быть не меньше {bound}"
                ),
                span,
            ));
        }
        usize::try_from(raw).map_err(|_| {
            RuntimeError::new(
                codes::BAD_PARAMETER,
                format!("у стратегии `{name}` параметр `{what}` слишком велик: {raw}"),
                span,
            )
        })
    };
    Ok(match name {
        "Forward" => Strategy::Forward(count(0, "n")?),
        "Enumerate" => Strategy::Enumerate,
        "Importance" => Strategy::Importance(count(0, "n")?),
        "MH" => Strategy::Mh(count(0, "n")?, count(1, "burn")?),
        "SMC" => Strategy::Smc(count(0, "n")?),
        other => unreachable!("unknown strategy `{other}`"),
    })
}

/// Runs inference for one `infer` call and returns its distribution.
///
/// `context` is the seed of the enclosing context, `addr` the address of this
/// `infer`, and `depth` how deeply it is nested.
#[allow(clippy::too_many_arguments)]
pub fn infer<'p>(
    program: &'p Program,
    strategy: &Value<'p>,
    model: &ModelValue<'p>,
    context: &[u8; 32],
    addr: &Addr,
    depth: u32,
    limits: &Limits,
    span: Span,
    out: &mut dyn Write,
) -> Result<Rc<Dist<'p>>, RuntimeError> {
    let strategy = decode_strategy(program, strategy, span)?;
    let seed = infer_seed(context, addr);
    driver::Driver {
        program,
        limits,
        out,
        stop: &Stop::new(),
    }
    .dispatch(strategy, model, seed, depth, span)
}

/// Runs a whole program, resolving every `infer` it reaches. This replaces the
/// pure-program loop of `probrel_machine::run_program`.
pub fn run_program(
    program: &Program,
    out: &mut dyn Write,
    limits: &Limits,
    seed: u64,
) -> Result<(), RuntimeError> {
    run_program_with(program, out, limits, seed, &Stop::new())
}

/// `run_program`, which the host can also stop from outside through `stop`.
pub fn run_program_with(
    program: &Program,
    out: &mut dyn Write,
    limits: &Limits,
    seed: u64,
    stop: &Stop,
) -> Result<(), RuntimeError> {
    driver::Driver {
        program,
        limits,
        out,
        stop,
    }
    .run_main(&program_seed(seed))
}
