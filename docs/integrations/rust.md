# Using Probrel from Rust

The `probrel` crate (`crates/probrel`) is the facade over the compiler and the
machine. It checks, compiles, runs and dumps a program given as a string: no
files are involved. The CLI, the JSON protocol and this API share one engine, so
a program gives the same diagnostics, output and limits everywhere.

The crate lives in this workspace at version 0.3.1; it is not published on
crates.io. Depend on it by path or by git:

```toml
[dependencies]
probrel = { path = "crates/probrel" }
serde_json = "1"
```

## Run a program from a string

```rust
use probrel::{Engine, RunOptions, Source, Status};

let engine = Engine::new();
let source = Source::new("", "print(1 + 2)\n"); // an empty name becomes `<memory>`
let report = engine.check_and_run(source, RunOptions::default());

assert_eq!(report.status, Status::Ok);
assert_eq!(report.output, ["3"]);
```

`Engine` has six methods:

| method | result | what it does |
|---|---|---|
| `Engine::new()` | `Engine` | creates an engine; it holds no state |
| `check(source)` | `CheckReport` | parsing, types and effects |
| `compile(source)` | `CompileReport` | `check`, then lowering; `program` is `Some(CompiledProgram)` when there are no errors |
| `run(&program, options)` | `RunReport` | runs a compiled program |
| `check_and_run(source, options)` | `RunReport` | compiles and runs; warnings come first in `diagnostics` |
| `dump(source, stage)` | `DumpReport` | prints `Tokens`, `Ast`, `Hir` or `Core` as lines of `output` |

Syntax, type and runtime problems and host problems (a source that is too large,
a zero limit, bad native input) are never panics or `Err` values: they come back
in `report.diagnostics` with `report.status` set.

## Compile once, run with many seeds

`CompiledProgram` is `Send + Sync` and cheap to clone (it shares the compiled
program), so one compilation can serve many threads.

```rust
use probrel::{Engine, RunOptions, Source, Status};

const SOURCE: &str = "print(1)\n"; // any program text

let engine = Engine::new();
let compiled = engine.compile(Source::new("coin.probrel", SOURCE));
assert_eq!(compiled.status, Status::Ok);
let program = compiled.program.expect("no errors, so a program");

let outputs: Vec<Vec<String>> = (0..4u64)
    .map(|seed| {
        let options = RunOptions { seed, ..RunOptions::default() };
        engine.run(&program, options).output
    })
    .collect();
```

The same program, seed and limits give the same output.
`program.source_sha256()` is the sha256 of the source text.

## RunOptions and Limits

`RunOptions` is passed by value:

| field | type | default |
|---|---|---|
| `seed` | `u64` | `0` |
| `limits` | `Limits` | see below |
| `native_input` | `Option<serde_json::Value>` | `None` |
| `cancel` | `Option<CancelToken>` | `None` |

`Limits { fuel, max_paths, max_depth }` defaults to `100_000_000` units of fuel,
`1_000_000` paths of `Enumerate` and nested `infer` depth `16`. Each execution
— the program itself, a sample, a particle, a branch of `Enumerate` — gets its
own fuel and stops with `P0504` when it runs out. A machine step costs one
unit. A built-in whose work grows with its arguments pays for that work before
it starts, beyond 64 units included in the step: `range` one unit per element,
`concat` one per byte of the result, `print` and `to_string` one per node of
the value and one per byte of its strings, `==` and `!=` the sizes of both
values, `contains`, `index_of` and `lookup` that for every element up to the
match. `infer` with `Forward(n)`, `Importance(n)` or `SMC(n)` costs the calling
execution `n` units, with `MH(n, burn)` `n + burn`. So a program cannot take
more time or memory than its fuel allows by asking for a huge range, string or
number of samples. The memory is proportional to the fuel, not small: a list
from `range` takes about 100 bytes per element, a sample of `Forward` about as
much, a particle of `SMC` about 180. At the default fuel one `range` or
`infer` can take 10–18 GB; a host that needs less sets a lower `fuel`. A zero value is
not "unlimited": the run does not start and the report has `P9008` with status
`UsageError`. The same holds for `max_depth` above `MAX_DEPTH` (512). Each level
of nested `infer` takes stack, and the run gets a 16 MiB stack of its own, so
any thread may call `run` and `check_and_run` whatever its stack: 512 levels
leave room to spare even in a build without optimisation. Version 0.3.1 ran on
the caller's thread with no upper bound, and a deep nesting with a large
`max_depth` aborted the process. `check_and_run` checks the limits before it compiles the source or
applies the input, so `P9008` is then the only diagnostic.

