//! Position operations over `u64` bitmasks, plus the 8-element D4 symmetry
//! group and the canonical-form reduction that shrinks the table ~8x.

use crate::board::*;
use std::sync::LazyLock;

pub type Position = u64;

pub const N_SYM: usize = 8;

#[inline]
pub fn is_legal(pos: Position, mi: usize) -> bool {
    (pos & FROM_OVER[mi]) == FROM_OVER[mi] && (pos & TO_BIT[mi]) == 0
}

#[inline]
pub fn apply(pos: Position, mi: usize) -> Position {
    pos ^ XOR[mi]
}

pub fn legal_moves(pos: Position) -> Vec<usize> {
    (0..N_MOVES).filter(|&mi| is_legal(pos, mi)).collect()
}

/// The 8 elements of D4 acting on 7x7 grid coordinates.
const fn map_coord(t: usize, r: i32, c: i32) -> (i32, i32) {
    let n = GRID - 1;
    match t {
        0 => (r, c),
        1 => (c, n - r),
        2 => (n - r, n - c),
        3 => (n - c, r),
        4 => (r, n - c),
        5 => (n - r, c),
        6 => (c, r),
        _ => (n - c, n - r),
    }
}

const fn build_perm() -> [[u8; N_HOLES]; N_SYM] {
    let mut out = [[0u8; N_HOLES]; N_SYM];
    let mut t = 0usize;
    while t < N_SYM {
        let mut h = 0usize;
        while h < N_HOLES {
            let (r, c) = COORDS[h];
            let (nr, nc) = map_coord(t, r as i32, c as i32);
            out[t][h] = INDEX[nr as usize][nc as usize];
            h += 1;
        }
        t += 1;
    }
    out
}

pub const PERM: [[u8; N_HOLES]; N_SYM] = build_perm();

const CHUNKS: usize = 3;
const CHUNK_BITS: usize = 11;
const CHUNK_SIZE: usize = 1 << CHUNK_BITS;

/// `SYM_TABLE[t][chunk][value]` is the image of the bits of `value` placed at
/// that chunk offset, under transform `t`. 8 * 3 * 2048 * 8 B = 393 KB.
static SYM_TABLE: LazyLock<Vec<Vec<Vec<u64>>>> = LazyLock::new(|| {
    (0..N_SYM)
        .map(|t| {
            (0..CHUNKS)
                .map(|ch| {
                    (0..CHUNK_SIZE)
                        .map(|v| {
                            let mut out = 0u64;
                            for b in 0..CHUNK_BITS {
                                if v & (1 << b) != 0 {
                                    let h = ch * CHUNK_BITS + b;
                                    if h < N_HOLES {
                                        out |= 1u64 << PERM[t][h];
                                    }
                                }
                            }
                            out
                        })
                        .collect()
                })
                .collect()
        })
        .collect()
});

#[inline]
pub fn transform(pos: Position, t: usize) -> Position {
    let tab = &SYM_TABLE[t];
    tab[0][(pos & 0x7FF) as usize]
        | tab[1][((pos >> 11) & 0x7FF) as usize]
        | tab[2][((pos >> 22) & 0x7FF) as usize]
}

#[inline]
pub fn canonical(pos: Position) -> Position {
    let mut best = pos;
    for t in 1..N_SYM {
        let v = transform(pos, t);
        if v < best {
            best = v;
        }
    }
    best
}

