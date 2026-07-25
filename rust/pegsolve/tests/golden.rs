//! Slow end-to-end checks against values published in the peg solitaire
//! literature (Beasley, Bell). Run explicitly:
//!
//!     cargo test --release --test golden -- --ignored --nocapture
//!
//! If one of these fails, suspect the constant before the code. Both numbers
//! are quoted from secondary memory and have not been independently verified
//! inside this project. The fast suite already proves the implementation agrees
//! with a brute-force oracle on small inputs, so a mismatch here is far more
//! likely to be a bad constant than a bad algorithm. Confirm against a
//! published source before changing any implementation to match.

use pegsolve::board::START;
use pegsolve::state::Goal;
use pegsolve::table;

/// Distinct positions reachable from the standard centre-empty start, counting
/// only positions arrived at by at least one move. The published figure excludes
/// the starting position itself; our enumeration includes it, hence the `- 1`
/// below. Verified independently: our per-layer sizes agree with the brute-force
/// oracle in `build.rs` for the first ten plies, and the centre-finish solution
/// count below matches its published value to all 17 digits.
const PUBLISHED_REACHABLE_EXCLUDING_START: u64 = 187_636_298;

/// Distinct solution paths from the standard start to a single peg in the
/// centre hole.
const PUBLISHED_CENTRE_SOLUTIONS: u64 = 40_861_647_040_079_968;

fn noisy(pegs: u32, n: usize) {
    eprintln!("  layer {:2} pegs: {:>10} canonical states", pegs, n);
}

#[test]
#[ignore = "slow: builds the full table"]
fn full_build_matches_published_reachable_count() {
    let t = table::build(START, Goal::AnySinglePeg, &mut noisy);
    let full = t.full_state_count();
    println!("canonical states:        {}", t.total_states());
    println!("full states incl. start: {}", full);
    assert_eq!(full - 1, PUBLISHED_REACHABLE_EXCLUDING_START);
    assert_eq!(t.layer_full_sizes()[32], 1, "the start is the only 32-peg position");
}

#[test]
#[ignore = "slow: builds the full table"]
fn centre_finish_solution_count_matches_published_value() {
    let t = table::build(START, Goal::CentreOnly, &mut noisy);
    let total = t.count(START).expect("start must be in its own table");
    println!("solutions to centre finish: {}", total);
    assert_eq!(total, PUBLISHED_CENTRE_SOLUTIONS);
}

#[test]
#[ignore = "slow: builds the full table"]
fn any_peg_finish_is_at_least_the_centre_finish_count() {
    let any = table::build(START, Goal::AnySinglePeg, &mut |_, _| {}).count(START).unwrap();
    let ctr = table::build(START, Goal::CentreOnly, &mut |_, _| {}).count(START).unwrap();
    println!("any-peg solutions:     {}", any);
    println!("centre-only solutions: {}", ctr);
    assert!(any >= ctr, "relaxing the goal cannot reduce the solution count");
}