The captured output is limited to 10 000 lines or 8 MiB, whichever comes first.
The excess stops the run with `P9002` and the status `RuntimeError`; the lines
printed before the limit stay in `report.output`. `P9002` replaces any runtime
error, so it is the only error diagnostic of that report; warnings of the
compilation still come before it. The limit is the same in the CLI.

The source and the native input are limited to 4 MiB each (`P9001`, `P9011`).

## Cancellation

```rust
use std::thread;
use probrel::{CancelToken, Engine, RunOptions, Source};

const SOURCE: &str = "print(1)\n"; // any program text

let token = CancelToken::new();
let options = RunOptions { cancel: Some(token.clone()), ..RunOptions::default() };

let canceller = token.clone();
thread::spawn(move || canceller.cancel());

let report = Engine::new().check_and_run(Source::new("", SOURCE), options);
// A cancelled run ends with `P9020` and `Status::RuntimeError`;
// the output printed so far is kept.
```

Clones of a `CancelToken` share one flag, and `cancel()` is safe to call from
any thread. The machine looks at the flag every so often, so a run stops soon,
not instantly. A run that finishes before it notices the flag is a normal run.

## Native input

`RunOptions::native_input` is the library form of `probrel run --input`. The
program marks one record literal with `// native-input: <variable>`, and the JSON
object replaces the literal:

```rust
use probrel::{Engine, RunOptions, Source};
use serde_json::json;

const SRC: &str = "record Company { name: String, size: Int }\n\
let company = Company { // native-input: company\n    name: \"x\",\n    size: 1\n}\n\
print(company.size)\n";

let options = RunOptions {
    native_input: Some(json!({ "name": "Acme", "size": 42 })),
    ..RunOptions::default()
};
let report = Engine::new().check_and_run(Source::new("", SRC), options);
assert_eq!(report.output, ["42"]);
```

Rules:

- The root is an object; supported fields are `String`, `Int`, `Float`, `Bool`.
  A missing field, an extra field, a wrong type and a number that is not a valid
  `Int` or `Float` are `P9015` to `P9018`. A field of an unsupported type is
  `P9017`. No marker is `P9014`. The messages of `P9013` to `P9018` no longer
  carry the old `Native input:` prefix.
- `check_and_run` with input compiles only the rewritten program, so a
  placeholder literal that is invalid on its own is fine.
- `compile` followed by `run` needs the original source to compile on its own;
  `run` with input then recompiles from the stored source.
- Spans of diagnostics always point into the source you passed, not into the
  rewritten text.
- `report.execution.input_sha256` is the sha256 of the input as compact JSON
  with the keys of every object sorted by their bytes, recursively, whatever
  order the `serde_json` map keeps; the input does not change `source_sha256`.

## Reports and diagnostics

Every report has `status: Status` and `diagnostics: Vec<Diagnostic>`.
`RunReport` adds `output: Vec<String>` (one entry per printed line) and
`execution: Option<ExecutionMetadata>` with `seed`, `limits` and
`input_sha256`; it is `None` when the run did not start. `ExecutionMetadata`
also has the public fields `engine_version` and `source_sha256`; they are not
serialized (in the JSON document they are `engine_version` and `source.sha256`).
`DumpReport` adds `stage` and `output`.

The reports, `Diagnostic`, `Primary`, `Label`, `Span`, `Position`,
`SourceRange`, `ExecutionMetadata`, `CliDocument` and `SourceInfo` are built by
the engine and are `#[non_exhaustive]`: read their fields, but do not build them
with a struct literal or match them exhaustively, because fields may be added in
0.3.x. A host diagnostic of your own is `Diagnostic::host(code, message,
source)`. `RunOptions` and `Limits` are plain structs you fill in yourself.

