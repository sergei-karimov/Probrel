//! Single-site lightweight Metropolis–Hastings (Wingate, Stuhlmüller, Goodman,
//! 2011), as § 7.1 of the main spec specifies it and § 4 of the plan-5 design
//! fills in.
//!
//! A proposal re-runs the whole program, reusing the previous trace's value at
//! every address but the one it resamples. That is only sound because the machine
//! is deterministic given the values it is handed (§ 6.3) and because a nested
//! `infer` is a function of its address (§ 7.5): the run therefore follows the
//! same path, with the same addresses, until it passes the resampled site.

use std::rc::Rc;

use probrel_machine::error::Undefined;
use probrel_machine::num::{chain_ess, defined};
use probrel_machine::value::{ModelValue, compare_values, values_equal};
use probrel_machine::{Addr, Dist, RuntimeError, Value, codes};
use probrel_syntax::Span;
use rand_chacha::ChaCha20Rng;
use rand_core::{Rng, SeedableRng};

use crate::driver::{Context, Driver, Halt, Run, Source};
use crate::trace::Trace;

/// How many times the chain may try to find a starting trace with finite weight
/// before giving up (§ 4.1). Documented rather than configurable: a program whose
/// prior never reaches its observations needs a different program, not a larger
/// number here.
const START_ATTEMPTS: u32 = 1000;

impl<'p> Driver<'p, '_, '_, '_> {
    /// `MH(n, burn)`: `burn + n` proposals, of which the last `n` states are kept.
    pub(crate) fn metropolis(
        &mut self,
        model: &ModelValue<'p>,
        seed: [u8; 32],
        depth: u32,
        n: usize,
        burn: usize,
        span: Span,
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        let mut rng = ChaCha20Rng::from_seed(seed);
        let (mut state, mut trace) = self.start(model, &mut rng, &seed, depth, span)?;
        let mut points: Vec<(Value<'p>, f64)> = Vec::with_capacity(n);
        for step in 0..burn + n {
            if let Some((value, accepted)) =
                self.propose(model, &mut rng, &seed, depth, &trace, span)?
            {
                state = value;
                trace = accepted;
            }
            if step >= burn {
                points.push((state.clone(), 0.0));
            }
        }
        // Equal weights, and an effective sample size that says what the chain is
        // worth rather than how many points it holds (§ 4.4).
        // The autocorrelation of a chain that holds an infinity is `inf - inf`: P0514
        // here, where it arises, rather than a `NaN` kept inside the result (stage 2
        // spec § 3.3).
        let ess = defined(chain_ess_of(&points), || {
            format!(
                "ESS цепочки `MH` не определено: автокорреляция её значений не вычисляется \
                 (длина цепочки {}, наименьшее значение {}, наибольшее {}; среди них \
                 бесконечность или числа на грани переполнения)",
                points.len(),
                extreme(&points, f64::min),
                extreme(&points, f64::max),
            )
        })
        .map_err(|e| e.at(span))?;
        Dist::chain(points, ess)
            .map(Rc::new)
            .map_err(|fault| fault.at(span))
    }

    /// The first state: run with fresh values until the weight is finite.
    fn start(
        &mut self,
        model: &ModelValue<'p>,
        rng: &mut ChaCha20Rng,
        seed: &[u8; 32],
        depth: u32,
        span: Span,
    ) -> Result<(Value<'p>, Trace<'p>), RuntimeError> {
        for _ in 0..START_ATTEMPTS {
            let mut trace = Trace::new();
            let machine = probrel_machine::Machine::start_model(self.program, model);
            let run_as = Run {
                source: Source::Fresh,
                weighted: true,
                barrier: false,
            };
            let mut ctx = Context {
                rng,
                seed: *seed,
                depth,
            };
            let halt = self.run_once(
                machine,
                self.limits.fuel,
                &mut ctx,
                &run_as,
                Some(&mut trace),
            )?;
            let Halt::Done { value, .. } = halt else {
                unreachable!("no barrier was asked for")
            };
            if trace.log_gamma().map_err(|e| e.at(span))? > f64::NEG_INFINITY {
                return Ok((value, trace));
            }
        }
        Err(RuntimeError::new(
            codes::ZERO_LIKELIHOOD,
            format!(
                "апостериорное распределение не определено: стратегия `MH` не нашла \
                 трассы с конечным весом за {START_ATTEMPTS} попыток"
            ),
            span,
        ))
    }

    /// One proposal. Returns the new state when it is accepted.
    fn propose(
        &mut self,
        model: &ModelValue<'p>,
        rng: &mut ChaCha20Rng,
        seed: &[u8; 32],
        depth: u32,
        trace: &Trace<'p>,
        span: Span,
    ) -> Result<Option<(Value<'p>, Trace<'p>)>, RuntimeError> {
        // A trace with no choices has nothing to resample: the chain stands still
        // on a deterministic answer, which is the right answer.
        if trace.is_empty() {
            return Ok(None);
        }
        let site = trace.order()[pick(rng, trace.len())].clone();
        let mut proposed = Trace::new();
        let machine = probrel_machine::Machine::start_model(self.program, model);
        let run_as = Run {
            source: Source::Reuse {
                trace,
                resample: &site,
            },
            weighted: true,
            barrier: false,
        };
        let mut ctx = Context {
            rng,
            seed: *seed,
            depth,
        };
        let halt = self.run_once(
            machine,
            self.limits.fuel,
            &mut ctx,
            &run_as,
            Some(&mut proposed),
        )?;
        let Halt::Done { value, .. } = halt else {
            unreachable!("no barrier was asked for")
        };
        // The invariant of § 7.1 step 4: the resampled address cannot vanish,
        // because the run follows the same path until it reaches that address.
        // Its failure means the machine is not deterministic, which is a bug here
        // and not an error in the user's program.
        debug_assert!(
            proposed.contains(&site),
            "the resampled address disappeared from the proposal: {site}"
        );
        let proposed_gamma = proposed.log_gamma().map_err(|e| e.at(span))?;
        if proposed_gamma == f64::NEG_INFINITY {
            return Ok(None);
        }
        // `fresh` are the addresses the proposal drew; `stale` are the ones the
        // reverse move would have to draw to get back — the resampled site, and
        // whatever the proposal dropped.
        let stale: Vec<Addr> = trace
            .order()
            .iter()
            .filter(|a| **a == site || !proposed.contains(a))
            .cloned()
            .collect();
        let log_q_fwd = -libm::log(trace.len() as f64) + proposed.log_density_at(proposed.fresh());
        let log_q_rev = -libm::log(proposed.len() as f64) + trace.log_density_at(&stale);
        let current_gamma = trace.log_gamma().map_err(|e| e.at(span))?;
        let log_alpha = log_acceptance(proposed_gamma, current_gamma, log_q_rev, log_q_fwd)
            .map_err(|e| e.at(span))?;
        Ok(accepts(log_alpha, || unit(rng)).then_some((value, proposed)))
    }
}

