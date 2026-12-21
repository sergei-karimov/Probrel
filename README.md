# Probrel

**Probrel is a typed, deterministic probabilistic programming DSL for small, auditable models with discrete and dynamic structure.**

English · [Русский](README.ru.md)

A model is an ordinary program: some values are drawn from distributions, some
facts are declared observed, and the inference strategy is written in the
program itself. Is a person who made 6, 7 and 9 calls a day a victim or a
perpetrator?

```probrel
enum Role { Victim, Perpetrator }

model who(calls: List<Int>) -> Role {
    let role = sample(Categorical([(Victim, 0.5), (Perpetrator, 0.5)]))
    let rate = match role {
        Victim => 3.0
        Perpetrator => 8.0
    }
    for c in calls {
        observe(Poisson(rate), c)
    }
    role
}

let post = infer(Enumerate, who([6, 7, 9]))
print(post.prob(Victim))
print(post.log_evidence)
```

`Enumerate` goes through the hidden role exactly and prints `P(Victim)` and
`log Z`:

```text
0.0013883588819953777
-6.8502839932154
```

## Install and run

You need Rust 1.85 or newer; the toolchain version is pinned in
`rust-toolchain.toml`.

```bash
cargo build
cargo run -p probrel-cli -- check examples/victim_or_perp.probrel
cargo run -p probrel-cli -- run examples/victim_or_perp.probrel
cargo run -p probrel-cli -- run examples/coin.probrel --seed 7
cargo run -p probrel-cli -- dump examples/coin.probrel --stage core
```

| command | what it does |
|---|---|
| `probrel check FILE.probrel` | parsing, types and effects; prints nothing if all is well |
| `probrel run FILE.probrel` | runs the program: output to stdout, diagnostics to stderr |
| `probrel dump FILE.probrel --stage tokens\|ast\|hir\|core` | prints an intermediate representation |

`run` takes `--seed` (default `0`), `--fuel` (the fuel of each execution, 10⁸; [what it counts](docs/integrations/rust.md#runoptions-and-limits)),
`--max-paths` (the `Enumerate` path limit, 10⁶) and `--max-depth` (the nested
`infer` depth limit, 16, at most 512). The same seed on one platform and the pinned
toolchain prints the same output. Exit codes: `0` success, `1` compile error,
`2` runtime error, `64` bad arguments or an unreadable file, `70` an internal
error. Every error has a stable `Pdddd` code; compile and runtime errors also
have a source span; diagnostic messages are in Russian. Add `--format json` to
get one machine-readable document instead of text.

## Why Probrel

For small models with discrete or dynamic structure — hidden states, recursion,
agents reasoning about agents — that must be checked, reproduced and reviewed.
Who it is for, what it promises and which test checks each promise:
[`docs/why-probrel.md`](docs/why-probrel.md). When to choose Stan, PyMC,
NumPyro, Turing, Gen or WebPPL instead: [`docs/comparison.md`](docs/comparison.md).

## Examples

| example | what it shows |
|---|---|
| [`coin.probrel`](examples/coin.probrel) | a minimal continuous posterior and the limits of `MH` |
| [`victim_or_perp.probrel`](examples/victim_or_perp.probrel) | exact inference over a discrete hidden variable |
| [`surveillance_hmm.probrel`](examples/surveillance_hmm.probrel) | a sequential model and `SMC` |
| [`recursive_tree.probrel`](examples/recursive_tree.probrel) | a variable number of random choices |
| [`nested_agents.probrel`](examples/nested_agents.probrel) | nested `infer`: an agent reasons about another agent's inference |
| [`invalid_effect.probrel`](examples/invalid_effect.probrel) | `sample` inside a `fn` rejected at compile time (`P0301`) |
| [`bounded_failure.probrel`](examples/bounded_failure.probrel) | a predictable failure at a resource limit (`P0508`) |

Every example opens with its question, strategy, expected answer and limits,
and runs in the test suite. Integration demos — a synthetic cyber-loss
prototype and a RabbitMQ feature stream — are in [`docs/demos/`](docs/demos/cyber-loss.md).

## Non-goals

<!-- non-goals:start -->
- a general-purpose application language or a replacement for Python, Julia or R;
- a platform for training or running neural networks;
- a tensor or GPU framework;
- a big-data system or a distributed runtime;
- a universal ETL runtime with its own network, database, CSV, regex or UI toolkit;
- a competitor to Stan or PyMC for continuous differentiable models (no autodiff, no HMC/NUTS, no variational inference);
- a way to turn an LLM's confidence into a calibrated probability;
- an automatic proof that a probabilistic model is correct;
- a decision-making system that runs without human review.
<!-- non-goals:end -->

## Documentation

- [`docs/language/`](docs/language/README.md) — syntax, types, effects, built-in functions; [diagnostics](docs/language/diagnostics.md);
- [`docs/inference/`](docs/inference/README.md) — inference strategies and when each applies;
- [`docs/integrations/`](docs/integrations/rust.md) — using Probrel from [Rust](docs/integrations/rust.md) and through the [JSON CLI](docs/integrations/json-cli.md);
- [`docs/architecture.md`](docs/architecture.md) — how the compiler and the machine are built;
- [`docs/conformance.md`](docs/conformance.md) — what the conformance framework checks;
- [`CONTRIBUTING.md`](CONTRIBUTING.md) — checks and development rules;
- [`docs/migration/0.3.md`](docs/migration/0.3.md) — what changed in 0.3.0 (in Russian);
- [`docs/migration/0.2-rename.md`](docs/migration/0.2-rename.md) — the move to the Probrel name.

## Status

Version 0.3.1. Types and `fn`/`model` effects, ten distributions, five inference
strategies — `Forward`, `Enumerate`, `Importance`, `MH`, `SMC` — and nested
`infer` work. The language, inference and architecture guides under `docs/`
are in Russian.

## License

[Apache License 2.0](LICENSE) (`Apache-2.0`).
