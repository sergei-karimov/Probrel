//! One execution core, over two axes — where a `sample`'s value comes from and
//! where a run may stop — and the five strategies built on it (main spec § 7.1):
//! `Forward`, `Enumerate`, `Importance`, `MH` and `SMC`.
//!
//! Every strategy runs the same machine and differs only in what it does at a
//! `Sample` and at an `Observe`/`Factor`, exactly as § 7.1 of the main spec
//! tabulates it.

use std::io::Write;
use std::rc::Rc;

use probrel_core::ir::Program;
use probrel_machine::num::{add_log_weights, logmeanexp, logsumexp};
use probrel_machine::value::ModelValue;
use probrel_machine::{Addr, Dist, Machine, RuntimeError, Step, Stop, Value, codes, run_with_stop};
use probrel_syntax::Span;
use rand_chacha::ChaCha20Rng;
use rand_core::SeedableRng;

use crate::trace::Trace;
use crate::{Limits, Strategy, infer_seed};

pub struct Driver<'p, 'l, 'o, 's> {
    pub program: &'p Program,
    pub limits: &'l Limits,
    pub out: &'o mut dyn Write,
    pub stop: &'s Stop,
}

/// What one execution produced: its result and the log weight it accumulated.
struct Outcome<'p> {
    value: Value<'p>,
    log_w: f64,
}

/// What travels with every execution of a strategy: its generator, the seed of
/// this `infer` (a nested one derives from it) and how deep the nesting is.
pub(crate) struct Context<'r> {
    pub rng: &'r mut ChaCha20Rng,
    pub seed: [u8; 32],
    pub depth: u32,
}

/// Where an execution takes the values for its `sample`s.
pub(crate) enum Source<'a, 'p> {
    /// Drawn from each distribution: `Forward`, `Importance`, every particle of
    /// `SMC`, and the initialization of an `MH` chain.
    Fresh,
    /// An `MH` proposal: the value at `resample` is drawn afresh, every other
    /// address the trace holds is reused unconditionally, and an address the trace
    /// does not hold is drawn.
    Reuse {
        trace: &'a Trace<'p>,
        resample: &'a Addr,
    },
}

/// What one execution is asked to do.
pub(crate) struct Run<'a, 'p> {
    pub source: Source<'a, 'p>,
    /// `Forward` ignores weights; every other strategy accumulates them.
    pub weighted: bool,
    /// `SMC` stops at the first `Observe`/`Factor`; everyone else runs to `Done`.
    pub barrier: bool,
}

/// How an execution ended.
pub(crate) enum Halt<'p> {
    Done {
        value: Value<'p>,
        log_w: f64,
    },
    /// Only when a barrier was asked for: the weight of the segment just ended,
    /// the machine ready to continue past it, and the fuel that is left — a
    /// particle carries its own budget across barriers, as `Enumerate`'s branches
    /// already do.
    Barrier {
        log_alpha: f64,
        machine: Machine<'p>,
        fuel: u64,
    },
}

