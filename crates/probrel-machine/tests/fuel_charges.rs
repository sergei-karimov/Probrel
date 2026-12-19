//! One machine step may not do work or allocate memory in proportion to a size
//! the program chose, unless that size was paid for in fuel first (issue #15).
//!
//! `range`, `concat`, printing and comparing a value used to cost one unit
//! whatever their size: `range(0, 9e18)` panicked, a string doubled 45 times
//! and a tree of shared halves printed or compared hung the process.

mod common;

use std::alloc::{GlobalAlloc, Layout, System};
use std::cell::Cell;
use std::time::{Duration, Instant};

use common::{FUEL, run_with_fuel};
use probrel_machine::WORK_PER_STEP;
use probrel_machine::codes;

/// Counts the bytes this thread holds, and the most it held, so tests running
/// in parallel do not see each other.
struct Counting;

thread_local! {
    // Signed: a thread may free what another one allocated.
    static HELD: Cell<isize> = const { Cell::new(0) };
    static PEAK: Cell<isize> = const { Cell::new(0) };
}

fn note(delta: isize) {
    // `try_with`: the allocator also runs while thread-locals are torn down.
    let _ = HELD.try_with(|held| {
        let now = held.get() + delta;
        held.set(now);
        let _ = PEAK.try_with(|peak| peak.set(peak.get().max(now)));
    });
}

unsafe impl GlobalAlloc for Counting {
    unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
        note(layout.size() as isize);
        unsafe { System.alloc(layout) }
    }

    unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
        note(-(layout.size() as isize));
        unsafe { System.dealloc(ptr, layout) }
    }

    unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, new_size: usize) -> *mut u8 {
        note(new_size as isize - layout.size() as isize);
        unsafe { System.realloc(ptr, layout, new_size) }
    }
}

#[global_allocator]
static ALLOCATOR: Counting = Counting;

/// The most this thread held above what it held before `f`.
fn peak_during<R>(f: impl FnOnce() -> R) -> (R, isize) {
    let base = HELD.with(Cell::get);
    PEAK.with(|peak| peak.set(base));
    let r = f();
    (r, PEAK.with(Cell::get) - base)
}

/// A tenth of the default fuel: a debug build spends a while on each unit of
/// the work below, and the bounds scale with the fuel anyway.
const LIMIT: u64 = FUEL / 10;

/// Runs `src` with `LIMIT` and expects it to stop with P0504 fast and without
/// holding much memory.
fn runs_out_of_fuel_cheaply(src: &str) {
    let started = Instant::now();
    let ((out, error), peak) = peak_during(|| run_with_fuel(src, LIMIT));
    let code = error.map(|e| e.code);
    assert_eq!(code, Some(codes::OUT_OF_FUEL), "output: {out}");
    // A debug build compiles the program inside this time too.
    assert!(
        started.elapsed() < Duration::from_secs(3),
        "{:?}",
        started.elapsed()
    );
    // What a step may build is bounded by the fuel: a string of up to one byte
    // per unit, held twice while it is doubled.
    assert!(peak < 2 * LIMIT as isize, "held {peak} bytes");
}

/// The least fuel `src` finishes with: the fuel it uses.
fn fuel_used(src: &str) -> u64 {
    let (mut low, mut high) = (0, FUEL);
    assert_eq!(run_with_fuel(src, high).1.map(|e| e.code), None);
    while high - low > 1 {
        let mid = low + (high - low) / 2;
        match run_with_fuel(src, mid).1 {
            None => high = mid,
            Some(e) => {
                assert_eq!(e.code, codes::OUT_OF_FUEL);
                low = mid;
            }
        }
    }
    high
}

#[test]
fn a_huge_range_runs_out_of_fuel_before_it_allocates() {
    runs_out_of_fuel_cheaply("print(len(range(0, 9000000000000000000)))\n");
    runs_out_of_fuel_cheaply("print(len(range(-9223372036854775807 - 1, 9223372036854775807)))\n");
    runs_out_of_fuel_cheaply("print(len(range(0, 1000000000)))\n");
}

#[test]
fn a_range_costs_one_unit_per_element() {
    let used = |n: i64| fuel_used(&format!("let xs = range(5, 5 + {n})\n"));
    // The step's own unit covers the first `WORK_PER_STEP` elements.
    assert_eq!(used(1000) - used(0), 1000 - WORK_PER_STEP);
    assert_eq!(used(WORK_PER_STEP as i64), used(0));
    assert_eq!(used(WORK_PER_STEP as i64 + 1) - used(0), 1);
    // An empty or a backward range is free beyond its step.
    assert_eq!(
        fuel_used("let xs = range(9, 3)\n"),
        fuel_used("let xs = range(3, 3)\n")
    );
}

