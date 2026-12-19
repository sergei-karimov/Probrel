//! `Engine::run`: execute a compiled program with limits, captured output and
//! cancellation (spec § 5).

use std::io::{self, Write};

use probrel_core::lower;
use probrel_machine::Stop;
use serde::Serialize;

use crate::cancel::CancelToken;
use crate::diagnostic::{Diagnostic, Phase};
use crate::engine::{
    CompiledProgram, Engine, Source, analyze_unchecked, host_status, sha256_hex, size_error,
};
use crate::host_codes;
use crate::native;
use crate::output::split_output;
use crate::registry::{self, Status};

/// The most lines a run may print.
pub const MAX_OUTPUT_LINES: usize = 10_000;
/// The most bytes a run may print.
pub const MAX_OUTPUT_BYTES: usize = 8 * 1024 * 1024;

const OUTPUT_LIMIT_MESSAGE: &str = "вывод программы превысил лимит: 10 000 строк или 8 MiB";

/// The largest `max_depth`: each nested `infer` takes stack, about 12 KiB in
/// a debug build, and runs on the 16 MiB stack of `with_big_stack`, which
/// holds some 1 400 levels of the hungriest strategy (issue #16). The bound
/// leaves room for more than twice that.
pub const MAX_DEPTH: u32 = 512;

/// Limits of one run; every one must be positive, and `max_depth` at most
/// `MAX_DEPTH`.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize)]
pub struct Limits {
    pub fuel: u64,
    pub max_paths: u64,
    pub max_depth: u32,
}

impl Default for Limits {
    fn default() -> Limits {
        let d = probrel_infer::Limits::default();
        Limits {
            fuel: d.fuel,
            max_paths: d.max_paths,
            max_depth: d.max_depth,
        }
    }
}

/// Everything a run takes besides the program.
#[derive(Clone, Debug, Default)]
pub struct RunOptions {
    pub seed: u64,
    pub limits: Limits,
    pub native_input: Option<serde_json::Value>,
    pub cancel: Option<CancelToken>,
}

/// What a run was executed with.
#[derive(Clone, Debug, Serialize)]
#[non_exhaustive]
pub struct ExecutionMetadata {
    pub seed: u64,
    pub limits: Limits,
    #[serde(skip_serializing)]
    pub engine_version: &'static str,
    #[serde(skip_serializing)]
    pub source_sha256: String,
    pub input_sha256: Option<String>,
}

/// The result of `Engine::run` and `Engine::check_and_run`.
#[derive(Clone, Debug, Serialize)]
#[non_exhaustive]
pub struct RunReport {
    pub status: Status,
    pub diagnostics: Vec<Diagnostic>,
    pub output: Vec<String>,
    pub execution: Option<ExecutionMetadata>,
}

impl RunReport {
    fn failed(status: Status, diagnostics: Vec<Diagnostic>) -> RunReport {
        RunReport {
            status,
            diagnostics,
            output: Vec::new(),
            execution: None,
        }
    }
}

/// Collects output by whole lines; a line that would pass a limit is dropped and
/// the run is stopped with `P9002`.
struct CapturedOutput<'a> {
    done: Vec<u8>,
    pending: Vec<u8>,
    lines: usize,
    stop: &'a Stop,
    overflowed: bool,
}

impl<'a> CapturedOutput<'a> {
    fn new(stop: &'a Stop) -> CapturedOutput<'a> {
        CapturedOutput {
            done: Vec::new(),
            pending: Vec::new(),
            lines: 0,
            stop,
            overflowed: false,
        }
    }

    fn overflow(&mut self) {
        self.overflowed = true;
        self.pending.clear();
        self.stop
            .request(host_codes::OUTPUT_LIMIT, OUTPUT_LIMIT_MESSAGE);
    }

    fn into_lines(mut self) -> Vec<String> {
        if !self.overflowed {
            self.done.append(&mut self.pending);
        }
        split_output(&String::from_utf8_lossy(&self.done))
    }
}

impl Write for CapturedOutput<'_> {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if self.overflowed {
            return Ok(buf.len());
        }
        let mut rest = buf;
        while !rest.is_empty() {
            let (chunk, ends_line) = match rest.iter().position(|b| *b == b'\n') {
                Some(i) => (&rest[..=i], true),
                None => (rest, false),
            };
            rest = &rest[chunk.len()..];
            if self.done.len() + self.pending.len() + chunk.len() > MAX_OUTPUT_BYTES
                || (ends_line && self.lines + 1 > MAX_OUTPUT_LINES)
            {
                self.overflow();
                break;
            }
            self.pending.extend_from_slice(chunk);
            if ends_line {
                self.done.append(&mut self.pending);
                self.lines += 1;
            }
        }
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