Everything is imported from the crate root (`probrel::Engine`,
`probrel::RunReport` and so on). Three modules stay public as namespaces:
`probrel::registry` (the code tables), `probrel::host_codes` (the `P9xxx`
constants) and `probrel::protocol` (the JSON envelope); `probrel::output` holds
`split_output`.

`Diagnostic` has the v1 shape: `code`, `severity` (`error` or `warning`),
`phase`, `message_key`, `message`, `primary` (`source`, `span` in bytes,
`range`), `labels` and `notes`. A host diagnostic has no span. The full list of
codes, their phases and message keys is in
[`docs/language/diagnostics.md`](../language/diagnostics.md); host codes
`P9001` to `P9020` are in the table in [`json-cli.md`](json-cli.md).
`Diagnostic::render` gives the human text of one diagnostic.

## Status and exit codes

| `Status` | exit code of the CLI | meaning |
|---|---|---|
| `Ok` | `0` | success; warnings may be present |
| `CompileError` | `1` | syntax, name, type, effect or pattern error |
| `RuntimeError` | `2` | the program failed, hit a limit, overflowed the output or was cancelled |
| `UsageError` | `64` | bad arguments, unreadable source, bad limit or bad native input |

`Status::exit_code()` returns the number. A panic inside the CLI exits with `70`;
the library does not catch panics.

## Known limitations: inputs that abort the process

A stack overflow is not a panic: the whole process aborts (exit code `134` on
Unix), there is no report, and `catch_unwind` does not help.

The length of a program does not cause one. A sequence of statements of any
length within the source limit is lowered, run and destroyed in loops, and a
`CompiledProgram` may be dropped on a thread with a small stack. Version 0.3.0
aborted in `compile`, `run`, `check_and_run` and
`dump(source, DumpStage::Core)` from about 4 000 statements in a debug build and
26 000 in a release build; version 0.3.1 fixes that.

Neither does the depth of a value. A recursive enum built in a loop, a list of
lists or a tuple inside a tuple can be printed, compared and destroyed at any
depth that fits in memory, on a thread with a small stack. In
version 0.3.1 a chain of 30 000 constructors aborted `print` in a release build,
and a program of about 65 bytes built one.

Nor does a large allocation the program asks for. Version 0.3.1 aborted for
lack of memory on `range(0, 1000000000000000)`, a string doubled in a loop and
`Forward(1000000000000000)`, or did not finish `print` and `==` of a
value whose parts are shared; now these run out of fuel with `P0504`.

Nor does the length of a string, a comment or a run of comments, in any
build. Version 0.3.1 built without optimisation, as `maturin develop` does,
aborted on a string literal or a line comment of 20 000 non-ASCII characters
and on 20 000 block comments in a row.

Nor does the nesting of an expression, a type or a pattern. `P0012` bounds
the height of the whole syntax tree at 1024 levels, so no tree deeper than that
reaches the passes that walk it. Version 0.3.1 counted each operator, call or
field chain on its own: a chain inside the parenthesised first operand of
another chain, many times over, aborted `check` from a 4 KB source in a debug
build and a 34 KB one in a release build.

Nor does the size of a pattern or the depth or size of a type. A pattern
with more than 4096 sub-patterns gets `P0404`, a type nested deeper than 2048
levels gets `P0207`, a type of more than 16 384 nodes gets `P0208`, and a long
chain of declarations is checked without a stack frame per declaration. A type
that holds another one twice, as in `let p1 = (p0, p0)`, shares it, but counts
it twice towards `P0208`: that is how large the type is when printed. Version
0.3.1 aborted `check` on a tuple pattern of 13 000 elements in a debug build
(35 000 in release), took gigabytes for a pattern of 6 000, took seconds and
hundreds of megabytes for a type that doubled its depth on every line of a
300-byte program, and more than two minutes and 6 GB for one that doubled its
size on every line of a 500-byte program.

`dump(source, DumpStage::Core)` of a long program can end the process for lack
of memory. Its text is indented by nesting level, so its size grows with the
square of the program's length: 100 MB for 10 000 statements, 400 MB for
20 000. A failed allocation aborts the process as a stack overflow does.

`check` can also run out of memory on a type close to the `P0208` bound that
holds type variables, used many times: every use can be a copy of its own. A
160 KB program that uses such a type 10 000 times takes 5.5 GB.