#[test]
fn a_range_of_exactly_the_remaining_fuel_fits() {
    let base = fuel_used("let xs = range(0, 0)\n");
    let fits = format!("let xs = range(0, {})\nprint(len(xs))\n", 1000);
    let used = fuel_used(&fits);
    assert_eq!(run_with_fuel(&fits, used).0, "1000\n");
    assert!(used >= base + 1000 - WORK_PER_STEP);
    assert_eq!(
        run_with_fuel(&fits, used - 1).1.map(|e| e.code),
        Some(codes::OUT_OF_FUEL)
    );
}

#[test]
fn a_doubling_string_runs_out_of_fuel() {
    runs_out_of_fuel_cheaply(
        "fn dbl(n: Int, s: String) -> String { if n == 0 { s } else { dbl(n - 1, concat(s, s)) } }\n\
         let s = dbl(45, \"x\")\n\
         print(1)\n",
    );
}

#[test]
fn concat_costs_one_unit_per_byte_of_its_result() {
    let used = |n: usize| {
        fuel_used(&format!(
            "let s = concat(\"{}\", \"{}\")\n",
            "a".repeat(n),
            "б".repeat(n)
        ))
    };
    // `б` takes two bytes.
    assert_eq!(used(100) - used(0), 300 - WORK_PER_STEP);
}

const TREE: &str = "\
enum T { L, N(T, T) }
fn dbl(n: Int, t: T) -> T { if n == 0 { t } else { dbl(n - 1, N(t, t)) } }
";

#[test]
fn printing_a_tree_of_shared_halves_runs_out_of_fuel() {
    runs_out_of_fuel_cheaply(&format!("{TREE}print(dbl(40, L))\n"));
    runs_out_of_fuel_cheaply(&format!("{TREE}let s = to_string(dbl(40, L))\nprint(1)\n"));
}

#[test]
fn comparing_trees_of_shared_halves_runs_out_of_fuel() {
    runs_out_of_fuel_cheaply(&format!("{TREE}print(dbl(40, L) == dbl(40, L))\n"));
    runs_out_of_fuel_cheaply(&format!("{TREE}print(dbl(40, L) != dbl(40, L))\n"));
    runs_out_of_fuel_cheaply(&format!(
        "{TREE}print(contains([L, dbl(40, L)], dbl(40, L)))\n"
    ));
    runs_out_of_fuel_cheaply(&format!(
        "{TREE}print(index_of([dbl(40, L)], dbl(40, L)))\n"
    ));
}

/// The size a print or a comparison pays for: one unit per node of the value,
/// plus one per byte of every string in it.
#[test]
fn printing_and_comparing_cost_one_unit_per_node() {
    // `dbl(k, L)` has 2^(k+1) - 1 nodes.
    let nodes = (1 << 11) - 1;
    let printed = fuel_used(&format!("{TREE}let t = dbl(10, L)\nlet s = to_string(t)\n"));
    let trivial = fuel_used(&format!("{TREE}let t = dbl(10, L)\nlet s = to_string(L)\n"));
    // `to_string(L)` is one node, within what the step covers.
    assert_eq!(printed - trivial, nodes - WORK_PER_STEP);
    let compared = fuel_used(&format!("{TREE}let t = dbl(10, L)\nlet b = t == t\n"));
    let trivial = fuel_used(&format!("{TREE}let t = dbl(10, L)\nlet b = L == L\n"));
    assert_eq!(compared - trivial, 2 * nodes - WORK_PER_STEP);
    let text = |s: &str| fuel_used(&format!("let s = to_string((\"{s}\", 1))\n"));
    let long = "ж".repeat(100);
    // A tuple, a string and an int: three nodes, plus the bytes.
    assert_eq!(text(&long) - text(""), 3 + 200 - WORK_PER_STEP);
    assert_eq!(text("абв"), text(""));
}

/// Equality first checks that both values can be compared at all, which looks
/// at the whole of each (P0503 must not depend on where they differ), so both
/// sides are paid for even when they differ at once.
#[test]
fn comparing_with_a_huge_value_pays_for_all_of_it() {
    runs_out_of_fuel_cheaply(&format!("{TREE}let big = dbl(40, L)\nprint(big == L)\n"));
    runs_out_of_fuel_cheaply(&format!(
        "{TREE}let big = dbl(40, L)\nprint(contains([L], big))\n"
    ));
}