fn limit_error(limits: &Limits) -> Option<String> {
    let zero = |name: &str| format!("лимит `{name}` должен быть больше нуля");
    if limits.fuel == 0 {
        Some(zero("fuel"))
    } else if limits.max_paths == 0 {
        Some(zero("max-paths"))
    } else if limits.max_depth == 0 {
        Some(zero("max-depth"))
    } else if limits.max_depth > MAX_DEPTH {
        Some(format!(
            "лимит `max-depth` не может быть больше {MAX_DEPTH}"
        ))
    } else {
        None
    }
}

/// A program rewritten with native input: its Core, the warnings of compiling it
/// (spans in the user's text) and the hash of the input.
struct WithInput {
    core: probrel_core::Program,
    warnings: Vec<Diagnostic>,
    input_sha256: String,
    map: native::SpanMap,
}

impl Engine {
    /// Runs a compiled program. Safe to call from many threads at once.
    ///
    /// With `native_input` the input is applied to the stored source and the result
    /// is compiled again; errors come back with spans of the user's source.
    pub fn run(&self, program: &CompiledProgram, options: RunOptions) -> RunReport {
        let source = program.source();
        if let Some(report) = bad_limits(&options, source) {
            return report;
        }
        match &options.native_input {
            None => self.execute(
                source,
                program.core(),
                program.source_sha256(),
                None,
                &options,
            ),
            Some(input) => match rewrite(source, input) {
                Ok(rewritten) => self.execute(
                    source,
                    &rewritten.core,
                    program.source_sha256(),
                    Some((rewritten.input_sha256, rewritten.map)),
                    &options,
                ),
                Err(report) => *report,
            },
        }
    }

    fn execute(
        &self,
        source: &Source,
        core: &probrel_core::Program,
        source_sha256: &str,
        input: Option<(String, native::SpanMap)>,
        options: &RunOptions,
    ) -> RunReport {
        let limits = probrel_infer::Limits {
            fuel: options.limits.fuel,
            max_paths: options.limits.max_paths,
            max_depth: options.limits.max_depth,
        };
        let cancel = options.cancel.as_ref().map(|token| token.flag());
        let seed = options.seed;
        // Each nested `infer` takes Rust stack (issue #16): on the big stack,
        // `MAX_DEPTH` levels fit whatever thread the host calls from. The
        // stop and the output live on that thread, with the run.
        let (result, overflowed, output) = probrel_syntax::with_big_stack(move || {
            let stop = match cancel {
                Some(flag) => Stop::with_cancel(flag, host_codes::CANCELLED, "выполнение отменено"),
                None => Stop::new(),
            };
            let mut out = CapturedOutput::new(&stop);
            let result = probrel_infer::run_program_with(core, &mut out, &limits, seed, &stop);
            let overflowed = out.overflowed;
            (result, overflowed, out.into_lines())
        });
        // The machine looks at the stop only now and then, so a run can end normally
        // or fail otherwise after its output was already cut. P9002 explains the cut.
        let (status, diagnostics) = if overflowed {
            (
                Status::RuntimeError,
                vec![Diagnostic::host(
                    host_codes::OUTPUT_LIMIT,
                    OUTPUT_LIMIT_MESSAGE,
                    &source.name,
                )],
            )
        } else {
            match result {
                Ok(()) => (Status::Ok, Vec::new()),
                Err(error) => {
                    let internal = error.diagnostic();
                    // A host code the stop put into the machine (P9020) has no
                    // place in the source, whatever span the machine was at.
                    let mut d = match registry::describe(internal.code) {
                        Some((Phase::Host, _)) => {
                            Diagnostic::host(internal.code, internal.message, &source.name)
                        }
                        _ => Diagnostic::from_internal(&internal, &source.name),
                    };
                    if let Some((_, map)) = &input {
                        map.map_diagnostic(&mut d);
                    }
                    (Status::RuntimeError, vec![d])
                }
            }
        };
        RunReport {
            status,
            diagnostics,
            output,
            execution: Some(ExecutionMetadata {
                seed: options.seed,
                limits: options.limits,
                engine_version: env!("CARGO_PKG_VERSION"),
                source_sha256: source_sha256.to_owned(),
                input_sha256: input.map(|(sha, _)| sha),
            }),
        }
    }

