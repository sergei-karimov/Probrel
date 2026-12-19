# The JSON CLI protocol

`--format json` makes `probrel` print one machine-readable document instead of
text for people. The protocol is named `probrel.cli/v1`; the document is
described by [`schemas/cli-v1.schema.json`](../../schemas/cli-v1.schema.json)
(JSON Schema 2020-12).

```bash
probrel check FILE.probrel --format json
probrel run FILE.probrel --format json [--seed N] [--fuel N] [--max-paths N] [--max-depth N] [--input FILE.json]
probrel dump FILE.probrel --stage core --format json
```

`--format` takes `human` (the default) or `json`. In JSON mode stdout holds
exactly one UTF-8 JSON document on one line with a trailing newline, for every
recognized outcome: success, compile error, runtime error and usage error. A
program's `print` does not write to stdout; it goes into `output`. stderr stays
empty, except for a panic (see below). The exit code is the same as in human
mode.

## The envelope

All nine fields are always present. A field that does not apply is `null` or an
empty array; it is never omitted.

| field | type | meaning |
|---|---|---|
| `protocol` | string | always `"probrel.cli/v1"` |
| `command` | `"check"`, `"run"`, `"dump"` or `null` | the command; `null` when it could not be recognized |
| `status` | string | `ok`, `compile_error`, `runtime_error` or `usage_error` |
| `engine_version` | string | the version of the engine that produced the document, for example `0.3.1` |
| `source` | object or `null` | `{ "name", "sha256" }` of the source; `null` when there is none (bad arguments). `sha256` is `null` when the text was not read |
| `stage` | string or `null` | `tokens`, `ast`, `hir` or `core` for `dump`; otherwise `null` |
| `diagnostics` | array | diagnostics in the v1 shape, below |
| `output` | array of strings | the lines the program printed (`run`) or the dump text (`dump`); empty for `check` |
| `execution` | object or `null` | for a started `run`: `seed`, `limits` (`fuel`, `max_paths`, `max_depth`) and `input_sha256`; otherwise `null` |

A successful run:

```json
{"protocol":"probrel.cli/v1","command":"run","status":"ok","engine_version":"0.3.1","source":{"name":"coin.probrel","sha256":"..."},"stage":null,"diagnostics":[],"output":["0.6678373315580723","0.666708514129076"],"execution":{"seed":7,"limits":{"fuel":100000000,"max_paths":1000000,"max_depth":16},"input_sha256":null}}
```

`execution.input_sha256` is `null` without `--input`, otherwise the sha256 of
the input as compact JSON with the keys of every object sorted by their bytes,
recursively; the order of keys in the file does not matter. The input does not
change `source.sha256`.

A run that fails keeps what it printed before the failure: `output` holds those
lines and `diagnostics` the error. If the output overflows its limit
(10 000 lines or 8 MiB), `output` keeps the lines before the limit and `P9002`
replaces any runtime error, so it is the only error diagnostic; warnings of the
compilation still come before it.

## Diagnostics

Each element of `diagnostics`:

| field | type | meaning |
|---|---|---|
| `code` | string | a stable code `Pdddd` |
| `severity` | string | `error` or `warning` |
| `phase` | string | `lex`, `parse`, `name`, `type`, `effect`, `pattern`, `runtime` or `host` |
| `message_key` | string | a stable key of the message, for example `type.mismatch` |
| `message` | string | the message text (currently Russian) |
| `primary` | object | `source` (a name), `span` and `range` |
| `labels` | array | secondary spans: `{ "message", "span" }` |
| `notes` | array of strings | extra remarks |

`span` is `{ "start_byte", "end_byte" }`, a half-open byte range in the text you
passed; it is `null` for host diagnostics. `range` (line and character) is
`null` in this version. With `--input`, spans point into your source, not into
the program with the input applied.

Argument errors in JSON mode (an unknown flag, a missing argument, a value that
does not parse) give one `P9009` document. It has no source, so `source` is
`null`, `command` is the command if it was recognized, and
`diagnostics[0].primary.source` is the sentinel string `"<arguments>"`, with
`span` and `range` `null`. `message` is the first line of clap's error; its
other non-empty lines, trimmed and without the `Usage:` and `--help` footer, are
in `notes` (for a missing file, `["<FILE>"]`). `--help` and `--version` stay human text with exit
code `0`, even together with `--format json`.