/// Metropolis–Hastings acceptance: certain when `log α ≥ 0`, without drawing; otherwise
/// a uniform is drawn and the proposal accepted when `ln u < log α` — strictly, so `u = α`
/// rejects, as `u < α` does in the textbook form.
fn accepts(log_alpha: f64, draw: impl FnOnce() -> f64) -> bool {
    log_alpha >= 0.0 || libm::log(draw()) < log_alpha
}

/// The log acceptance ratio `log γ(x') − log γ(x) + log q_rev − log q_fwd`, or P0514
/// when it has no value.
///
/// Every comparison with a `NaN` is false, so an undefined ratio would reject the
/// proposal without a word, and the chain would quietly stand where the arithmetic
/// failed (stage 2 spec § 2, § 3.3). From a program the terms are finite — the
/// current trace has a finite weight, a proposal of weight `-inf` never gets here —
/// so the guard answers for densities of `inf`, which no distribution is known to
/// return; the tests below reach it directly.
fn log_acceptance(
    proposed_gamma: f64,
    current_gamma: f64,
    log_q_rev: f64,
    log_q_fwd: f64,
) -> Result<f64, Undefined> {
    defined(
        proposed_gamma - current_gamma + log_q_rev - log_q_fwd,
        || {
            format!(
                "вероятность принятия `MH` не определена: \
                 log γ' = {proposed_gamma:?}, log γ = {current_gamma:?}, \
                 log q_rev = {log_q_rev:?}, log q_fwd = {log_q_fwd:?}"
            )
        },
    )
}