impl<'p> Driver<'p, '_, '_, '_> {
    /// The program's top-level statements, with every `infer` resolved.
    pub fn run_main(&mut self, seed: &[u8; 32]) -> Result<(), RuntimeError> {
        let mut machine = Machine::new(self.program);
        let mut fuel = self.limits.fuel;
        loop {
            match run_with_stop(machine, &mut fuel, self.out, self.stop) {
                Step::Done(_) => return Ok(()),
                Step::Error(e) => return Err(e),
                Step::OutOfFuel(m) => return Err(out_of_fuel(m.span())),
                Step::Infer {
                    strategy,
                    model,
                    addr,
                    k,
                } => {
                    let model = model_of(&model);
                    let dist =
                        self.nested(&strategy, &model, &addr, seed, 0, &mut fuel, k.span())?;
                    machine = k.resume(Value::Dist(dist));
                }
                // The type checker keeps `sample`, `observe` and `factor` inside
                // models, and a model only runs under `infer`.
                other => unreachable!("{} at the top level", step_name(&other)),
            }
        }
    }

    pub fn dispatch(
        &mut self,
        strategy: Strategy,
        model: &ModelValue<'p>,
        seed: [u8; 32],
        depth: u32,
        span: Span,
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        match strategy {
            Strategy::Forward(n) => self.sampling(model, seed, depth, span, n, false),
            Strategy::Importance(n) => self.sampling(model, seed, depth, span, n, true),
            Strategy::Enumerate => self.enumerate(model, seed, depth, span),
            Strategy::Mh(n, burn) => self.metropolis(model, seed, depth, n, burn, span),
            Strategy::Smc(n) => self.sequential(model, seed, depth, n, span),
        }
    }

    /// `Forward(n)` and `Importance(n)`: n independent executions, sampling at
    /// every `Sample`. They differ only in whether the weight is kept.
    fn sampling(
        &mut self,
        model: &ModelValue<'p>,
        seed: [u8; 32],
        depth: u32,
        span: Span,
        n: usize,
        weighted: bool,
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        let mut rng = ChaCha20Rng::from_seed(seed);
        let mut points = Vec::with_capacity(n);
        for _ in 0..n {
            let outcome = self.execute(model, &mut rng, &seed, depth, weighted)?;
            points.push((outcome.value, outcome.log_w));
        }
        let weights: Vec<f64> = points.iter().map(|(_, w)| *w).collect();
        if logsumexp(&weights) == f64::NEG_INFINITY {
            let name = if weighted { "Importance" } else { "Forward" };
            return Err(zero_likelihood(
                span,
                format!("стратегия `{name}` получила вес `-inf` на всех {n} выполнениях"),
            ));
        }
        // `Forward` ignores weights entirely, so it reports no evidence; for
        // `Importance` the evidence is the mean of the raw weights, taken before
        // the points are normalized.
        let log_z = weighted.then(|| logmeanexp(&weights));
        let points = if weighted {
            points
        } else {
            points.into_iter().map(|(v, _)| (v, 0.0)).collect()
        };
        // A refusal keeps its own code: values that cannot be compared are P0503, an
        // undefined weight P0514 (stage 2 spec § 3.3).
        Dist::empirical(points, log_z)
            .map(Rc::new)
            .map_err(|fault| fault.at(span))
    }

    /// One execution of a model, and the only place a `sample` gets its value.
    ///
    /// Two knobs beyond plan 4's loop, and they are what `MH` and `SMC` are built
    /// from: where the values come from (`Source`) and where the run stops
    /// (`Run::barrier`). `Forward`, `Importance` and the initialization of a chain
    /// use `Source::Fresh` and run to `Done`, exactly as before.
    pub(crate) fn run_once(
        &mut self,
        mut machine: Machine<'p>,
        mut fuel: u64,
        ctx: &mut Context<'_>,
        run_as: &Run<'_, 'p>,
        mut trace: Option<&mut Trace<'p>>,
    ) -> Result<Halt<'p>, RuntimeError> {
        let mut log_w = 0.0;
        loop {
            match run_with_stop(machine, &mut fuel, self.out, self.stop) {
                Step::Done(value) => return Ok(Halt::Done { value, log_w }),
                Step::Error(e) => return Err(e),
                Step::OutOfFuel(m) => return Err(out_of_fuel(m.span())),
                Step::Sample { dist, addr, k } => {
                    let d = dist_of(&dist);
                    // A sampler at extreme parameters may give no number: P0514 at
                    // the `sample`, stopping the whole `infer` (stage 2 spec § 3.1 p. 6).
                    let span = k.span();
                    let fresh = |rng: &mut ChaCha20Rng| d.sample(rng).map_err(|e| e.at(span));
                    // `drawn` is what tells the proposal density of `MH` apart from
                    // the values it merely carried over.
                    let (value, drawn) = match &run_as.source {
                        Source::Fresh => (fresh(ctx.rng)?, true),
                        Source::Reuse {
                            trace: old,
                            resample,
                        } => match old.get(&addr) {
                            // The chosen site is resampled; every other address the
                            // old trace holds is reused unconditionally, which is
                            // what makes the reverse proposal exactly computable
                            // (§ 7.1, step 5).
                            Some(choice) if &addr != *resample => (choice.value.clone(), false),
                            _ => (fresh(ctx.rng)?, true),
                        },
                    };
                    if let Some(t) = trace.as_deref_mut() {
                        let log_p = d.log_prob(&value).map_err(|e| e.at(span))?;
                        // Two clones of a reused value — one for the trace, one for
                        // the machine, which needs ownership. Deliberately left: a
                        // `Value` clone is an `Rc` bump for anything compound and a
                        // register copy for a scalar, and the alternative (a trace
                        // of `Rc<Value>`) would put an indirection on every read of
                        // every choice to save an increment on one path.
                        t.record(addr, value.clone(), log_p, drawn);
                    }
                    machine = k.resume(value);
                }
                Step::Observe { dist, value, k, .. } => {
                    let d = dist_of(&dist);
                    // Applicability before the shortcut, and before the weight: a model
                    // that observes a continuous value against a distribution of samples
                    // cannot be interpreted by *any* strategy, so every strategy says the
                    // same thing. `Forward` would otherwise ignore the question and
                    // answer as though the observation were not there.
                    let span = k.span();
                    d.observable(&value).map_err(|f| f.at(span))?;
                    // A density with no value is P0514 here, at the `observe` — not a
                    // weight that would later read as zero likelihood (§ 3.3). Every
                    // strategy computes it, `Forward` included: whether a model is
                    // numerically valid must not depend on the strategy. A density
                    // draws no random numbers, so `Forward`'s stream is unchanged.
                    let log_p = d.log_prob(&value).map_err(|e| e.at(span))?;
                    // `Forward` ignores observations: it checked the density above
                    // and discards it.
                    if !run_as.barrier && !run_as.weighted {
                        machine = k.resume(Value::Unit);
                        continue;
                    }
                    if run_as.barrier {
                        return Ok(Halt::Barrier {
                            log_alpha: log_p,
                            machine: k.resume(Value::Unit),
                            fuel,
                        });
                    }
                    log_w =
                        add_log_weights(log_w, log_p, "вес выполнения").map_err(|e| e.at(span))?;
                    if let Some(t) = trace.as_deref_mut() {
                        t.weigh(log_p);
                    }
                    machine = k.resume(Value::Unit);
                }
                Step::Factor { log_w: w, k } => {
                    if run_as.barrier {
                        return Ok(Halt::Barrier {
                            log_alpha: w,
                            machine: k.resume(Value::Unit),
                            fuel,
                        });
                    }
                    if run_as.weighted {
                        log_w = add_log_weights(log_w, w, "вес выполнения")
                            .map_err(|e| e.at(k.span()))?;
                        if let Some(t) = trace.as_deref_mut() {
                            t.weigh(w);
                        }
                    }
                    machine = k.resume(Value::Unit);
                }
                Step::Infer {
                    strategy,
                    model,
                    addr,
                    k,
                } => {
                    let inner = model_of(&model);
                    let dist = self.nested(
                        &strategy,
                        &inner,
                        &addr,
                        &ctx.seed,
                        ctx.depth,
                        &mut fuel,
                        k.span(),
                    )?;
                    machine = k.resume(Value::Dist(dist));
                }
            }
        }
    }

    /// A whole execution of a model from its start, with fresh values — what the
    /// sampling strategies of plan 4 do.
    fn execute(
        &mut self,
        model: &ModelValue<'p>,
        rng: &mut ChaCha20Rng,
        seed: &[u8; 32],
        depth: u32,
        weighted: bool,
    ) -> Result<Outcome<'p>, RuntimeError> {
        let machine = Machine::start_model(self.program, model);
        // The step limit is per execution (§ 7.6), so one budget spans the whole
        // run of this model, not each segment between stops.
        let run_as = Run {
            source: Source::Fresh,
            weighted,
            barrier: false,
        };
        let mut ctx = Context {
            rng,
            seed: *seed,
            depth,
        };
        match self.run_once(machine, self.limits.fuel, &mut ctx, &run_as, None)? {
            Halt::Done { value, log_w } => Ok(Outcome { value, log_w }),
            Halt::Barrier { .. } => unreachable!("no barrier was asked for"),
        }
    }

    /// `Enumerate`: depth-first over the support of every `Sample`, with the
    /// weight carried along each path (§ 5).
    fn enumerate(
        &mut self,
        model: &ModelValue<'p>,
        seed: [u8; 32],
        depth: u32,
        span: Span,
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        // Each entry is a suspended execution with its accumulated weight and its
        // own remaining fuel, because the limit is per execution.
        let mut stack = vec![(
            Machine::start_model(self.program, model),
            0.0_f64,
            self.limits.fuel,
        )];
        let mut done: Vec<(Value<'p>, f64)> = Vec::new();
        // Branches the walk cut off, for the P0512 message. Counted where a
        // branch dies, so the number matches what was actually rejected.
        let mut pruned = 0usize;
        while let Some((machine, log_w, mut fuel)) = stack.pop() {
            match run_with_stop(machine, &mut fuel, self.out, self.stop) {
                Step::Done(value) => {
                    done.push((value, log_w));
                    if done.len() as u64 > self.limits.max_paths {
                        return Err(RuntimeError::new(
                            codes::TOO_MANY_PATHS,
                            format!(
                                "`Enumerate` прошёл больше {} путей: увеличьте `--max-paths` или сузьте модель",
                                self.limits.max_paths
                            ),
                            span,
                        ));
                    }
                }
                Step::Error(e) => return Err(e),
                Step::OutOfFuel(m) => return Err(out_of_fuel(m.span())),
                Step::Sample { dist, addr, k } => {
                    let d = dist_of(&dist);
                    let Some(len) = d.support_len() else {
                        return Err(RuntimeError::new(
                            codes::NO_SUPPORT,
                            format!(
                                "`Enumerate` встретил `sample` распределения `{}` без конечного носителя по адресу {addr}",
                                d.name()
                            ),
                            k.span(),
                        ));
                    };
                    // Checked before the support is built: a range of 10^12 values
                    // must fail here rather than exhaust memory.
                    let room = self
                        .limits
                        .max_paths
                        .saturating_sub(done.len() as u64 + stack.len() as u64);
                    if len > room as u128 {
                        return Err(RuntimeError::new(
                            codes::TOO_MANY_PATHS,
                            format!(
                                "`Enumerate` не может перебрать носитель из {len} значений: осталось {room} путей из `--max-paths`"
                            ),
                            k.span(),
                        ));
                    }
                    let support = d.support().expect("a finite support was just measured");
                    // Pushed in reverse so the walk visits the support in order,
                    // which makes the output of `print` inside a model predictable.
                    for (value, log_p) in support.into_iter().rev() {
                        if log_p == f64::NEG_INFINITY {
                            pruned += 1;
                            continue;
                        }
                        let log_w = add_log_weights(log_w, log_p, "вес пути `Enumerate`")
                            .map_err(|e| e.at(k.span()))?;
                        stack.push((k.clone().resume(value), log_w, fuel));
                    }
                }
                Step::Observe { dist, value, k, .. } => {
                    let span = k.span();
                    let log_p = dist_of(&dist)
                        .observe_log_prob(&value)
                        .map_err(|f| f.at(span))?;
                    if log_p > f64::NEG_INFINITY {
                        let log_w = add_log_weights(log_w, log_p, "вес пути `Enumerate`")
                            .map_err(|e| e.at(span))?;
                        stack.push((k.resume(Value::Unit), log_w, fuel));
                    } else {
                        pruned += 1;
                    }
                }
                Step::Factor { log_w: w, k } => {
                    if w > f64::NEG_INFINITY {
                        let log_w = add_log_weights(log_w, w, "вес пути `Enumerate`")
                            .map_err(|e| e.at(k.span()))?;
                        stack.push((k.resume(Value::Unit), log_w, fuel));
                    } else {
                        pruned += 1;
                    }
                }
                Step::Infer {
                    strategy,
                    model,
                    addr,
                    k,
                } => {
                    let inner = model_of(&model);
                    let dist =
                        self.nested(&strategy, &inner, &addr, &seed, depth, &mut fuel, k.span())?;
                    stack.push((k.resume(Value::Dist(dist)), log_w, fuel));
                }
            }
        }
        if done.is_empty() {
            // Nothing completed, so what the message can honestly report is how
            // many branches the walk cut off: a count of support expansions would
            // exceed the number of executions and mislead.
            return Err(zero_likelihood(
                span,
                format!("стратегия `Enumerate` отсекла все ветви: {pruned} отброшено"),
            ));
        }
        Dist::exact(done)
            .map(Rc::new)
            .map_err(|fault| fault.at(span))
    }

    /// A nested `infer`: its own deterministic seed from this context and the
    /// call's address, one level deeper.
    ///
    /// Every execution has its own fuel, so the count of executions a strategy
    /// asks for is paid from `fuel`, what the calling execution has left, before
    /// any of them starts: one unit per sample, chain step or particle. Without
    /// it nothing bounded the count, and `Forward(10^13)` reserved 400 TB.
    #[allow(clippy::too_many_arguments)]
    fn nested(
        &mut self,
        strategy: &Value<'p>,
        model: &ModelValue<'p>,
        addr: &probrel_machine::Addr,
        context: &[u8; 32],
        depth: u32,
        fuel: &mut u64,
        span: Span,
    ) -> Result<Rc<Dist<'p>>, RuntimeError> {
        // Compared before incrementing, and saturating below: `depth + 1` would
        // overflow for a depth near `u32::MAX`, panicking in debug and wrapping
        // past the limit in release — the one way P0509 could be bypassed.
        if depth >= self.limits.max_depth {
            return Err(RuntimeError::new(
                codes::TOO_DEEP,
                format!(
                    "вложенный `infer` глубже {} уровней по адресу {addr}",
                    self.limits.max_depth
                ),
                span,
            ));
        }
        let strategy = crate::decode_strategy(self.program, strategy, span)?;
        let executions = match strategy {
            Strategy::Forward(n) | Strategy::Importance(n) | Strategy::Smc(n) => n as u64,
            Strategy::Mh(n, burn) => (n as u64).saturating_add(burn as u64),
            // `max_paths` bounds what it expands.
            Strategy::Enumerate => 0,
        };
        *fuel = fuel
            .checked_sub(executions)
            .ok_or_else(|| out_of_fuel(span))?;
        let seed = infer_seed(context, addr);
        self.dispatch(strategy, model, seed, depth.saturating_add(1), span)
    }
}

