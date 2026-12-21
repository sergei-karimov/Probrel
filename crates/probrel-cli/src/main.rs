use std::io::{IsTerminal, Read, Write};
use std::panic::{self, UnwindSafe};
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::error::ErrorKind;
use clap::{Parser, Subcommand, ValueEnum};
use probrel::{
    CliDocument, Diagnostic, DumpStage, Engine, Limits, MAX_INPUT_BYTES, RunOptions, Severity,
    Source, SourceInfo, Status, host_codes,
};

mod source_path;

use source_path::SourcePathError;

/// Exit code of an internal error (a panic).
const EXIT_INTERNAL: u8 = 70;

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
    Check {
        file: PathBuf,
        #[arg(long, value_enum, default_value_t = Format::Human)]
        format: Format,
    },
    /// Выполнить программу.
    Run {
        file: PathBuf,
        /// JSON-файл входной компании для Native host-слоя.
        #[arg(long)]
        input: Option<PathBuf>,
        /// Топливо одного выполнения: единица на шаг машины плюс работа
        /// `range`, `print`, `==` и других встроенных функций по размеру данных.
        #[arg(long, default_value_t = Limits::default().fuel)]
        fuel: u64,
        /// Seed генератора: один и тот же seed даёт тот же вывод.
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Предел числа путей, которые перебирает `Enumerate`.
        #[arg(long, default_value_t = Limits::default().max_paths)]
        max_paths: u64,
        /// Предел вложенности `infer`, от 1 до 512.
        #[arg(long, default_value_t = Limits::default().max_depth)]
        max_depth: u32,
        #[arg(long, value_enum, default_value_t = Format::Human)]
        format: Format,
    },
    /// Показать промежуточное представление.
    Dump {
        file: PathBuf,
        #[arg(long, value_enum)]
        stage: Stage,
        #[arg(long, value_enum, default_value_t = Format::Human)]
        format: Format,
    },
}

/// How a command reports its outcome.
#[derive(Clone, Copy, PartialEq, Eq, ValueEnum)]
enum Format {
    /// Text for people: diagnostics on stderr, program output on stdout.
    Human,
    /// One `probrel.cli/v1` document on stdout.
    Json,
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
        Err(err) => return ExitCode::from(report_parse_error(&err)),
    };
    ExitCode::from(exit_on_panic(|| execute(cli.command)))
}

/// Prints a clap error and returns the exit code. In JSON mode it is a `P9009`
/// document; `--help` and `--version` always stay human text.
fn report_parse_error(err: &clap::Error) -> u8 {
    let informational = matches!(
        err.kind(),
        ErrorKind::DisplayHelp | ErrorKind::DisplayVersion
    );
    if !informational {
        let args: Vec<String> = std::env::args_os()
            .skip(1)
            .map(|a| a.to_string_lossy().into_owned())
            .collect();
        if json_requested(&args) {
            let rendered = err.render().to_string();
            let (message, notes) = clap_message(&rendered);
            let command = args
                .first()
                .and_then(|a| ["check", "run", "dump"].into_iter().find(|c| c == a));
            let mut diagnostic =
                Diagnostic::host(host_codes::BAD_ARGUMENTS, message, "<arguments>");
            diagnostic.notes = notes;
            return emit(&CliDocument::usage(command, diagnostic));
        }
    }
    // --help / --version are "errors" printed to stdout with success.
    let code = if err.use_stderr() {
        Status::UsageError.exit_code()
    } else {
        0
    };
    let _ = err.print();
    code
}

/// Splits a rendered clap error into the message (its first line, without
/// `error: `) and notes: the other non-empty lines, trimmed, without the usage
/// and `--help` footer.
fn clap_message(rendered: &str) -> (String, Vec<String>) {
    let mut lines = rendered.lines();
    let first = lines.next().unwrap_or_default();
    let message = first.strip_prefix("error: ").unwrap_or(first).to_owned();
    let notes = lines
        .map(str::trim)
        .filter(|l| {
            !l.is_empty() && !l.starts_with("Usage:") && !l.starts_with("For more information")
        })
        .map(str::to_owned)
        .collect();
    (message, notes)
}