/// A chain state as a number, when it is one: `Int`, `Float` and `Bool` (as 0 or 1).
fn as_number(v: &Value<'_>) -> Option<f64> {
    match v {
        Value::Int(k) => Some(*k as f64),
        Value::Float(x) => Some(x.get()),
        Value::Bool(b) => Some(f64::from(*b)),
        _ => None,
    }
}

/// The smallest or largest number a chain holds (`pick` is `f64::min` or
/// `f64::max`), for the P0514 message of an undefined ESS.
fn extreme(points: &[(Value<'_>, f64)], pick: fn(f64, f64) -> f64) -> String {
    points
        .iter()
        .filter_map(|(v, _)| as_number(v))
        .reduce(pick)
        .map_or_else(|| "—".to_string(), |x| format!("{x:?}"))
}

/// The chain's effective sample size (§ 4.4).
///
/// Numeric states are measured directly. For anything else there is no
/// autocorrelation of values to take, so the answer is the worst effective sample
/// size among the values the chain visits often enough to estimate at all — a
/// chain over an enum is judged by how well it pins down the probability of a
/// state, and the worst-pinned state is the honest summary.
fn chain_ess_of(points: &[(Value<'_>, f64)]) -> f64 {
    let n = points.len();
    if n == 0 {
        return 0.0;
    }
    let numeric: Option<Vec<f64>> = points.iter().map(|(v, _)| as_number(v)).collect();
    if let Some(series) = numeric {
        return chain_ess(&series);
    }
    // Frequencies by sorting, not by scanning: the first version compared each
    // state against the values already seen and stopped at 128 of them, so a value
    // that appears late in the chain — possibly the most frequent one — was never
    // counted at all. Sorting the indices by the total order costs `n log n`
    // comparisons and counts every value.
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|a, b| {
        compare_values(&points[*a].0, &points[*b].0).unwrap_or(std::cmp::Ordering::Equal)
    });
    let mut frequent: Vec<usize> = Vec::new();
    let mut best = (0usize, 0usize);
    let mut run_start = 0usize;
    // A value needs a hundredth of the chain to be estimable at all, so there can
    // never be more than a hundred of them: no cap is needed, the threshold is one.
    let threshold = ((n as f64) * 0.01).ceil() as usize;
    for i in 1..=n {
        let same = i < n
            && compare_values(&points[order[i]].0, &points[order[run_start]].0)
                == Some(std::cmp::Ordering::Equal);
        if same {
            continue;
        }
        let count = i - run_start;
        if count > best.1 {
            best = (order[run_start], count);
        }
        if count >= threshold {
            frequent.push(order[run_start]);
        }
        run_start = i;
    }
    // Nothing reaches a hundredth: the most frequent value is the only probability
    // this chain could estimate, so it is the one measured.
    if frequent.is_empty() {
        frequent.push(best.0);
    }
    frequent
        .iter()
        .map(|first| {
            let indicators: Vec<f64> = points
                .iter()
                .map(|(v, _)| f64::from(values_equal(&points[*first].0, v) == Some(true)))
                .collect();
            chain_ess(&indicators)
        })
        .fold(f64::INFINITY, f64::min)
}

/// A uniform index below `n`, from the same stream everything else uses.
fn pick(rng: &mut ChaCha20Rng, n: usize) -> usize {
    ((unit(rng) * n as f64) as usize).min(n - 1)
}

fn unit(rng: &mut ChaCha20Rng) -> f64 {
    (rng.next_u64() >> 11) as f64 * (1.0 / (1u64 << 53) as f64)
}

#[cfg(test)]
// Reference values may use the std `f64` methods (stage 2 spec § 5 binds the code under test).
#[allow(clippy::disallowed_methods)]
mod tests {
    use super::*;
    use probrel_core::ir::Tag;
    use std::rc::Rc;

    fn points(values: Vec<Value<'static>>) -> Vec<(Value<'static>, f64)> {
        let log_w = -(values.len() as f64).ln();
        values.into_iter().map(|v| (v, log_w)).collect()
    }

    /// Acceptance is certain at `log α ≥ 0` and then draws nothing, so the stream of
    /// the chain does not move; below, it is `ln u < log α`, strict at the boundary.
    #[test]
    fn acceptance_is_strict_and_draws_only_when_uncertain() {
        assert!(accepts(0.0, || unreachable!("no draw at log α = 0")));
        assert!(accepts(2.0, || unreachable!("no draw at log α > 0")));
        assert!(!accepts(libm::log(0.5), || 0.5));
        assert!(accepts(libm::log(0.5), || 0.25));
        assert!(!accepts(libm::log(0.5), || 0.75));
    }

    /// The acceptance ratio is the arithmetic of § 7.1, and an undefined one is P0514
    /// naming every term — never a `NaN` that rejects the proposal because every
    /// comparison with it is false (stage 2 spec § 3.3). Programs cannot reach the
    /// refusal: it needs a density of `inf`.
    #[test]
    fn an_undefined_acceptance_ratio_is_refused() {
        assert_eq!(log_acceptance(-1.0, -3.0, -0.5, -2.0), Ok(3.5));
        assert_eq!(
            log_acceptance(f64::NEG_INFINITY, -3.0, 0.0, 0.0),
            Ok(f64::NEG_INFINITY)
        );
        assert_eq!(
            log_acceptance(f64::INFINITY, f64::INFINITY, 0.0, 0.0),
            Err(Undefined(
                "вероятность принятия `MH` не определена: log γ' = inf, log γ = inf, \
                 log q_rev = 0.0, log q_fwd = 0.0"
                    .to_string()
            ))
        );
        assert!(log_acceptance(0.0, 0.0, f64::INFINITY, f64::INFINITY).is_err());
    }

    /// The weight of a trace meets its prior and its likelihood: `inf` against `-inf`
    /// is P0514, which `MH` would otherwise take for "not finite" and skip in silence.
    #[test]
    fn an_undefined_trace_weight_is_refused() {
        let mut trace = Trace::new();
        trace.record(Addr::root(), Value::Int(1), -1.5, true);
        trace.weigh(-2.0);
        assert_eq!(trace.log_gamma(), Ok(-3.5));
        trace.weigh(f64::NEG_INFINITY);
        assert_eq!(trace.log_gamma(), Ok(f64::NEG_INFINITY));

        let mut torn = Trace::new();
        torn.record(Addr::root(), Value::Int(1), f64::INFINITY, true);
        torn.weigh(f64::NEG_INFINITY);
        assert_eq!(
            torn.log_gamma(),
            Err(Undefined(
                "вес трассы `MH`: `inf + -inf` не определено".to_string()
            ))
        );
    }

    /// `as_number` reads every numeric state and nothing else. The `Bool` arm cannot be
    /// seen through `chain_ess_of` (see the test below), and the P0514 message of an
    /// undefined ESS reads the same helper, so the arms are pinned here directly.
    #[test]
    fn chain_states_read_as_numbers() {
        assert_eq!(as_number(&Value::Int(-3)), Some(-3.0));
        assert_eq!(
            as_number(&Value::Float(
                probrel_machine::value::NotNan::new(2.5).unwrap()
            )),
            Some(2.5)
        );
        assert_eq!(as_number(&Value::Bool(true)), Some(1.0));
        assert_eq!(as_number(&Value::Bool(false)), Some(0.0));
        assert_eq!(
            as_number(&Value::Ctor(
                Tag {
                    enum_id: 0,
                    variant: 0
                },
                Rc::from(vec![])
            )),
            None
        );
    }

    /// A chain of numbers is summarized by the numeric kernel, whatever kind of number
    /// it holds — and the chain has to be one where the two branches *disagree*.
    ///
    /// The first version of this test used a chain that cycled through eleven values:
    /// both branches answered 64, so deleting the `Int` arm changed nothing and the
    /// mutant survived a test written to kill it. A ramp of distinct values separates
    /// them properly: the numeric kernel sees a slowly drifting series and answers about
    /// 3.1, while the frequency branch, which can pin nothing when every value occurs
    /// once, answers 64.
    ///
    /// `Bool` has no such chain, and that is a fact about the mathematics rather than a
    /// gap: a two-valued chain's frequency branch measures the autocorrelation of one
    /// value's indicator, which *is* the chain, and the other's indicator is its
    /// complement with the same autocorrelation. Measured on four block patterns, the
    /// two branches agree to the last bit. The `Bool` arm is pinned instead where it
    /// lives, in `as_number`, by `chain_states_read_as_numbers` above.
    #[test]
    fn a_chain_of_numbers_goes_through_the_numeric_kernel() {
        let ramp: Vec<i64> = (0..64).collect();
        let as_values = points(ramp.iter().map(|k| Value::Int(*k)).collect());
        let series: Vec<f64> = ramp.iter().map(|k| *k as f64).collect();
        let numeric = chain_ess(&series);
        assert_eq!(chain_ess_of(&as_values), numeric, "цепочка `Int`");

        let floats: Vec<f64> = (0..64).map(|i| i as f64 * 0.25).collect();
        let as_values = points(
            floats
                .iter()
                .map(|x| Value::Float(probrel_machine::value::NotNan::new(*x).unwrap()))
                .collect(),
        );
        assert_eq!(
            chain_ess_of(&as_values),
            chain_ess(&floats),
            "цепочка `Float`"
        );

        // The separation the test rests on: a frequency branch fed the same chain would
        // answer the length of the chain, so the equality above really does say which
        // branch ran.
        assert!(
            numeric < 4.0 && numeric > 3.0,
            "плавно дрейфующая цепочка обязана дать ESS около трёх, а не {numeric}"
        );
    }

    /// A chain of enum values has no numbers in it, so the frequencies answer: the
    /// effective size of the **worst-pinned** value above the threshold. The expectation
    /// is that definition, restated in the test — indicator series built by hand, the
    /// numeric kernel applied to each, the minimum taken — not a number copied from a
    /// run.
    ///
    /// The layout matters. The most frequent value sits on every even position, so its
    /// own indicator alternates and its effective size is the whole chain, 64; the
    /// answer must be the 8.83 of the value that occupies one half. A chain where the
    /// most frequent value were also the worst-pinned one would let the threshold
    /// mutants through: with the threshold raised past every count, the implementation
    /// falls back to the most frequent value alone, and only a layout like this one can
    /// tell that apart.
    ///
    /// This path had **no test at all** before the mutation pilot — while the project's
    /// own example in the README returns an `enum` and asks for `ess`, and a mutant that
    /// turned `i < n && …` into `i < n || …` reads one past the end of the chain.
    #[test]
    fn a_chain_of_enum_values_is_summarized_by_the_worst_pinned_value() {
        let tag = |variant: u32| {
            Value::Ctor(
                Tag {
                    enum_id: 0,
                    variant,
                },
                Rc::from(vec![]),
            )
        };
        let chain: Vec<Value<'static>> = (0..64)
            .map(|i| {
                if i % 2 == 0 {
                    tag(0)
                } else if i < 32 {
                    tag(1)
                } else {
                    tag(2)
                }
            })
            .collect();

        let ess_of = |variant: u32| {
            let t = tag(variant);
            let indicators: Vec<f64> = chain
                .iter()
                .map(|v| f64::from(values_equal(v, &t) == Some(true)))
                .collect();
            chain_ess(&indicators)
        };
        let worst = (0..3).map(ess_of).fold(f64::INFINITY, f64::min);

        assert_eq!(chain_ess_of(&points(chain.clone())), worst);
        // The most frequent value is not the answer, and that is what the cell sees.
        assert_eq!(
            ess_of(0),
            64.0,
            "самое частое значение чередуется — его ESS полный"
        );
        assert!(
            worst < 9.0,
            "ответ обязан быть у хуже всех закреплённого: {worst}"
        );

        // The same layout past a hundred states, where the threshold stops being one.
        // Below a hundred every count clears a threshold of one, so the comparison that
        // detects a run of equal values is unobservable: a mutant that never sees two
        // states as equal treats each state as its own run, and the set of *values* it
        // then measures is the same. Past a hundred the threshold is two, that mutant
        // finds nothing above it, and only then does the run detection become visible.
        let long: Vec<Value<'static>> = (0..128)
            .map(|i| {
                if i % 2 == 0 {
                    tag(0)
                } else if i < 64 {
                    tag(1)
                } else {
                    tag(2)
                }
            })
            .collect();
        let ess_long = |variant: u32| {
            let t = tag(variant);
            let indicators: Vec<f64> = long
                .iter()
                .map(|v| f64::from(values_equal(v, &t) == Some(true)))
                .collect();
            chain_ess(&indicators)
        };
        let worst_long = (0..3).map(ess_long).fold(f64::INFINITY, f64::min);
        assert_eq!(chain_ess_of(&points(long.clone())), worst_long);
        assert!(
            worst_long < ess_long(0),
            "и здесь ответ не у самого частого: {worst_long} против {}",
            ess_long(0)
        );
    }
}
