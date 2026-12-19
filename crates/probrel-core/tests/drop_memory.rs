//! The destructor of a Core tree needs little memory of its own. It is the
//! only test of this binary: the allocator below counts every allocation of
//! the process.

use std::alloc::{GlobalAlloc, Layout, System};
use std::sync::atomic::{AtomicUsize, Ordering};

use probrel_core::ir::{Atom, Comp, CompKind, Expr};
use probrel_syntax::Span;
use probrel_syntax::ast::Lit;

struct Counting;

static LIVE: AtomicUsize = AtomicUsize::new(0);
static PEAK: AtomicUsize = AtomicUsize::new(0);

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        let live = LIVE.fetch_add(layout.size(), Ordering::Relaxed) + layout.size();
        PEAK.fetch_max(live, Ordering::Relaxed);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        LIVE.fetch_sub(layout.size(), Ordering::Relaxed);
        unsafe { System.dealloc(ptr, layout) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

fn unit() -> Atom {
    Atom::Lit(Lit::Unit)
}

fn comp(kind: CompKind) -> Comp {
    Comp {
        kind,
        span: Span::default(),
    }
}

/// A block of `STATEMENTS` statements, each of which holds an expression of
/// its own beside the rest of the block: `let y = if c { f() } else { g() }`,
/// a lambda with a body, a loop with a body.
#[test]
fn destroying_a_long_block_does_not_queue_a_node_per_statement() {
    const STATEMENTS: usize = 100_000;
    let side = || Expr::Tail(comp(CompKind::Tuple(Vec::new())));
    let mut e = Expr::Ret(unit());
    for i in 0..STATEMENTS {
        e = match i % 3 {
            0 => Expr::Let {
                name: String::new(),
                comp: comp(CompKind::Nested(Box::new(side()))),
                body: Box::new(e),
            },
            1 => Expr::For {
                list: unit(),
                name: String::new(),
                body: Box::new(side()),
                rest: Box::new(e),
            },
            _ => Expr::If(unit(), Box::new(side()), Box::new(e)),
        };
    }
    let before = LIVE.load(Ordering::Relaxed);
    PEAK.store(before, Ordering::Relaxed);
    drop(e);
    let extra = PEAK.load(Ordering::Relaxed) - before;
    // Queuing the side expression of every statement would take about a
    // hundred bytes per statement: ten megabytes here.
    assert!(extra < 64 * 1024, "{extra} bytes on top of the tree");
}
