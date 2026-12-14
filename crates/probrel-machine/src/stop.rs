//! An external stop for a run: the host asks the machine to end, with a code and
//! a message of the host's choosing. The machine knows no host codes; it only
//! carries the ones it is given.

use std::cell::OnceCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

/// Why a run should end early. One `Stop` serves one run; it is not `Sync`.
#[derive(Default)]
pub struct Stop {
    requested: OnceCell<(&'static str, String)>,
    cancel: Option<(Arc<AtomicBool>, &'static str, &'static str)>,
}

impl Stop {
    /// A stop nobody has asked for.
    pub fn new() -> Stop {
        Stop::default()
    }

    /// A stop that also fires once `flag` is set, reporting `code` and `message`.
    pub fn with_cancel(flag: Arc<AtomicBool>, code: &'static str, message: &'static str) -> Stop {
        Stop {
            requested: OnceCell::new(),
            cancel: Some((flag, code, message)),
        }
    }

    /// Asks the run to end. The first request wins; later ones are ignored.
    pub fn request(&self, code: &'static str, message: impl Into<String>) {
        let _ = self.requested.set((code, message.into()));
    }

    /// The reason to stop, if any: a request first, then a set cancel flag.
    pub fn reason(&self) -> Option<(&'static str, String)> {
        if let Some(r) = self.requested.get() {
            return Some(r.clone());
        }
        match &self.cancel {
            Some((flag, code, message)) if flag.load(Ordering::Relaxed) => {
                Some((code, (*message).to_string()))
            }
            _ => None,
        }
    }
}
