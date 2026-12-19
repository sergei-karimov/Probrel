//! The stack of a walk that keeps its own list of what is left to do.
//!
//! A value nests as deep as the program ran, so nothing that walks one may
//! recurse: the levels a recursive walk would keep in stack frames are kept
//! here, on the heap.

/// A stack whose newest entry lives inline.
///
/// Most values, and most patterns, have at most one level waiting at any
/// moment of a walk, so the walks on the machine's hot paths — comparing two
/// values, matching a pattern, destroying a temporary — never allocate. Deeper
/// nesting spills into the vector.
pub(crate) struct Stack<T> {
    top: Option<T>,
    /// Older than `top`, the newest last.
    below: Vec<T>,
}

impl<T> Stack<T> {
    pub(crate) fn new() -> Stack<T> {
        Stack {
            top: None,
            below: Vec::new(),
        }
    }

    pub(crate) fn push(&mut self, item: T) {
        if let Some(previous) = self.top.replace(item) {
            self.below.push(previous);
        }
    }

    pub(crate) fn pop(&mut self) -> Option<T> {
        // An empty `top` only means the newest entry was already taken: what is
        // in the vector is older than anything pushed since.
        self.top.take().or_else(|| self.below.pop())
    }
}

#[cfg(test)]
mod tests {
    use super::Stack;

    #[test]
    fn entries_come_back_newest_first_whatever_the_order_of_calls() {
        let mut stack = Stack::new();
        let mut model = Vec::new();
        // A fixed scramble of pushes and pops, checked against a vector.
        let mut state = 0x9E37_79B9_u32;
        for i in 0..10_000 {
            state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            if (state >> 16) % 5 < 3 {
                stack.push(i);
                model.push(i);
            } else {
                assert_eq!(stack.pop(), model.pop());
            }
        }
        while let Some(want) = model.pop() {
            assert_eq!(stack.pop(), Some(want));
        }
        assert_eq!(stack.pop(), None);
    }
}
