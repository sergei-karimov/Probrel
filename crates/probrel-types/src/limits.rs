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

/// The largest type the checker builds (P0208): the number of its nodes, each
/// counted as often as a walk from the root reaches it, so `(Int, Int)` is 3
/// and a type that holds another twice counts it twice. Every walk over a type
/// stops here, so none takes longer than this, however much of the type is
/// shared (issue #23).
///
/// Four times `MAX_SUBPATTERNS`, and room for a type at `MAX_TYPE_DEPTH`.
pub const MAX_TYPE_SIZE: usize = 16384;