/// Whether the raw arguments ask for `--format json`.
fn json_requested(args: &[String]) -> bool {
    let args = args.split(|a| a == "--").next().unwrap_or_default();
    args.iter().enumerate().any(|(i, a)| {
        a == "--format=json" || (a == "--format" && args.get(i + 1).is_some_and(|v| v == "json"))
    })
}

/// Prints the one JSON document of a command and returns its exit code.
fn emit(document: &CliDocument) -> u8 {
    let mut out = std::io::stdout().lock();
    let _ = out.write_all(document.to_line().as_bytes());
    let _ = out.flush();
    document.status.exit_code()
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
        Command::Check { file, format } => with_source(&file, format, "check", |source| {
            let report = engine.check(source.clone());
            if format == Format::Json {
                return emit(&CliDocument::from_check(source, report));
            }
            print_diags(&source.text, &report.diagnostics);
            report.status.exit_code()
        }),
        Command::Dump {
            file,
            stage,
            format,
        } => with_source(&file, format, "dump", |source| {
            let report = engine.dump(source.clone(), stage.into());
            if format == Format::Json {
                return emit(&CliDocument::from_dump(source, report));
            }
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
            format,
        } => with_source(&file, format, "run", |source| {
            let native_input = match input.as_deref().map(read_input).transpose() {
                Ok(value) => value,
                Err(d) => return fail(format, "run", SourceInfo::of(source), *d),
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
            if format == Format::Json {
                return emit(&CliDocument::from_run(source, report));
            }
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

/// A usage error of the host: a document in JSON mode, stderr text otherwise.
fn fail(format: Format, command: &'static str, source: SourceInfo, d: Diagnostic) -> u8 {
    match format {
        Format::Json => emit(&CliDocument::host_failure(command, source, d)),
        Format::Human => {
            print_diags("", &[d]);
            Status::UsageError.exit_code()
        }
    }
}

/// Reads the source as bytes (the engine checks its size, the CLI its UTF-8).
fn with_source(
    path: &Path,
    format: Format,
    command: &'static str,
    run: impl FnOnce(&Source) -> u8,
) -> u8 {
    match load_source(path) {
        Ok(source) => run(&source),
        Err(d) => {
            let source = SourceInfo::unread(d.primary.source.clone());
            fail(format, command, source, *d)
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

/// Reads the `--input` file as JSON; the engine checks what the JSON holds. The
/// size is checked before the file is read whole.
fn read_input(path: &Path) -> Result<serde_json::Value, Box<Diagnostic>> {
    let name = path.display().to_string();
    let unreadable = |err: std::io::Error| {
        Box::new(Diagnostic::host(
            host_codes::INPUT_UNREADABLE,
            format!("Native input: не удалось прочитать {name}: {err}"),
            &name,
        ))
    };
    let too_large = || {
        Box::new(Diagnostic::host(
            host_codes::INPUT_TOO_LARGE,
            format!("Native input: файл {name} больше предела в {MAX_INPUT_BYTES} байт"),
            &name,
        ))
    };
    let file = std::fs::File::open(path).map_err(unreadable)?;
    let limit = MAX_INPUT_BYTES as u64;
    if file
        .metadata()
        .is_ok_and(|meta| meta.is_file() && meta.len() > limit)
    {
        return Err(too_large());
    }
    // A pipe or a file that grew has no trustworthy length: read one byte past
    // the limit at most.
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(unreadable)?;
    if bytes.len() as u64 > limit {
        return Err(too_large());
    }
    serde_json::from_slice(&bytes).map_err(|err| {
        // serde_json has no public error code for a number that does not fit an
        // f64 (`1e400`); spec § 6.3 makes it P9018, not invalid JSON.
        Box::new(if err.to_string().starts_with("number out of range") {
            Diagnostic::host(
                host_codes::INPUT_UNREPRESENTABLE,
                format!("число в JSON не представимо допустимым Int или Float: {err}"),
                &name,
            )
        } else {
            Diagnostic::host(
                host_codes::INPUT_INVALID_JSON,
                format!("Native input: некорректный JSON: {err}"),
                &name,
            )
        })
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
