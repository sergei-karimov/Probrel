use std::io::{IsTerminal, Write};
use std::panic::{self, UnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use probrel::{
    Diagnostic, DumpStage, Engine, Limits, MAX_SOURCE_BYTES, RunOptions, Severity, Source, Status,
    host_codes,
};

mod source_path;

use source_path::SourcePathError;

/// Exit code of an internal error (a panic).
const EXIT_INTERNAL: u8 = 70;

/// Default step limit of `run` (spec § 8).
const DEFAULT_FUEL: u64 = 100_000_000;

/// Default limit on the paths `Enumerate` may complete (spec § 7.6).
const DEFAULT_MAX_PATHS: u64 = 1_000_000;

/// Default depth of nested `infer` (spec § 7.6).
const DEFAULT_MAX_DEPTH: u32 = 16;

const LEGACY_EXTENSION_MESSAGE: &str =
    "probrel: расширение `.ksr` принадлежит прежнему имени Kestrel; переименуйте файл в `.probrel`";

#[derive(Parser)]
#[command(
    name = "probrel",
    version,
    about = "Typed probabilistic models with explicit inference."
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// Проверить программу: синтаксис, типы и эффекты.
    Check { file: PathBuf },
    /// Выполнить программу.
    Run {
        file: PathBuf,
        /// JSON-файл входной компании для Native host-слоя.
        #[arg(long)]
        input: Option<PathBuf>,
        /// Предел числа шагов машины на одно выполнение.
        #[arg(long, default_value_t = DEFAULT_FUEL)]
        fuel: u64,
        /// Seed генератора: один и тот же seed даёт тот же вывод.
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Предел числа путей, которые перебирает `Enumerate`.
        #[arg(long, default_value_t = DEFAULT_MAX_PATHS)]
        max_paths: u64,
        /// Предел вложенности `infer`.
        #[arg(long, default_value_t = DEFAULT_MAX_DEPTH)]
        max_depth: u32,
    },
    /// Показать промежуточное представление.
    Dump {
        file: PathBuf,
        #[arg(long, value_enum)]
        stage: Stage,
    },
}

#[derive(Clone, Copy, ValueEnum)]
enum Stage {
    Tokens,
    Ast,
    Hir,
    Core,
}

impl From<Stage> for DumpStage {
    fn from(stage: Stage) -> DumpStage {
        match stage {
            Stage::Tokens => DumpStage::Tokens,
            Stage::Ast => DumpStage::Ast,
            Stage::Hir => DumpStage::Hir,
            Stage::Core => DumpStage::Core,
        }
    }
}

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            // --help / --version are "errors" printed to stdout with success.
            let code = if err.use_stderr() {
                Status::UsageError.exit_code()
            } else {
                0
            };
            let _ = err.print();
            return ExitCode::from(code);
        }
    };
    ExitCode::from(exit_on_panic(|| execute(cli.command)))
}

/// Runs `f`; a panic becomes a message on stderr and exit code 70.
fn exit_on_panic(f: impl FnOnce() -> u8 + UnwindSafe) -> u8 {
    match panic::catch_unwind(f) {
        Ok(code) => code,
        Err(payload) => {
            let message = payload
                .downcast_ref::<&str>()
                .map(|s| (*s).to_owned())
                .or_else(|| payload.downcast_ref::<String>().cloned())
                .unwrap_or_else(|| "неизвестная ошибка".to_owned());
            eprintln!("probrel: внутренняя ошибка: {message}");
            EXIT_INTERNAL
        }
    }
}

