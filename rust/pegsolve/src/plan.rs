//! Per-move solution counts and uniform sampling of solution paths.

use crate::board::MOVES;
use crate::state::{apply, is_legal, legal_moves, Position};
use crate::table::Table;
use rand::rngs::StdRng;
use rand::{Rng, SeedableRng};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MoveOption {
    pub index: usize,
    pub from: u8,
    pub over: u8,
    pub to: u8,
    pub count: u64,
    pub games: u128,
}

/// Every legal move from `pos`, annotated with how many solutions remain after
/// playing it. Sorted by count descending. Moves whose child is absent from the
/// table are reported with count 0.
pub fn move_options(table: &Table, pos: Position) -> Vec<MoveOption> {
    let mut out: Vec<MoveOption> = legal_moves(pos)
        .into_iter()
        .map(|mi| {
            let m = MOVES[mi];
            MoveOption {
                index: mi,
                from: m.from,
                over: m.over,
                to: m.to,
                count: table.count(apply(pos, mi)).unwrap_or(0),
                games: table.games(apply(pos, mi)).unwrap_or(0),
            }
        })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then(a.index.cmp(&b.index)));
    out
}

/// Draw a solution uniformly at random from all solution paths below `pos`.
///
/// The children's counts partition `[0, count(pos))` exactly, so picking a
/// uniform point in that range and descending into the containing interval
/// yields every complete path with equal probability.
pub fn sample_solution(table: &Table, pos: Position, seed: Option<u64>) -> Option<Vec<usize>> {
    let total = table.count(pos)?;
    if total == 0 {
        return None;
    }
    let mut rng = match seed {
        Some(s) => StdRng::seed_from_u64(s),
        None => StdRng::from_entropy(),
    };

    let mut cur = pos;
    let mut seq = Vec::with_capacity(cur.count_ones() as usize);

    while cur.count_ones() > 1 {
        let remaining = table.count(cur).expect("descendant must be in the table");
        debug_assert!(remaining > 0);
        let mut r = rng.gen_range(0..remaining);
        let mut chosen = None;
        for mi in 0..MOVES.len() {
            if !is_legal(cur, mi) {
                continue;
            }
            let c = table.count(apply(cur, mi)).unwrap_or(0);
            if r < c {
                chosen = Some(mi);
                break;
            }
            r -= c;
        }
        let mi = chosen.expect("child counts must sum to the parent count");
        seq.push(mi);
        cur = apply(cur, mi);
    }

    Some(seq)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::from_name;
    use crate::reference;
    use crate::state::Goal;
    use std::collections::HashMap;

    fn pos_of(names: &[&str]) -> Position {
        names.iter().fold(0u64, |a, n| a | (1u64 << from_name(n).unwrap()))
    }

    fn fixture() -> Position {
        pos_of(&["d2", "b3", "d3", "e3", "c4", "d4", "e4"])
    }

    fn small_table() -> Table {
        crate::table::build(fixture(), Goal::AnySinglePeg, &mut |_, _| {})
    }

    #[test]
    fn move_options_cover_every_legal_move_and_sum_to_the_total() {
        let t = small_table();
        let opts = move_options(&t, fixture());
        assert_eq!(opts.len(), legal_moves(fixture()).len());
        let sum: u64 = opts.iter().map(|o| o.count).sum();
        assert_eq!(sum, t.count(fixture()).unwrap());
    }

    #[test]
    fn move_options_are_sorted_by_count_descending() {
        let t = small_table();
        let opts = move_options(&t, fixture());
        assert!(opts.windows(2).all(|w| w[0].count >= w[1].count));
    }

    #[test]
    fn move_option_games_sum_to_the_parent_game_count() {
        let t = small_table();
        let opts = move_options(&t, fixture());
        let sum: u128 = opts.iter().map(|o| o.games).sum();
        assert_eq!(sum, t.games(fixture()).unwrap());
        assert!(opts.iter().all(|o| o.games >= o.count as u128));
    }

    #[test]
    fn sampled_solutions_are_legal_and_reach_one_peg() {
        let t = small_table();
        let root = fixture();
        for seed in 0..200u64 {
            let seq = sample_solution(&t, root, Some(seed)).expect("fixture is solvable");
            let mut cur = root;
            for &mi in &seq {
                assert!(is_legal(cur, mi), "illegal move in sampled line");
                cur = apply(cur, mi);
            }
            assert_eq!(cur.count_ones(), 1);
            assert_eq!(seq.len(), root.count_ones() as usize - 1);
        }
    }

    #[test]
    fn sampling_is_deterministic_for_a_fixed_seed() {
        let t = small_table();
        assert_eq!(
            sample_solution(&t, fixture(), Some(42)),
            sample_solution(&t, fixture(), Some(42))
        );
    }

    #[test]
    fn unreachable_positions_sample_to_none() {
        let t = small_table();
        assert_eq!(sample_solution(&t, pos_of(&["a3", "b3", "c3", "g5"]), Some(1)), None);
    }

    #[test]
    fn sampling_is_uniform_over_all_solution_paths() {
        // Enumerate every solution by brute force, sample many times, and check
        // the empirical distribution with a chi-square statistic.
        let t = small_table();
        let root = fixture();
        let all = reference::enumerate_solutions(root, Goal::AnySinglePeg);
        let k = all.len();
        assert!((5..=2000).contains(&k), "fixture needs a workable solution count, got {}", k);

        let index: HashMap<Vec<usize>, usize> =
            all.iter().cloned().enumerate().map(|(i, s)| (s, i)).collect();

        let n = 500 * k;
        let mut hits = vec![0u64; k];
        for seed in 0..n as u64 {
            let seq = sample_solution(&t, root, Some(seed)).unwrap();
            hits[index[&seq]] += 1;
        }

        let expected = n as f64 / k as f64;
        let chi2: f64 = hits
            .iter()
            .map(|&h| {
                let d = h as f64 - expected;
                d * d / expected
            })
            .sum();
        let bound = 3.0 * (k as f64 - 1.0) + 40.0;
        assert!(chi2 < bound, "distribution looks non-uniform: chi2={} bound={}", chi2, bound);
        assert!(hits.iter().all(|&h| h > 0), "every solution must be reachable by sampling");
    }
}