fn dist_of<'a, 'p>(v: &'a Value<'p>) -> &'a Dist<'p> {
    match v {
        Value::Dist(d) => d,
        _ => unreachable!("the type checker guarantees a Dist"),
    }
}

fn model_of<'p>(v: &Value<'p>) -> Rc<ModelValue<'p>> {
    match v {
        Value::Model(m) => m.clone(),
        _ => unreachable!("`infer` takes a Model"),
    }
}

fn out_of_fuel(span: Span) -> RuntimeError {
    RuntimeError::new(
        codes::OUT_OF_FUEL,
        "превышен лимит шагов: увеличьте `--fuel`",
        span,
    )
}

/// P0512: the program is fine, but nothing survived conditioning. § 8 asks the
/// message to name the strategy and how much it tried.
fn zero_likelihood(span: Span, detail: String) -> RuntimeError {
    RuntimeError::new(
        codes::ZERO_LIKELIHOOD,
        format!("апостериорное распределение не определено: {detail}"),
        span,
    )
}

fn step_name(step: &Step<'_>) -> &'static str {
    match step {
        Step::Done(_) => "done",
        Step::Sample { .. } => "sample",
        Step::Observe { .. } => "observe",
        Step::Factor { .. } => "factor",
        Step::Infer { .. } => "infer",
        Step::Error(_) => "error",
        Step::OutOfFuel(_) => "out of fuel",
    }
}