fn execute(command: Command) -> u8 {
    let engine = Engine::new();
    match command {
        Command::Check { file } => with_source(&file, |source| {
            let report = engine.check(source.clone());
            print_diags(&source.text, &report.diagnostics);
            report.status.exit_code()
        }),
        Command::Dump { file, stage } => with_source(&file, |source| {
            let report = engine.dump(source.clone(), stage.into());
            print_stdout(&report.output);
            print_diags(&source.text, &report.diagnostics);
            report.status.exit_code()
        }),
        Command::Run {
            file,
            input,
            fuel,
            seed,
            max_paths,
            max_depth,
        } => with_source(&file, |source| {
            let native_input = match input.as_deref().map(read_input).transpose() {
                Ok(value) => value,
                Err(d) => {
                    print_diags("", &[*d]);
                    return Status::UsageError.exit_code();
                }
            };
            let options = RunOptions {
                seed,
                limits: Limits {
                    fuel,
                    max_paths,
                    max_depth,
                },
                native_input,
                cancel: None,
            };
            let report = engine.check_and_run(source.clone(), options);
            // Warnings, then the program output, then the error.
            let (errors, warnings): (Vec<_>, Vec<_>) = report
                .diagnostics
                .into_iter()
                .partition(|d| d.severity == Severity::Error);
            print_diags(&source.text, &warnings);
            print_stdout(&report.output);
            print_diags(&source.text, &errors);
            report.status.exit_code()
        }),
    }
}

/// Reads the source as bytes (the engine checks its size, the CLI its UTF-8).
fn with_source(path: &Path, run: impl FnOnce(&Source) -> u8) -> u8 {
    match load_source(path) {
        Ok(source) => run(&source),
        Err(d) => {
            print_diags("", &[*d]);
            Status::UsageError.exit_code()
        }
    }
}

fn load_source(path: &Path) -> Result<Source, Box<Diagnostic>> {
    let name = path.display().to_string();
    if let Err(error) = source_path::validate(path) {
        return Err(Box::new(match error {
            SourcePathError::LegacyKsr => Diagnostic::host(
                host_codes::LEGACY_EXTENSION,
                LEGACY_EXTENSION_MESSAGE.trim_start_matches("probrel: "),
                &name,
            ),
            SourcePathError::Unsupported => Diagnostic::host(
                host_codes::SOURCE_EXTENSION,
                "исходный файл должен иметь расширение `.probrel`",
                &name,
            ),
        }));
    }
    let bytes = std::fs::read(path).map_err(|err| {
        Box::new(Diagnostic::host(
            host_codes::SOURCE_UNREADABLE,
            format!("не удалось прочитать {name}: {err}"),
            &name,
        ))
    })?;
    let text = String::from_utf8(bytes).map_err(|_| {
        Box::new(Diagnostic::host(
            host_codes::SOURCE_NOT_UTF8,
            format!("{name}: исходный текст не в UTF-8"),
            &name,
        ))
    })?;
    Ok(Source::new(name, text))
}

/// Reads the `--input` file as JSON; the engine checks what the JSON holds.
fn read_input(path: &Path) -> Result<serde_json::Value, Box<Diagnostic>> {
    let name = path.display().to_string();
    let bytes = std::fs::read(path).map_err(|err| {
        Box::new(Diagnostic::host(
            host_codes::INPUT_UNREADABLE,
            format!("Native input: не удалось прочитать {name}: {err}"),
            &name,
        ))
    })?;
    if bytes.len() > MAX_SOURCE_BYTES {
        return Err(Box::new(Diagnostic::host(
            host_codes::INPUT_TOO_LARGE,
            format!(
                "Native input: файл {name} занимает {} байт, предел {MAX_SOURCE_BYTES}",
                bytes.len()
            ),
            &name,
        )));
    }
    serde_json::from_slice(&bytes).map_err(|err| {
        Box::new(Diagnostic::host(
            host_codes::INPUT_INVALID_JSON,
            format!("Native input: некорректный JSON: {err}"),
            &name,
        ))
    })
}

fn print_stdout(lines: &[String]) {
    let mut out = std::io::stdout().lock();
    for line in lines {
        let _ = writeln!(out, "{line}");
    }
    let _ = out.flush();
}

fn print_diags(src: &str, diags: &[Diagnostic]) {
    let color = std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    for d in diags {
        eprint!("{}", d.render(src, color));
    }
}

#[cfg(test)]
mod tests {
    use super::exit_on_panic;

    #[test]
    fn a_panic_exits_with_70() {
        assert_eq!(exit_on_panic(|| panic!("boom")), 70);
    }

    #[test]
    fn a_normal_exit_code_passes_through() {
        assert_eq!(exit_on_panic(|| 2), 2);
    }
}
