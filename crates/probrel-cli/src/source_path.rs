use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourcePathError {
    LegacyKsr,
    Unsupported,
}

pub fn validate(path: &Path) -> Result<(), SourcePathError> {
    match path.extension().and_then(|extension| extension.to_str()) {
        Some("probrel") => Ok(()),
        Some("ksr") => Err(SourcePathError::LegacyKsr),
        _ => Err(SourcePathError::Unsupported),
    }
}
