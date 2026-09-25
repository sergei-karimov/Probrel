use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use kestrel_core::{lower, program_to_text};
use kestrel_infer::{Limits, run_program};
use kestrel_syntax::{Diagnostic, TokenKind, lex, parse, program_to_sexpr};
use kestrel_types::{check, hir, hir_print};

/// Exit codes (spec § 9).
const EXIT_COMPILE_ERROR: u8 = 1;
const EXIT_RUNTIME_ERROR: u8 = 2;
const EXIT_USAGE: u8 = 64;

/// Default step limit of `run` (spec § 8).
const DEFAULT_FUEL: u64 = 100_000_000;

/// Default limit on the paths `Enumerate` may complete (spec § 7.6).
const DEFAULT_MAX_PATHS: u64 = 1_000_000;

/// How deeply `infer` may nest (spec § 7.6).
const MAX_DEPTH: u32 = 16;

#[derive(Parser)]
#[command(
    name = "kestrel",
    version,
    about = "Kestrel — вероятностный язык программирования"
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
        /// Предел числа шагов машины на одно выполнение.
        #[arg(long, default_value_t = DEFAULT_FUEL)]
        fuel: u64,
        /// Seed генератора: один и тот же seed даёт тот же вывод.
        #[arg(long, default_value_t = 0)]
        seed: u64,
        /// Предел числа путей, которые перебирает `Enumerate`.
        #[arg(long, default_value_t = DEFAULT_MAX_PATHS)]
        max_paths: u64,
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

fn main() -> ExitCode {
    let cli = match Cli::try_parse() {
        Ok(cli) => cli,
        Err(err) => {
            // --help / --version are "errors" printed to stdout with success.
            let code = if err.use_stderr() { EXIT_USAGE } else { 0 };
            let _ = err.print();
            return ExitCode::from(code);
        }
    };
    match cli.command {
        Command::Check { file } => with_source(&file, |name, src| {
            let (_, diags) = parse_and_check(src);
            report(name, src, &diags)
        }),
        Command::Dump {
            file,
            stage: Stage::Tokens,
        } => with_source(&file, |name, src| {
            let (tokens, diags) = lex(src);
            for t in tokens.iter().filter(|t| t.kind != TokenKind::Eof) {
                println!("{}..{} {:?}", t.span.start, t.span.end, t.kind);
            }
            report(name, src, &diags)
        }),
        Command::Dump {
            file,
            stage: Stage::Ast,
        } => with_source(&file, |name, src| {
            let result = parse(src);
            if result.diagnostics.is_empty() {
                println!("{}", program_to_sexpr(&result.program));
            }
            report(name, src, &result.diagnostics)
        }),
        Command::Dump {
            file,
            stage: Stage::Hir,
        } => with_source(&file, |name, src| {
            let (hir, diags) = parse_and_check(src);
            if let Some(hir) = hir {
                println!("{}", hir_print::program_to_sexpr(&hir));
            }
            report(name, src, &diags)
        }),
        Command::Dump {
            file,
            stage: Stage::Core,
        } => with_source(&file, |name, src| {
            let (hir, diags) = parse_and_check(src);
            if let Some(hir) = hir {
                print!("{}", program_to_text(&lower(&hir)));
            }
            report(name, src, &diags)
        }),
        Command::Run {
            file,
            fuel,
            seed,
            max_paths,
        } => with_source(&file, |name, src| {
            let (hir, diags) = parse_and_check(src);
            let Some(hir) = hir else {
                return report(name, src, &diags);
            };
            // Warnings are printed before the program runs.
            print_diags(name, src, &diags);
            let program = lower(&hir);
            let limits = Limits {
                fuel,
                max_paths,
                max_depth: MAX_DEPTH,
            };
            let mut stdout = std::io::stdout().lock();
            match run_program(&program, &mut stdout, &limits, seed) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => {
                    drop(stdout);
                    print_diags(name, src, &[error.diagnostic()]);
                    ExitCode::from(EXIT_RUNTIME_ERROR)
                }
            }
        }),
    }
}

/// Parses, then — only if parsing succeeded — checks types and effects.
fn parse_and_check(src: &str) -> (Option<hir::Program>, Vec<Diagnostic>) {
    let parsed = parse(src);
    if !parsed.diagnostics.is_empty() {
        return (None, parsed.diagnostics);
    }
    let checked = check(&parsed.program);
    (checked.hir, checked.diagnostics)
}

fn with_source(path: &Path, run: impl FnOnce(&str, &str) -> ExitCode) -> ExitCode {
    match std::fs::read_to_string(path) {
        Ok(src) => run(&path.display().to_string(), &src),
        Err(err) => {
            eprintln!("kestrel: не удалось прочитать {}: {err}", path.display());
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn print_diags(file: &str, src: &str, diags: &[Diagnostic]) {
    let color = std::io::stderr().is_terminal() && std::env::var_os("NO_COLOR").is_none();
    for d in diags {
        eprint!("{}", d.render(file, src, color));
    }
}

/// Prints diagnostics to stderr; fails only if one of them is an error
/// (warnings alone keep exit code 0).
fn report(file: &str, src: &str, diags: &[Diagnostic]) -> ExitCode {
    print_diags(file, src, diags);
    if diags.iter().any(Diagnostic::is_error) {
        ExitCode::from(EXIT_COMPILE_ERROR)
    } else {
        ExitCode::SUCCESS
    }
}
