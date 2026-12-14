//! Program and dump output as lines (spec § 4).

/// Splits `text` with `split_inclusive('\n')` and strips the `\n` of every element.
///
/// Text without a final `\n` keeps its last line; empty text gives no lines.
pub fn split_output(text: &str) -> Vec<String> {
    text.split_inclusive('\n')
        .map(|line| line.strip_suffix('\n').unwrap_or(line).to_owned())
        .collect()
}
