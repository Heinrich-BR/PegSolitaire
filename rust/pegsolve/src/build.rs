//! Forward layer enumeration and backward solution-count DP.
//!
//! Every move removes exactly one peg, so the state graph is strictly layered
//! by peg count and acyclic by construction. Positions are stored one per D4
//! orbit.

use crate::board::N_MOVES;
use crate::state::{apply, canonical, is_legal, Goal, Position};
use rayon::prelude::*;

pub struct Layers {
    pub root: Position,
    /// `keys[k]` holds the sorted, deduplicated canonical positions with `k` pegs.
    pub keys: Vec<Vec<Position>>,
}

/// Binary search a sorted key array and return the parallel value.
#[inline]
pub fn lookup<T: Copy>(keys: &[Position], vals: &[T], pos: Position) -> Option<T> {
    keys.binary_search(&pos).ok().map(|i| vals[i])
}

/// Forward pass: enumerate every canonical position reachable from `root`.
///
/// Expanding only the orbit representative is sound because
/// `children(t(s)) == t(children(s))`, so every member of an orbit produces the
/// same set of canonical children.
pub fn enumerate(root: Position, progress: &mut dyn FnMut(u32, usize)) -> Layers {
    let top = root.count_ones() as usize;
    let mut keys: Vec<Vec<Position>> = vec![Vec::new(); top + 1];
    keys[top] = vec![canonical(root)];
    progress(top as u32, 1);

    for pegs in (1..=top).rev() {
        if keys[pegs].is_empty() {
            continue;
        }
        let mut next: Vec<Position> = keys[pegs]
            .par_iter()
            .flat_map_iter(|&s| {
                (0..N_MOVES)
                    .filter(move |&mi| is_legal(s, mi))
                    .map(move |mi| canonical(apply(s, mi)))
            })
            .collect();
        next.par_sort_unstable();
        next.dedup();
        progress((pegs - 1) as u32, next.len());
        keys[pegs - 1] = next;
    }

    Layers { root, keys }
}

/// Backward pass: solution counts, computed upward from the one-peg layer.
pub fn count(layers: &Layers, goal: Goal, progress: &mut dyn FnMut(u32, usize)) -> Vec<Vec<u64>> {
    let n = layers.keys.len();
    let mut counts: Vec<Vec<u64>> = vec![Vec::new(); n];

    for pegs in 0..n {
        if layers.keys[pegs].is_empty() {
            continue;
        }
        if pegs <= 1 {
            counts[pegs] = layers.keys[pegs]
                .iter()
                .map(|&k| if goal.is_goal(k) { 1 } else { 0 })
                .collect();
            progress(pegs as u32, counts[pegs].len());
            continue;
        }

        let (below_keys, below_counts) = (&layers.keys[pegs - 1], &counts[pegs - 1]);
        let row: Vec<u64> = layers.keys[pegs]
            .par_iter()
            .map(|&s| {
                let mut acc: u64 = 0;
                for mi in 0..N_MOVES {
                    if !is_legal(s, mi) {
                        continue;
                    }
                    let child = canonical(apply(s, mi));
                    let c = lookup(below_keys, below_counts, child)
                        .expect("child missing from the layer below: enumeration is incomplete");
                    acc = acc
                        .checked_add(c)
                        .expect("solution count overflowed u64; widen the count type to u128");
                }
                acc
            })
            .collect();
        progress(pegs as u32, row.len());
        counts[pegs] = row;
    }

    counts
}