/// Size of the D4 orbit of `pos`. Symmetric positions have smaller orbits.
pub fn orbit_size(pos: Position) -> usize {
    let mut seen = [0u64; N_SYM];
    let mut n = 0usize;
    for t in 0..N_SYM {
        let v = transform(pos, t);
        if !seen[..n].contains(&v) {
            seen[n] = v;
            n += 1;
        }
    }
    n
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Goal {
    AnySinglePeg,
    CentreOnly,
}

impl Goal {
    #[inline]
    pub fn is_goal(self, pos: Position) -> bool {
        match self {
            Goal::AnySinglePeg => pos.count_ones() == 1,
            Goal::CentreOnly => pos == 1u64 << CENTRE,
        }
    }

    pub fn id(self) -> u32 {
        match self {
            Goal::AnySinglePeg => 0,
            Goal::CentreOnly => 1,
        }
    }

    pub fn from_id(v: u32) -> Option<Goal> {
        match v {
            0 => Some(Goal::AnySinglePeg),
            1 => Some(Goal::CentreOnly),
            _ => None,
        }
    }

    pub fn slug(self) -> &'static str {
        match self {
            Goal::AnySinglePeg => "any",
            Goal::CentreOnly => "centre",
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pos_of(names: &[&str]) -> Position {
        names.iter().fold(0u64, |a, n| a | (1u64 << from_name(n).unwrap()))
    }

    #[test]
    fn legal_move_needs_two_pegs_and_an_empty_landing() {
        let mi = MOVES
            .iter()
            .position(|m| m.from == from_name("d2").unwrap() && m.to == from_name("d4").unwrap())
            .unwrap();
        assert!(is_legal(pos_of(&["d2", "d3"]), mi));
        assert!(!is_legal(pos_of(&["d2"]), mi), "needs a peg to jump over");
        assert!(!is_legal(pos_of(&["d3"]), mi), "needs a peg to move");
        assert!(!is_legal(pos_of(&["d2", "d3", "d4"]), mi), "landing must be empty");
    }

    #[test]
    fn applying_a_move_removes_exactly_one_peg() {
        let mi = MOVES
            .iter()
            .position(|m| m.from == from_name("d2").unwrap() && m.to == from_name("d4").unwrap())
            .unwrap();
        let before = pos_of(&["d2", "d3"]);
        let after = apply(before, mi);
        assert_eq!(after, pos_of(&["d4"]));
        assert_eq!(after.count_ones(), before.count_ones() - 1);
    }

    #[test]
    fn start_position_has_four_legal_moves() {
        assert_eq!(legal_moves(START).len(), 4);
    }

    #[test]
    fn transforms_permute_the_board_and_preserve_peg_count() {
        for t in 0..N_SYM {
            let mut seen = [false; N_HOLES];
            for h in 0..N_HOLES {
                let img = PERM[t][h] as usize;
                assert!(!seen[img], "transform {} is not injective", t);
                seen[img] = true;
            }
            assert_eq!(transform(START, t).count_ones(), 32);
            assert_eq!(transform(FULL, t), FULL);
        }
    }

    #[test]
    fn transforms_form_a_group_under_composition() {
        use std::collections::HashSet;
        let mut perms: HashSet<Vec<u8>> = HashSet::new();
        for t in 0..N_SYM {
            perms.insert(PERM[t].to_vec());
        }
        assert_eq!(perms.len(), 8, "the 8 transforms must be distinct");
        for a in 0..N_SYM {
            for b in 0..N_SYM {
                let comp: Vec<u8> = (0..N_HOLES).map(|h| PERM[a][PERM[b][h] as usize]).collect();
                assert!(perms.contains(&comp), "composition of {} and {} left the group", a, b);
            }
        }
    }

    #[test]
    fn transforms_preserve_move_legality() {
        let p = pos_of(&["d2", "d3"]);
        let legal_before = legal_moves(p).len();
        for t in 0..N_SYM {
            assert_eq!(legal_moves(transform(p, t)).len(), legal_before);
        }
    }

    #[test]
    fn canonical_is_idempotent_and_orbit_invariant() {
        let samples = [START, pos_of(&["d2", "d3"]), pos_of(&["a3", "b3", "d4", "g5"]), FULL];
        for &p in samples.iter() {
            let c = canonical(p);
            assert_eq!(canonical(c), c, "canonical must be idempotent");
            for t in 0..N_SYM {
                assert_eq!(canonical(transform(p, t)), c, "orbit members must agree");
            }
        }
    }

    #[test]
    fn start_position_is_fully_symmetric() {
        for t in 0..N_SYM {
            assert_eq!(transform(START, t), START);
        }
    }

    #[test]
    fn goal_sets_are_symmetry_invariant() {
        let candidates = [pos_of(&["d4"]), pos_of(&["a3"]), pos_of(&["d1"]), pos_of(&["d4", "a3"])];
        for goal in [Goal::AnySinglePeg, Goal::CentreOnly] {
            for &p in candidates.iter() {
                let g = goal.is_goal(p);
                for t in 0..N_SYM {
                    assert_eq!(goal.is_goal(transform(p, t)), g, "goal set must be D4-invariant");
                }
            }
        }
    }

    #[test]
    fn goal_semantics() {
        assert!(Goal::AnySinglePeg.is_goal(pos_of(&["a3"])));
        assert!(Goal::AnySinglePeg.is_goal(pos_of(&["d4"])));
        assert!(!Goal::AnySinglePeg.is_goal(pos_of(&["d4", "a3"])));
        assert!(Goal::CentreOnly.is_goal(pos_of(&["d4"])));
        assert!(!Goal::CentreOnly.is_goal(pos_of(&["a3"])));
    }

    #[test]
    fn orbit_sizes_reflect_symmetry() {
        assert_eq!(orbit_size(START), 1);
        assert_eq!(orbit_size(1u64 << CENTRE), 1);
        assert_eq!(orbit_size(1u64 << from_name("b3").unwrap()), 8);
        for p in [START, FULL, 1u64 << CENTRE, pos_of(&["a3", "b3"])] {
            assert_eq!(8 % orbit_size(p), 0, "orbit size must divide 8");
        }
    }
}
