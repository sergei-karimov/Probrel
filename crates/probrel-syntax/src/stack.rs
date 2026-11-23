/// Stack given to threads running the recursive compiler passes: comfortably
/// more than the AST depth bound (P0012) needs in a debug build, and more than
/// the ~2 MiB a test-harness thread gets by default.
const BIG_STACK_SIZE: usize = 16 * 1024 * 1024;

/// Runs `f` on a dedicated thread with a 16 MiB stack and returns its result.
///
/// Every recursive pass over the AST (parsing, type checking, and later
/// lowering) runs through here, so its stack budget never depends on the
/// caller's thread. A panic inside `f` is re-raised with its original payload.
pub fn with_big_stack<R: Send>(f: impl FnOnce() -> R + Send) -> R {
    std::thread::scope(|scope| {
        std::thread::Builder::new()
            .stack_size(BIG_STACK_SIZE)
            .spawn_scoped(scope, f)
            .expect("spawn big-stack thread")
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload))
    })
}