/// Backward pass: the number of complete playthroughs below each position.
///
/// A "game" is a maximal move sequence — played until no legal move remains,
/// won or not. Solutions are the subset that end on the goal, so
/// `count(s) <= count_games(s)` always, and their ratio is the chance of
/// winning if you keep playing at random.
///
/// Unlike solution counts this does not depend on the goal. It needs `u128`:
/// from the standard start there are 577,116,156,815,309,849,672 games, about
/// 31x more than `u64` can hold.
pub fn count_games(layers: &Layers, progress: &mut dyn FnMut(u32, usize)) -> Vec<Vec<u128>> {
    let n = layers.keys.len();
    let mut games: Vec<Vec<u128>> = vec![Vec::new(); n];

    for pegs in 0..n {
        if layers.keys[pegs].is_empty() {
            continue;
        }
        if pegs <= 1 {
            // A single peg has no moves: exactly one (zero-length) playthrough.
            games[pegs] = vec![1u128; layers.keys[pegs].len()];
            progress(pegs as u32, games[pegs].len());
            continue;
        }

        let (below_keys, below_games) = (&layers.keys[pegs - 1], &games[pegs - 1]);
        let row: Vec<u128> = layers.keys[pegs]
            .par_iter()
            .map(|&s| {
                let mut acc: u128 = 0;
                let mut movable = false;
                for mi in 0..N_MOVES {
                    if !is_legal(s, mi) {
                        continue;
                    }
                    movable = true;
                    let child = canonical(apply(s, mi));
                    let g = lookup(below_keys, below_games, child)
                        .expect("child missing from the layer below");
                    acc = acc.checked_add(g).expect("game count overflowed u128");
                }
                // A stuck position with pegs left is still one finished game.
                if movable {
                    acc
                } else {
                    1
                }
            })
            .collect();
        progress(pegs as u32, row.len());
        games[pegs] = row;
    }

    games
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{from_name, START};
    use crate::reference;
    use crate::state::{transform, N_SYM};
    use std::collections::HashSet;

    fn pos_of(names: &[&str]) -> Position {
        names.iter().fold(0u64, |a, n| a | (1u64 << from_name(n).unwrap()))
    }

    fn fixture() -> Position {
        pos_of(&["d2", "b3", "d3", "e3", "c4", "d4", "e4"])
    }

    fn noop(_: u32, _: usize) {}

    /// Expand each canonical representative into its full orbit.
    fn expand(keys: &[Position]) -> HashSet<Position> {
        let mut out = HashSet::new();
        for &k in keys {
            for t in 0..N_SYM {
                out.insert(transform(k, t));
            }
        }
        out
    }

    #[test]
    fn enumeration_matches_brute_force_for_the_first_plies() {
        // Ten plies takes the comparison down to 22 pegs (717,788 positions),
        // well past where a symmetry or dedup bug would first show up.
        let layers = enumerate(START, &mut noop);
        let refl = reference::reachable_layers(START, 10);
        for (d, expected) in refl.iter().enumerate() {
            let pegs = 32 - d;
            assert_eq!(
                &expand(&layers.keys[pegs]),
                expected,
                "layer with {} pegs disagrees with brute force",
                pegs
            );
        }
    }

    #[test]
    fn layers_are_sorted_deduplicated_and_canonical() {
        let layers = enumerate(fixture(), &mut noop);
        for (pegs, keys) in layers.keys.iter().enumerate() {
            assert!(keys.windows(2).all(|w| w[0] < w[1]), "layer {} not sorted/deduped", pegs);
            for &k in keys {
                assert_eq!(canonical(k), k, "layer {} holds a non-canonical key", pegs);
                assert_eq!(k.count_ones() as usize, pegs);
            }
        }
    }

    #[test]
    fn every_stored_count_matches_brute_force() {
        let root = fixture();
        let layers = enumerate(root, &mut noop);
        let counts = count(&layers, Goal::AnySinglePeg, &mut noop);
        let mut memo = reference::Memo::new();
        for pegs in 0..layers.keys.len() {
            for (i, &k) in layers.keys[pegs].iter().enumerate() {
                let expected = reference::count_solutions(k, Goal::AnySinglePeg, &mut memo);
                assert_eq!(counts[pegs][i], expected, "count wrong for {:#x}", k);
            }
        }
        let top = root.count_ones() as usize;
        let total = lookup(&layers.keys[top], &counts[top], canonical(root)).unwrap();
        assert!(total > 0, "fixture must be solvable");
    }

    #[test]
    fn counts_are_symmetry_invariant() {
        // The whole 8x memory saving rests on this. Check it directly.
        let layers = enumerate(fixture(), &mut noop);
        let mut memo = reference::Memo::new();
        for pegs in 0..layers.keys.len() {
            for &k in layers.keys[pegs].iter().take(40) {
                let base = reference::count_solutions(k, Goal::AnySinglePeg, &mut memo);
                for t in 0..N_SYM {
                    let got = reference::count_solutions(transform(k, t), Goal::AnySinglePeg, &mut memo);
                    assert_eq!(got, base, "count changed under transform {}", t);
                }
            }
        }
    }

    #[test]
    fn local_consistency_count_equals_sum_of_children() {
        let layers = enumerate(fixture(), &mut noop);
        let counts = count(&layers, Goal::AnySinglePeg, &mut noop);
        for pegs in 2..layers.keys.len() {
            for (i, &k) in layers.keys[pegs].iter().enumerate() {
                let moves = crate::state::legal_moves(k);
                if moves.is_empty() {
                    assert_eq!(counts[pegs][i], 0);
                    continue;
                }
                let sum: u64 = moves
                    .iter()
                    .map(|&mi| {
                        let ch = canonical(apply(k, mi));
                        lookup(&layers.keys[pegs - 1], &counts[pegs - 1], ch).unwrap()
                    })
                    .sum();
                assert_eq!(counts[pegs][i], sum);
            }
        }
    }

    #[test]
    fn every_stored_game_count_matches_brute_force() {
        let layers = enumerate(fixture(), &mut noop);
        let games = count_games(&layers, &mut noop);
        let mut memo = std::collections::HashMap::new();
        for pegs in 0..layers.keys.len() {
            for (i, &k) in layers.keys[pegs].iter().enumerate() {
                assert_eq!(games[pegs][i], reference::count_games(k, &mut memo), "{:#x}", k);
            }
        }
    }

    #[test]
    fn games_dominate_solutions_everywhere() {
        let layers = enumerate(fixture(), &mut noop);
        let counts = count(&layers, Goal::AnySinglePeg, &mut noop);
        let games = count_games(&layers, &mut noop);
        for pegs in 0..layers.keys.len() {
            for i in 0..layers.keys[pegs].len() {
                assert!(
                    games[pegs][i] >= counts[pegs][i] as u128,
                    "a solution is a game, so games must dominate"
                );
                assert!(games[pegs][i] > 0, "every position has at least one playthrough");
            }
        }
    }

    #[test]
    fn game_counts_are_symmetry_invariant() {
        let layers = enumerate(fixture(), &mut noop);
        let mut memo = std::collections::HashMap::new();
        for pegs in 0..layers.keys.len() {
            for &k in layers.keys[pegs].iter().take(40) {
                let base = reference::count_games(k, &mut memo);
                for t in 0..N_SYM {
                    assert_eq!(reference::count_games(transform(k, t), &mut memo), base);
                }
            }
        }
    }

    #[test]
    fn dead_end_root_yields_zero() {
        let root = pos_of(&["a3", "g5"]);
        let layers = enumerate(root, &mut noop);
        let counts = count(&layers, Goal::AnySinglePeg, &mut noop);
        assert_eq!(lookup(&layers.keys[2], &counts[2], canonical(root)), Some(0));
    }

    #[test]
    fn centre_only_goal_is_no_looser_than_any_peg() {
        let root = pos_of(&["d2", "d3"]);
        let layers = enumerate(root, &mut noop);
        let any = count(&layers, Goal::AnySinglePeg, &mut noop);
        let ctr = count(&layers, Goal::CentreOnly, &mut noop);
        let a = lookup(&layers.keys[2], &any[2], canonical(root)).unwrap();
        let c = lookup(&layers.keys[2], &ctr[2], canonical(root)).unwrap();
        assert_eq!(a, 2, "d2->d4 and d3->d1 both leave one peg");
        assert_eq!(c, 1, "only d2->d4 finishes on the centre");
        assert!(c <= a, "a stricter goal cannot have more solutions");
    }
}
