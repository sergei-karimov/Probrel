//! Addresses of random choices (plan-3 spec § 6).
//!
//! A path element is a model-call site with the number of the entry into it;
//! the last element of a choice address is the site of the `sample`/`observe`/
//! `infer` itself with the number of the access to it on the current level.
//! Copying an address is two `Rc` clones, which is what lets the inference
//! driver of plan 4 copy machine state.

use std::fmt;
use std::hash::{Hash, Hasher};

use kestrel_core::ir::SiteId;

use crate::list::List;

/// One step of the path: a site and how many times it had been reached before.
pub type Step = (SiteId, u32);

#[derive(Clone, Default)]
pub struct Addr {
    /// The path, innermost element first.
    path: List<Step>,
    /// Per-site counters of the current level, in no particular order.
    counters: List<Step>,
    /// Incremental hash of the path. A **filter only**: equality compares the
    /// path itself, so a collision costs a comparison and breaks nothing.
    hash: u128,
}

/// 128-bit FNV-1a.
const OFFSET: u128 = 0x6c62272e07bb014262b821756295c58d;
const PRIME: u128 = 0x0000000001000000000000000000013b;

fn mix(hash: u128, step: Step) -> u128 {
    let mut h = if hash == 0 { OFFSET } else { hash };
    for byte in step.0.to_le_bytes().iter().chain(&step.1.to_le_bytes()) {
        h = (h ^ u128::from(*byte)).wrapping_mul(PRIME);
    }
    h
}

impl Addr {
    /// The address of the top level, before any model is entered.
    pub fn root() -> Addr {
        Addr::default()
    }

    /// The path from the outermost element to the innermost.
    pub fn path(&self) -> Vec<Step> {
        let mut path: Vec<Step> = self.path.iter().copied().collect();
        path.reverse();
        path
    }

    pub fn depth(&self) -> usize {
        self.path.len()
    }

    /// A key for hash tables: equal paths give equal hashes, but two different
    /// paths may collide, so a hit must be confirmed with `==`.
    pub fn hash_key(&self) -> u128 {
        self.hash
    }

    /// Takes the number of this access to `site` and advances the counter.
    fn bump(&mut self, site: SiteId) -> u32 {
        let mut counters: Vec<Step> = self.counters.iter().copied().collect();
        match counters.iter_mut().find(|c| c.0 == site) {
            Some(counter) => {
                let n = counter.1;
                counter.1 += 1;
                self.counters = counters.into_iter().collect();
                n
            }
            None => {
                self.counters = self.counters.push((site, 1));
                0
            }
        }
    }

    /// Entering a model at `site`: the callee's address (a new level) and this
    /// address with the counter advanced, which `PopModelK` restores.
    pub fn enter(&self, site: SiteId) -> (Addr, Addr) {
        let mut caller = self.clone();
        let n = caller.bump(site);
        let callee = Addr {
            path: caller.path.push((site, n)),
            counters: List::new(),
            hash: mix(caller.hash, (site, n)),
        };
        (callee, caller)
    }

    /// A `sample`/`observe`/`infer` at `site`: the address of the choice and
    /// this address with the counter advanced.
    pub fn choice(&self, site: SiteId) -> (Addr, Addr) {
        let (choice, next) = self.enter(site);
        (choice, next)
    }
}

/// Equality is structural over the path; counters and hash are state, not
/// identity.
impl PartialEq for Addr {
    fn eq(&self, other: &Addr) -> bool {
        if self.hash != other.hash {
            return false;
        }
        let mut a = self.path.iter();
        let mut b = other.path.iter();
        loop {
            match (a.next(), b.next()) {
                (None, None) => return true,
                (Some(x), Some(y)) if x == y => continue,
                _ => return false,
            }
        }
    }
}

impl Eq for Addr {}

impl Hash for Addr {
    fn hash<H: Hasher>(&self, state: &mut H) {
        self.hash.hash(state);
    }
}

/// `site1#0/site4#2`, outermost element first.
impl fmt::Display for Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let path = self.path();
        for (i, (site, n)) in path.iter().enumerate() {
            if i > 0 {
                f.write_str("/")?;
            }
            write!(f, "site{site}#{n}")?;
        }
        if path.is_empty() {
            f.write_str("<корень>")?;
        }
        Ok(())
    }
}

impl fmt::Debug for Addr {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{self}")
    }
}

#[cfg(test)]
mod tests {
    use super::Addr;

    #[test]
    fn counters_advance_per_site() {
        let root = Addr::root();
        let (first, root) = root.choice(7);
        let (second, root) = root.choice(7);
        let (other, _) = root.choice(9);
        assert_eq!(first.to_string(), "site7#0");
        assert_eq!(second.to_string(), "site7#1");
        assert_eq!(other.to_string(), "site9#0");
        assert_eq!(first.depth(), 1);
    }

    #[test]
    fn a_level_starts_with_fresh_counters() {
        let (inner, caller) = Addr::root().enter(3);
        let (choice, _) = inner.choice(3);
        assert_eq!(choice.to_string(), "site3#0/site3#0");
        // The caller's counter for the same site has advanced.
        let (again, _) = caller.enter(3);
        assert_eq!(again.to_string(), "site3#1");
        assert_eq!(Addr::root().to_string(), "<корень>");
    }

    /// A copy of an address keeps its own counters.
    #[test]
    fn copies_do_not_share_counters() {
        let (_, base) = Addr::root().choice(1);
        let copy = base.clone();
        let (a, _) = base.choice(1);
        let (b, _) = copy.choice(1);
        assert_eq!(a.to_string(), "site1#1");
        assert_eq!(b.to_string(), "site1#1");
        let (c, _) = a.choice(5);
        assert_eq!(c.to_string(), "site1#1/site5#0");
    }

    /// Equality is the path, not the counters and not the hash alone.
    #[test]
    fn equality_compares_the_path() {
        let (a, rest) = Addr::root().choice(4);
        let (b, _) = rest.choice(4);
        let (a_again, _) = Addr::root().choice(4);
        assert_eq!(a, a_again);
        assert_eq!(a.hash_key(), a_again.hash_key());
        assert_ne!(a, b);
        assert_ne!(a.hash_key(), b.hash_key());
        // The same path reached with different counter state is still equal.
        let (deep, _) = a.clone().enter(9);
        let (deep_again, _) = a_again.enter(9);
        assert_eq!(deep, deep_again);
        assert_eq!(deep.path(), vec![(4, 0), (9, 0)]);
        assert_ne!(deep, a);
    }
}
