//! The trace of one execution: what every `sample` returned, at what density,
//! and what the observations cost (plan-5 spec § 3.3).
//!
//! `MH` needs this because a proposal re-runs the program from the start and
//! reuses the previous execution's values at every address but one. The machine
//! has no randomness of its own (§ 6.3 of the main spec), so the driver is the
//! only thing that decides what a `sample` returns — which is what makes the
//! reuse invariant of § 7.1 hold as written.

use std::collections::HashMap;

use probrel_machine::error::Undefined;
use probrel_machine::num::add_log_weights;
use probrel_machine::{Addr, Value};

/// One recorded choice.
pub struct Choice<'p> {
    pub value: Value<'p>,
    /// `log p` of that value under the distribution that was at this address.
    pub log_p: f64,
}

#[derive(Default)]
pub struct Trace<'p> {
    /// `Addr` compares by its structural path and hashes by its 128-bit digest,
    /// exactly the split plan 3 declared: the digest is a key, the path is the
    /// truth (a collision costs one comparison and breaks nothing).
    choices: HashMap<Addr, Choice<'p>>,
    /// Addresses in the order they were visited, for the uniform choice of a site
    /// and for `|x|`.
    order: Vec<Addr>,
    /// Addresses whose value was drawn here rather than taken from a trace.
    fresh: Vec<Addr>,
    /// `Σ log p` over the choices — the prior part of `log γ`.
    log_prior: f64,
    /// `Σ` over `observe` and `factor` — the likelihood part.
    log_like: f64,
}

impl<'p> Trace<'p> {
    pub fn new() -> Trace<'p> {
        Trace::default()
    }

    /// `drawn` says whether the value came from the distribution (as opposed to
    /// from a previous trace); `MH`'s forward proposal density is the sum over
    /// exactly those.
    pub fn record(&mut self, addr: Addr, value: Value<'p>, log_p: f64, drawn: bool) {
        self.log_prior += log_p;
        self.order.push(addr.clone());
        if drawn {
            self.fresh.push(addr.clone());
        }
        self.choices.insert(addr, Choice { value, log_p });
    }

    /// An `observe` or a `factor`.
    pub fn weigh(&mut self, log_w: f64) {
        self.log_like += log_w;
    }

    pub fn get(&self, addr: &Addr) -> Option<&Choice<'p>> {
        self.choices.get(addr)
    }

    pub fn contains(&self, addr: &Addr) -> bool {
        self.choices.contains_key(addr)
    }

    /// `|x|`: how many choices the execution made.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }

    pub fn order(&self) -> &[Addr] {
        &self.order
    }

    pub fn fresh(&self) -> &[Addr] {
        &self.fresh
    }

    /// `log γ(x)`: the prior of the choices times the likelihood of the
    /// observations. The two halves are kept apart because the acceptance ratio
    /// needs the prior alone for `q_fwd` and `q_rev`.
    ///
    /// P0514 when the product has no value — a prior of `inf` against a likelihood
    /// of `-inf`. Checked here, where both halves meet, because a `NaN` in either
    /// sum reaches this point too: `MH` would otherwise read it as neither finite
    /// nor `-inf` and quietly skip the trace (stage 2 spec § 3.3).
    pub fn log_gamma(&self) -> Result<f64, Undefined> {
        add_log_weights(self.log_prior, self.log_like, "вес трассы `MH`")
    }

    /// The density of the values `MH` drew in this execution, at the addresses
    /// given. Addresses the trace does not hold contribute nothing, which is what
    /// the `stale` side of the ratio needs when a site vanished.
    pub fn log_density_at(&self, addrs: &[Addr]) -> f64 {
        addrs
            .iter()
            .filter_map(|a| self.choices.get(a))
            .map(|c| c.log_p)
            .sum()
    }
}
