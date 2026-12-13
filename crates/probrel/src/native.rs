//! Native input (spec § 5): the `// native-input: <var>` marker of a `let` record
//! literal is replaced by a literal built from a JSON object. The rewritten text is
//! only ever compiled; every diagnostic is mapped back to the user's text.

use crate::diagnostic::{Diagnostic, Span};
use crate::host_codes;

/// The most bytes of serialized input.
pub const MAX_INPUT_BYTES: usize = 4 * 1024 * 1024;

const MARKER: &str = "// native-input:";

/// One replaced region: `[start, old_end)` of the user's text became
/// `[start, new_end)` of the rewritten text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SpanMap {
    pub start: usize,
    pub old_end: usize,
    pub new_end: usize,
}

impl SpanMap {
    /// Maps a byte offset of the rewritten text to the user's text.
    pub fn map(&self, byte: usize) -> usize {
        if byte < self.start {
            byte
        } else if byte >= self.new_end {
            byte - self.new_end + self.old_end
        } else {
            self.start + (byte - self.start).min(self.old_end - self.start)
        }
    }

    fn map_span(&self, span: &mut Span) {
        span.start_byte = self.map(span.start_byte);
        span.end_byte = self.map(span.end_byte);
    }

    /// Maps the primary span and every label of `d`.
    pub fn map_diagnostic(&self, d: &mut Diagnostic) {
        if let Some(span) = d.primary.span.as_mut() {
            self.map_span(span);
        }
        for label in &mut d.labels {
            self.map_span(&mut label.span);
        }
    }
}

