//! Bounds of the type checker (issue #13). A program past one gets a
//! diagnostic instead of exhausting the stack, the memory or the time of
//! `check`. Changing either value changes the language.

/// The deepest type the checker builds (P0207): the number of type
/// constructors on its longest path, so `Int` is 0 and `List<Int>` is 1.
///
/// Syntax alone, at the parser's 1024 levels of nesting, gives a type about
/// 1030 deep; two such nestings put together stay under this bound.
pub const MAX_TYPE_DEPTH: usize = 2048;

/// The most sub-patterns of one pattern (P0404), counted over all its levels:
/// `(a, (b, c))` has four. The same bound applies to the columns the
/// exhaustiveness check of a `match` walks through at once.
pub const MAX_SUBPATTERNS: usize = 4096;
