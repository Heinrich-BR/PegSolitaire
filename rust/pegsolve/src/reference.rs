//! Deliberately naive implementations used as a test oracle.
//!
//! No symmetry, no layering tricks, no parallelism. Correct by inspection.
//! Every correctness claim about the fast path is checked against this.

use crate::state::{apply, legal_moves, Goal, Position};
use std::collections::{HashMap, HashSet};

/// Memo keyed by position and goal id.
pub type Memo = HashMap<(Position, u32), u64>;

pub fn reachable_layers(root: Position, max_depth: usize) -> Vec<HashSet<Position>> {
    let mut layers = vec![HashSet::new()];
    layers[0].insert(root);
    for d in 0..max_depth {
        let mut next = HashSet::new();
        for &p in layers[d].iter() {
            for mi in legal_moves(p) {
                next.insert(apply(p, mi));
            }
        }
        if next.is_empty() {
            break;
        }
        layers.push(next);
    }
    layers
}

/// The memo is keyed by `(position, goal)`: counts differ per goal, so a
/// position-only key would silently return another goal's answer.
pub fn count_solutions(pos: Position, goal: Goal, memo: &mut Memo) -> u64 {
    let key = (pos, goal.id());
    if let Some(&v) = memo.get(&key) {
        return v;
    }
    let moves = legal_moves(pos);
    let v = if moves.is_empty() {
        if goal.is_goal(pos) {
            1
        } else {
            0
        }
    } else {
        moves
            .iter()
            .map(|&mi| count_solutions(apply(pos, mi), goal, memo))
            .sum()
    };
    memo.insert(key, v);
    v
}

/// Naive count of complete playthroughs: maximal move sequences from `pos`,
/// regardless of how they end.
pub fn count_games(pos: Position, memo: &mut HashMap<Position, u128>) -> u128 {
    if let Some(&v) = memo.get(&pos) {
        return v;
    }
    let moves = legal_moves(pos);
    let v = if moves.is_empty() {
        1
    } else {
        moves.iter().map(|&mi| count_games(apply(pos, mi), memo)).sum()
    };
    memo.insert(pos, v);
    v
}

/// Every maximal move sequence from `pos`, won or lost.
pub fn enumerate_games(pos: Position) -> Vec<Vec<usize>> {
    let moves = legal_moves(pos);
    if moves.is_empty() {
        return vec![vec![]];
    }
    let mut out = Vec::new();
    for mi in moves {
        for mut tail in enumerate_games(apply(pos, mi)) {
            let mut seq = vec![mi];
            seq.append(&mut tail);
            out.push(seq);
        }
    }
    out
}

pub fn enumerate_solutions(pos: Position, goal: Goal) -> Vec<Vec<usize>> {
    let moves = legal_moves(pos);
    if moves.is_empty() {
        return if goal.is_goal(pos) { vec![vec![]] } else { vec![] };
    }
    let mut out = Vec::new();
    for mi in moves {
        for mut tail in enumerate_solutions(apply(pos, mi), goal) {
            let mut seq = vec![mi];
            seq.append(&mut tail);
            out.push(seq);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::from_name;

    fn pos_of(names: &[&str]) -> Position {
        names.iter().fold(0u64, |a, n| a | (1u64 << from_name(n).unwrap()))
    }

    #[test]
    fn an_adjacent_pair_can_jump_either_way() {
        // {d2,d3} admits two jumps: d2 over d3 to d4, and d3 over d2 to d1.
        let p = pos_of(&["d2", "d3"]);
        let mut memo = Memo::new();
        assert_eq!(count_solutions(p, Goal::AnySinglePeg, &mut memo), 2);
        assert_eq!(enumerate_solutions(p, Goal::AnySinglePeg).len(), 2);
        // Only the d2->d4 jump finishes on the centre.
        assert_eq!(count_solutions(p, Goal::CentreOnly, &mut memo), 1);
    }

    #[test]
    fn a_single_peg_is_already_solved() {
        let mut memo = Memo::new();
        assert_eq!(count_solutions(pos_of(&["a3"]), Goal::AnySinglePeg, &mut memo), 1);
        assert_eq!(count_solutions(pos_of(&["a3"]), Goal::CentreOnly, &mut memo), 0);
        assert_eq!(count_solutions(pos_of(&["d4"]), Goal::CentreOnly, &mut memo), 1);
    }

    #[test]
    fn an_isolated_pair_is_a_dead_end() {
        let p = pos_of(&["a3", "g5"]);
        let mut memo = Memo::new();
        assert_eq!(count_solutions(p, Goal::AnySinglePeg, &mut memo), 0);
    }

    #[test]
    fn count_matches_enumeration_on_a_small_position() {
        let p = pos_of(&["d1", "d2", "d3", "d5", "d6", "c4", "e4"]);
        let mut memo = Memo::new();
        let counted = count_solutions(p, Goal::AnySinglePeg, &mut memo);
        let listed = enumerate_solutions(p, Goal::AnySinglePeg).len() as u64;
        assert_eq!(counted, listed);
    }

    #[test]
    fn enumerated_solutions_are_legal_and_end_with_one_peg() {
        let p = pos_of(&["d1", "d2", "d3", "d5", "d6", "c4", "e4"]);
        for seq in enumerate_solutions(p, Goal::AnySinglePeg) {
            let mut cur = p;
            for mi in seq {
                assert!(crate::state::is_legal(cur, mi));
                cur = apply(cur, mi);
            }
            assert_eq!(cur.count_ones(), 1);
        }
    }

    #[test]
    fn games_count_every_maximal_line_not_just_the_winning_ones() {
        let p = pos_of(&["d2", "b3", "d3", "e3", "c4", "d4", "e4"]);
        let mut gmemo = HashMap::new();
        let mut smemo = Memo::new();
        let games = count_games(p, &mut gmemo);
        let solutions = count_solutions(p, Goal::AnySinglePeg, &mut smemo);
        assert_eq!(games, enumerate_games(p).len() as u128);
        assert!(games > solutions as u128, "most lines should not win");
        // every solution is a game
        let all_games: std::collections::HashSet<Vec<usize>> =
            enumerate_games(p).into_iter().collect();
        for sol in enumerate_solutions(p, Goal::AnySinglePeg) {
            assert!(all_games.contains(&sol), "a solution must also be a game");
        }
    }

    #[test]
    fn a_stuck_position_is_one_game_and_zero_solutions() {
        let p = pos_of(&["a3", "g5"]);
        let mut gmemo = HashMap::new();
        let mut smemo = Memo::new();
        assert_eq!(count_games(p, &mut gmemo), 1);
        assert_eq!(count_solutions(p, Goal::AnySinglePeg, &mut smemo), 0);
    }

    #[test]
    fn layers_shrink_by_one_peg_each_step() {
        let layers = reachable_layers(crate::board::START, 4);
        assert_eq!(layers[0].len(), 1);
        for (d, layer) in layers.iter().enumerate() {
            for &p in layer.iter() {
                assert_eq!(p.count_ones() as usize, 32 - d);
            }
        }
        assert_eq!(layers[1].len(), 4, "four opening moves from the standard start");
    }
}