## Rules of v1

- Consumers must ignore unknown fields. Fields may be added in v1.
- A field is never omitted: where it does not apply it is `null` or `[]`.
- Removing a field or changing its type needs `probrel.cli/v2`.
- Numbers in the document are never `NaN` or `Infinity`.
- Exit codes: `0` ok, `1` compile error, `2` runtime error, `64` usage error,
  `70` internal error (a panic). On a panic stdout is empty, and stderr
  carries Rust's panic message followed by a line `probrel: внутренняя ошибка: …`.

### Known limitations: inputs that abort the process

On a stack overflow the process aborts: stdout has no document, stderr has
Rust's `stack overflow` message and the exit code is `134` (SIGABRT), not `70`.

The length of a program does not cause one. Version 0.3.0 aborted in `run`
and `dump --stage core` from about 4 000 statements in a debug build and 26 000
in a release build; version 0.3.1 fixes that. `dump --stage core` of a long
program can still end the process in another way: its text grows with the
square of the program's length (100 MB for 10 000 statements), and the process
aborts when memory runs out.

Nor does the depth of a value built at run time: version 0.3.1 aborted `print`
of a chain of 30 000 constructors in a release build. Nor does a huge
`range`, string or number of samples: they run out of fuel (`P0504`) instead of
memory. Other inputs still
overflow the stack. They are listed in the
[Rust guide](rust.md#known-limitations-inputs-that-abort-the-process).

Golden examples of every outcome, validated against the schema in the tests, are
in [`crates/probrel-cli/tests/json/`](../../crates/probrel-cli/tests/json/). They
use the placeholders `<engine-version>` and `<source-sha256>` for the two values
that change.

## Host codes

Errors of the environment around a program have codes `P9001` to `P9020`, phase
`host` and no span. In the human CLI they print as `[P9xxx] probrel: message`.

| code | `message_key` | status | when |
|---|---|---|---|
| `P9001` | `host.source_too_large` | `usage_error` | the source is over 4 MiB |
| `P9002` | `host.output_limit` | `runtime_error` | the output is over 10 000 lines or 8 MiB |
| `P9003` | `host.path_escape` | `usage_error` | reserved, not emitted |
| `P9004` | `host.source_unreadable` | `usage_error` | the file could not be read |
| `P9005` | `host.source_not_utf8` | `usage_error` | the source is not UTF-8 |
| `P9006` | `host.source_extension` | `usage_error` | the extension is not `.probrel` |
| `P9007` | `host.legacy_extension` | `usage_error` | the extension of the previous product name |
| `P9008` | `host.bad_limit` | `usage_error` | a limit equal to `0`; checked before the source is compiled and the input applied |
| `P9009` | `host.bad_arguments` | `usage_error` | the CLI arguments did not parse |
| `P9010` | `host.input_unreadable` | `usage_error` | the `--input` file could not be read |
| `P9011` | `host.input_too_large` | `usage_error` | the input is over 4 MiB |
| `P9012` | `host.input_invalid_json` | `usage_error` | the input is not JSON |
| `P9013` | `host.input_not_object` | `usage_error` | the root of the input is not an object |
| `P9014` | `host.input_marker` | `usage_error` | no valid `// native-input` marker in the source |
| `P9015` | `host.input_missing_field` | `usage_error` | a record field is missing from the input |
| `P9016` | `host.input_extra_field` | `usage_error` | the input has an extra field |
| `P9017` | `host.input_wrong_type` | `usage_error` | a field has the wrong or an unsupported type |
| `P9018` | `host.input_unrepresentable` | `usage_error` | a number is not a valid `Int` or `Float`, including a number in the `--input` file that does not fit a `Float` (`1e400`) |
| `P9020` | `host.cancelled` | `runtime_error` | the run was cancelled through `CancelToken` (library only) |

`P9019` is unused. Language codes `P0001` to `P0514` are in
[`docs/language/diagnostics.md`](../language/diagnostics.md). The same engine and
the same codes serve the Rust API: see [`rust.md`](rust.md).
