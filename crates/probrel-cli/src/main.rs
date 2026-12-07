use std::fs;
use std::io::IsTerminal;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::{Parser, Subcommand, ValueEnum};
use probrel_core::{lower, program_to_text};
use probrel_infer::{Limits, run_program};
use probrel_syntax::{Diagnostic, TokenKind, lex, parse, program_to_sexpr};
use probrel_types::{check, hir, hir_print};

mod source_path;

use source_path::SourcePathError;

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
            input,
            fuel,
            seed,
            max_paths,
        } => with_native_source(&file, input.as_deref(), |name, src| {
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
    if let Err(error) = source_path::validate(path) {
        return report_source_path_error(error);
    }
    match std::fs::read_to_string(path) {
        Ok(src) => run(&path.display().to_string(), &src),
        Err(err) => {
            eprintln!("probrel: не удалось прочитать {}: {err}", path.display());
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn with_native_source(
    path: &Path,
    input: Option<&Path>,
    run: impl FnOnce(&str, &str) -> ExitCode,
) -> ExitCode {
    if let Err(error) = source_path::validate(path) {
        return report_source_path_error(error);
    }
    let src = match fs::read_to_string(path) {
        Ok(src) => src,
        Err(err) => {
            eprintln!("probrel: не удалось прочитать {}: {err}", path.display());
            return ExitCode::from(EXIT_USAGE);
        }
    };
    let Some(input) = input else {
        return run(&path.display().to_string(), &src);
    };
    match native_input_source(&src, input) {
        Ok(src) => run(&path.display().to_string(), &src),
        Err(message) => {
            eprintln!("probrel: Native input: {message}");
            ExitCode::from(EXIT_USAGE)
        }
    }
}

fn report_source_path_error(error: SourcePathError) -> ExitCode {
    match error {
        SourcePathError::LegacyKsr => eprintln!(
            "probrel: расширение `.ksr` принадлежит прежнему имени Kestrel; переименуйте файл в `.probrel`"
        ),
        SourcePathError::Unsupported => {
            eprintln!("probrel: исходный файл должен иметь расширение `.probrel`")
        }
    }
    ExitCode::from(EXIT_USAGE)
}

fn native_input_source(src: &str, input: &Path) -> Result<String, String> {
    let text = fs::read_to_string(input)
        .map_err(|e| format!("не удалось прочитать {}: {e}", input.display()))?;
    let value: serde_json::Value =
        serde_json::from_str(&text).map_err(|e| format!("некорректный JSON: {e}"))?;
    let marker = src
        .find("// native-input:")
        .ok_or("программа не содержит Native-маркера записи")?;
    let var = src[marker + "// native-input:".len()..]
        .lines()
        .next()
        .unwrap_or("")
        .trim();
    if var.is_empty() {
        return Err("пустое имя Native-маркера".into());
    }
    let start = src[..marker]
        .rfind("let ")
        .ok_or("Native-маркер должен стоять в let-записи")?;
    let header_end = src[start..]
        .find('{')
        .ok_or("повреждён Native-маркер записи")?
        + start;
    let header = &src[start..header_end];
    let prefix = header
        .strip_prefix("let ")
        .ok_or("повреждён Native-заголовок")?;
    let (name, ty) = prefix
        .split_once(" = ")
        .ok_or("ожидалось `let name = Record {`")?;
    if name.trim() != var {
        return Err(format!(
            "маркер `{var}` не совпадает с переменной `{}`",
            name.trim()
        ));
    }
    let end = src[header_end..]
        .find('}')
        .ok_or("повреждён Native-маркер записи")?
        + header_end
        + 1;
    let record_header = format!("record {} {{", ty.trim());
    let record_start = src
        .find(&record_header)
        .ok_or_else(|| format!("не найдено объявление записи `{}`", ty.trim()))?;
    let record_end = src[record_start..]
        .find('}')
        .ok_or("повреждено объявление записи")?
        + record_start;
    let body = &src[record_start + record_header.len()..record_end];
    let fields = body
        .split(',')
        .filter_map(|part| part.split_once(':'))
        .map(|(name, ty)| (name.trim().to_string(), ty.trim().to_string()))
        .filter(|(name, _)| !name.is_empty())
        .collect::<Vec<_>>();
    let object = value
        .as_object()
        .ok_or("корень JSON должен быть объектом")?;
    let mut rendered = Vec::new();
    for (name, ty) in &fields {
        let value = object
            .get(name)
            .ok_or_else(|| format!("отсутствует поле `{name}`"))?;
        rendered.push(format!("{name}: {}", native_value(value, ty, name)?));
    }
    if let Some(extra) = object
        .keys()
        .find(|key| !fields.iter().any(|(name, _)| name == *key))
    {
        return Err(format!("неизвестное поле `{extra}`"));
    }
    let literal = format!(
        "let {} = {} {{ {} }}",
        name.trim(),
        ty.trim(),
        rendered.join(", ")
    );
    let mut result = String::with_capacity(src.len());
    result.push_str(&src[..start]);
    result.push_str(&literal);
    result.push_str(&src[end..]);
    Ok(result)
}

fn native_value(value: &serde_json::Value, ty: &str, field: &str) -> Result<String, String> {
    match ty {
        "String" => value
            .as_str()
            .map(|x| format!("{x:?}"))
            .ok_or_else(|| format!("поле `{field}` должно быть строкой")),
        "Int" => value
            .as_i64()
            .map(|x| x.to_string())
            .ok_or_else(|| format!("поле `{field}` должно быть целым")),
        "Float" => value
            .as_f64()
            .map(float_literal)
            .ok_or_else(|| format!("поле `{field}` должно быть числом")),
        "Bool" => value
            .as_bool()
            .map(|x| x.to_string())
            .ok_or_else(|| format!("поле `{field}` должно быть логическим")),
        other => Err(format!(
            "тип Native-поля `{field}` не поддерживается: `{other}`"
        )),
    }
}

fn float_literal(value: f64) -> String {
    let text = value.to_string();
    if text.contains('.') || text.contains('e') || text.contains('E') {
        text
    } else {
        format!("{text}.0")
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