type NativeError = (&'static str, String);

fn marker_error(message: impl Into<String>) -> NativeError {
    (host_codes::INPUT_MARKER, message.into())
}

/// Serializes `input` canonically (the text that is hashed) and enforces the size limit.
pub fn serialize_input(input: &serde_json::Value) -> Result<String, NativeError> {
    let serialized = serde_json::to_string(input).map_err(|e| {
        (
            host_codes::INPUT_INVALID_JSON,
            format!("некорректный JSON: {e}"),
        )
    })?;
    if serialized.len() > MAX_INPUT_BYTES {
        return Err((
            host_codes::INPUT_TOO_LARGE,
            format!(
                "input is {} bytes, the limit is {MAX_INPUT_BYTES}",
                serialized.len()
            ),
        ));
    }
    Ok(serialized)
}

/// Replaces the marked record literal of `src` by one built from `input`.
pub fn apply(src: &str, input: &serde_json::Value) -> Result<(String, SpanMap), NativeError> {
    let marker = src
        .find(MARKER)
        .ok_or_else(|| marker_error("программа не содержит Native-маркера записи"))?;
    let var = src[marker + MARKER.len()..]
        .lines()
        .next()
        .unwrap_or("")
        .trim();
    if var.is_empty() {
        return Err(marker_error("пустое имя Native-маркера"));
    }
    let start = src[..marker]
        .rfind("let ")
        .ok_or_else(|| marker_error("Native-маркер должен стоять в let-записи"))?;
    let header_end = src[start..]
        .find('{')
        .ok_or_else(|| marker_error("повреждён Native-маркер записи"))?
        + start;
    let header = &src[start..header_end];
    let prefix = header
        .strip_prefix("let ")
        .ok_or_else(|| marker_error("повреждён Native-заголовок"))?;
    let (name, ty) = prefix
        .split_once(" = ")
        .ok_or_else(|| marker_error("ожидалось `let name = Record {`"))?;
    if name.trim() != var {
        return Err(marker_error(format!(
            "маркер `{var}` не совпадает с переменной `{}`",
            name.trim()
        )));
    }
    let end = src[header_end..]
        .find('}')
        .ok_or_else(|| marker_error("повреждён Native-маркер записи"))?
        + header_end
        + 1;
    let record_header = format!("record {} {{", ty.trim());
    let record_start = src
        .find(&record_header)
        .ok_or_else(|| marker_error(format!("не найдено объявление записи `{}`", ty.trim())))?;
    let record_end = src[record_start..]
        .find('}')
        .ok_or_else(|| marker_error("повреждено объявление записи"))?
        + record_start;
    let body = &src[record_start + record_header.len()..record_end];
    let fields = body
        .split(',')
        .filter_map(|part| part.split_once(':'))
        .map(|(name, ty)| (name.trim().to_string(), ty.trim().to_string()))
        .filter(|(name, _)| !name.is_empty())
        .collect::<Vec<_>>();
    let object = input.as_object().ok_or((
        host_codes::INPUT_NOT_OBJECT,
        "корень JSON должен быть объектом".to_owned(),
    ))?;
    let mut rendered = Vec::new();
    for (name, ty) in &fields {
        let value = object.get(name).ok_or_else(|| {
            (
                host_codes::INPUT_MISSING_FIELD,
                format!("отсутствует поле `{name}`"),
            )
        })?;
        rendered.push(format!("{name}: {}", native_value(value, ty, name)?));
    }
    if let Some(extra) = object
        .keys()
        .find(|key| !fields.iter().any(|(name, _)| name == *key))
    {
        return Err((
            host_codes::INPUT_EXTRA_FIELD,
            format!("неизвестное поле `{extra}`"),
        ));
    }
    let literal = format!(
        "let {} = {} {{ {} }}",
        name.trim(),
        ty.trim(),
        rendered.join(", ")
    );
    let mut result = String::with_capacity(src.len() + literal.len());
    result.push_str(&src[..start]);
    result.push_str(&literal);
    result.push_str(&src[end..]);
    let map = SpanMap {
        start,
        old_end: end,
        new_end: start + literal.len(),
    };
    Ok((result, map))
}

fn wrong_type(message: String) -> NativeError {
    (host_codes::INPUT_WRONG_TYPE, message)
}

fn native_value(value: &serde_json::Value, ty: &str, field: &str) -> Result<String, NativeError> {
    match ty {
        "String" => value
            .as_str()
            .map(string_literal)
            .ok_or_else(|| wrong_type(format!("поле `{field}` должно быть строкой"))),
        "Int" => int_literal(value, field),
        "Float" => value
            .as_f64()
            .map(float_literal)
            .ok_or_else(|| wrong_type(format!("поле `{field}` должно быть числом"))),
        "Bool" => value
            .as_bool()
            .map(|x| x.to_string())
            .ok_or_else(|| wrong_type(format!("поле `{field}` должно быть логическим"))),
        other => Err(wrong_type(format!(
            "тип Native-поля `{field}` не поддерживается: `{other}`"
        ))),
    }
}

/// A string literal with only the escapes the lexer knows; everything else is raw.
fn string_literal(text: &str) -> String {
    let mut out = String::with_capacity(text.len() + 2);
    out.push('"');
    for c in text.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\t' => out.push_str("\\t"),
            other => out.push(other),
        }
    }
    out.push('"');
    out
}

fn int_literal(value: &serde_json::Value, field: &str) -> Result<String, NativeError> {
    let out_of_range = || {
        (
            host_codes::INPUT_UNREPRESENTABLE,
            format!("поле `{field}` вне диапазона Int"),
        )
    };
    if let Some(x) = value.as_i64() {
        return Ok(x.to_string());
    }
    if value.as_u64().is_some() {
        return Err(out_of_range());
    }
    match value.as_f64() {
        Some(f) if f.is_finite() && f.fract() == 0.0 => {
            // 2^63 is exactly representable; i64 covers [-2^63, 2^63).
            if (-9_223_372_036_854_775_808.0..9_223_372_036_854_775_808.0).contains(&f) {
                Ok((f as i64).to_string())
            } else {
                Err(out_of_range())
            }
        }
        _ => Err(wrong_type(format!("поле `{field}` должно быть целым"))),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn span_map_maps_around_the_replacement() {
        let m = SpanMap {
            start: 10,
            old_end: 30,
            new_end: 15,
        };
        assert_eq!(m.map(4), 4);
        assert_eq!(m.map(12), 12);
        assert_eq!(m.map(15), 30);
        assert_eq!(m.map(20), 35);
        let m = SpanMap {
            start: 10,
            old_end: 14,
            new_end: 20,
        };
        assert_eq!(m.map(18), 14);
        assert_eq!(m.map(20), 14);
    }
}
