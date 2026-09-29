//! The macro every error code is declared through (plan-6 spec § 3.1).
//!
//! A code is a `pub const &str`, and a bare constant cannot be enumerated: adding
//! one creates no new variant, so no `match` can be made to fail until someone
//! remembers it. The macro closes that by generating the constant **and** the
//! registry entry from one line, so the two cannot drift apart.
//!
//! What the macro cannot do is notice a code declared around it. That hole is
//! covered by a test which reads the sources and compares what it finds with the
//! registries — the one check in the conformance frame that rests on a convention
//! rather than on the types, and it says so where it lives.

/// Declares error codes and the registry that lists them.
///
/// ```ignore
/// codes! {
///     /// `Enumerate` met a `sample` without a finite support.
///     NO_SUPPORT = "K0507";
/// }
/// ```
///
/// generates `pub const NO_SUPPORT: &str = "K0507";` and adds the pair
/// `("K0507", "NO_SUPPORT")` to this module's `ALL`.
#[macro_export]
macro_rules! codes {
    (
        $(
            $(#[$meta:meta])*
            $name:ident = $code:literal;
        )*
    ) => {
        $(
            $(#[$meta])*
            pub const $name: &str = $code;
        )*

        /// Every code this module declares, with the name it is declared under.
        ///
        /// The conformance matrix walks this list and requires a witness program for
        /// each entry, so a code with no way to produce it is a visible gap rather
        /// than a forgotten one.
        pub const ALL: &[(&str, &str)] = &[
            $(($code, stringify!($name)),)*
        ];
    };
}
