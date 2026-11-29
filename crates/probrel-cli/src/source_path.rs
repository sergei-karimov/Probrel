use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourcePathError {
    LegacyKsr,
    Unsupported,
}

pub fn validate(path: &Path) -> Result<(), SourcePathError> {
    let raw = path.to_str().ok_or(SourcePathError::Unsupported)?;
    match (
        raw,
        path.extension().and_then(|extension| extension.to_str()),
    ) {
        (raw, Some("probrel")) if raw.ends_with(".probrel") => Ok(()),
        (raw, Some("ksr")) if raw.ends_with(concat!(".", "ksr")) => Err(SourcePathError::LegacyKsr),
        _ => Err(SourcePathError::Unsupported),
    }
}