    /// Compiles `source` and, if it has no errors, runs it. Warnings of the
    /// compilation come first in `diagnostics`. A zero limit is reported before
    /// the source is compiled.
    ///
    /// With `native_input` only the rewritten program is compiled, so a placeholder
    /// literal that is invalid on its own is fine.
    pub fn check_and_run(&self, source: Source, options: RunOptions) -> RunReport {
        // Limits first on both paths: a zero limit is P9008 whatever the source
        // and the input hold.
        if let Some(report) = bad_limits(&options, &source) {
            return report;
        }
        if let Some(input) = &options.native_input {
            if let Some(d) = size_error(&source) {
                return RunReport::failed(host_status(&d), vec![d]);
            }
            return match rewrite(&source, input) {
                Ok(rewritten) => {
                    let mut report = self.execute(
                        &source,
                        &rewritten.core,
                        &sha256_hex(source.text.as_bytes()),
                        Some((rewritten.input_sha256, rewritten.map)),
                        &options,
                    );
                    let mut diagnostics = rewritten.warnings;
                    diagnostics.append(&mut report.diagnostics);
                    report.diagnostics = diagnostics;
                    report
                }
                Err(report) => *report,
            };
        }
        let compiled = self.compile(source);
        match compiled.program {
            Some(program) => {
                let mut report = self.run(&program, options);
                let mut diagnostics = compiled.diagnostics;
                diagnostics.append(&mut report.diagnostics);
                report.diagnostics = diagnostics;
                report
            }
            None => RunReport::failed(compiled.status, compiled.diagnostics),
        }
    }
}

fn bad_limits(options: &RunOptions, source: &Source) -> Option<RunReport> {
    limit_error(&options.limits).map(|message| {
        RunReport::failed(
            Status::UsageError,
            vec![Diagnostic::host(
                host_codes::BAD_LIMIT,
                message,
                &source.name,
            )],
        )
    })
}

/// Applies `input` to `source` and compiles the result. The error is a finished
/// report: a usage error, or the compile diagnostics mapped to the user's text.
fn rewrite(source: &Source, input: &serde_json::Value) -> Result<WithInput, Box<RunReport>> {
    let fail = |(code, message): (&'static str, String)| {
        Box::new(RunReport::failed(
            Status::UsageError,
            vec![Diagnostic::host(code, message, &source.name)],
        ))
    };
    let serialized = native::serialize_input(input).map_err(fail)?;
    let (text, map) = native::apply(&source.text, input).map_err(fail)?;
    let input_sha256 = sha256_hex(serialized.as_bytes());
    // The rewritten text is not size-checked: source and input were limited on
    // their own, and escaping may grow the text.
    let analysis = analyze_unchecked(&Source {
        name: source.name.clone(),
        text,
    });
    let mut diagnostics = analysis.diagnostics;
    diagnostics.iter_mut().for_each(|d| map.map_diagnostic(d));
    match (analysis.status, analysis.hir) {
        (Status::Ok, Some(hir)) => Ok(WithInput {
            core: lower(&hir),
            warnings: diagnostics,
            input_sha256,
            map,
        }),
        (status, _) => Err(Box::new(RunReport::failed(status, diagnostics))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn split_writes_are_one_line() {
        let stop = Stop::new();
        let mut out = CapturedOutput::new(&stop);
        out.write_all(b"ab").unwrap();
        out.write_all(b"c\nd").unwrap();
        assert_eq!(out.into_lines(), vec!["abc".to_owned(), "d".to_owned()]);
    }
}
