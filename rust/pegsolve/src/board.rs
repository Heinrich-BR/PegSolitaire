//! Board geometry: hole indexing, naming, and the 76 legal moves.
//!
//! The English board is a 7x7 grid with the four 2x2 corners removed, leaving
//! 33 holes indexed 0-32 in row-major order. A position is a `u64` bitmask.

pub const N_HOLES: usize = 33;
pub const GRID: i32 = 7;
pub const CENTRE: u8 = 16;

pub const fn in_board(r: i32, c: i32) -> bool {
    if r < 0 || r >= GRID || c < 0 || c >= GRID {
        return false;
    }
    !((r < 2 || r > 4) && (c < 2 || c > 4))
}

const fn build_index() -> [[u8; 7]; 7] {
    let mut idx = [[255u8; 7]; 7];
    let mut n = 0u8;
    let mut r = 0i32;
    while r < GRID {
        let mut c = 0i32;
        while c < GRID {
            if in_board(r, c) {
                idx[r as usize][c as usize] = n;
                n += 1;
            }
            c += 1;
        }
        r += 1;
    }
    idx
}

pub const INDEX: [[u8; 7]; 7] = build_index();

const fn build_coords() -> [(u8, u8); N_HOLES] {
    let mut out = [(0u8, 0u8); N_HOLES];
    let mut r = 0i32;
    while r < GRID {
        let mut c = 0i32;
        while c < GRID {
            let h = INDEX[r as usize][c as usize];
            if h != 255 {
                out[h as usize] = (r as u8, c as u8);
            }
            c += 1;
        }
        r += 1;
    }
    out
}

pub const COORDS: [(u8, u8); N_HOLES] = build_coords();

pub const FULL: u64 = (1u64 << N_HOLES) - 1;
pub const START: u64 = FULL & !(1u64 << CENTRE);

pub fn name(hole: u8) -> String {
    let (r, c) = COORDS[hole as usize];
    format!("{}{}", (b'a' + c) as char, r + 1)
}

pub fn from_name(s: &str) -> Option<u8> {
    let b = s.as_bytes();
    if b.len() != 2 {
        return None;
    }
    let c = (b[0] as i32) - (b'a' as i32);
    let r = (b[1] as i32) - (b'1' as i32);
    if !in_board(r, c) {
        return None;
    }
    let h = INDEX[r as usize][c as usize];
    if h == 255 {
        None
    } else {
        Some(h)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Move {
    pub from: u8,
    pub over: u8,
    pub to: u8,
}

pub const N_MOVES: usize = 76;

const DIRS: [(i32, i32); 4] = [(0, 1), (0, -1), (1, 0), (-1, 0)];

const fn build_moves() -> [Move; N_MOVES] {
    let mut out = [Move { from: 0, over: 0, to: 0 }; N_MOVES];
    let mut n = 0usize;
    let mut r = 0i32;
    while r < GRID {
        let mut c = 0i32;
        while c < GRID {
            if in_board(r, c) {
                let mut d = 0usize;
                while d < 4 {
                    let (dr, dc) = DIRS[d];
                    let (or_, oc) = (r + dr, c + dc);
                    let (tr, tc) = (r + 2 * dr, c + 2 * dc);
                    if in_board(or_, oc) && in_board(tr, tc) {
                        out[n] = Move {
                            from: INDEX[r as usize][c as usize],
                            over: INDEX[or_ as usize][oc as usize],
                            to: INDEX[tr as usize][tc as usize],
                        };
                        n += 1;
                    }
                    d += 1;
                }
            }
            c += 1;
        }
        r += 1;
    }
    assert!(n == N_MOVES, "geometry produced a different number of moves than N_MOVES");
    out
}

pub const MOVES: [Move; N_MOVES] = build_moves();

const fn build_from_over() -> [u64; N_MOVES] {
    let mut out = [0u64; N_MOVES];
    let mut i = 0;
    while i < N_MOVES {
        out[i] = (1u64 << MOVES[i].from) | (1u64 << MOVES[i].over);
        i += 1;
    }
    out
}

const fn build_to_bit() -> [u64; N_MOVES] {
    let mut out = [0u64; N_MOVES];
    let mut i = 0;
    while i < N_MOVES {
        out[i] = 1u64 << MOVES[i].to;
        i += 1;
    }
    out
}

const fn build_xor() -> [u64; N_MOVES] {
    let mut out = [0u64; N_MOVES];
    let mut i = 0;
    while i < N_MOVES {
        out[i] = (1u64 << MOVES[i].from) | (1u64 << MOVES[i].over) | (1u64 << MOVES[i].to);
        i += 1;
    }
    out
}

pub const FROM_OVER: [u64; N_MOVES] = build_from_over();
pub const TO_BIT: [u64; N_MOVES] = build_to_bit();
pub const XOR: [u64; N_MOVES] = build_xor();

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn board_has_33_holes() {
        let mut n = 0;
        for r in 0..7 {
            for c in 0..7 {
                if in_board(r, c) {
                    n += 1;
                }
            }
        }
        assert_eq!(n, 33);
    }

    #[test]
    fn corners_are_excluded_and_arms_included() {
        assert!(!in_board(0, 0));
        assert!(!in_board(0, 1));
        assert!(!in_board(1, 1));
        assert!(!in_board(6, 6));
        assert!(in_board(0, 2));
        assert!(in_board(3, 0));
        assert!(in_board(3, 6));
    }

    #[test]
    fn centre_is_index_16_named_d4() {
        assert_eq!(INDEX[3][3], CENTRE);
        assert_eq!(CENTRE, 16);
        assert_eq!(name(CENTRE), "d4");
    }

    #[test]
    fn index_and_coords_are_inverse() {
        for h in 0..N_HOLES as u8 {
            let (r, c) = COORDS[h as usize];
            assert_eq!(INDEX[r as usize][c as usize], h);
        }
    }

    #[test]
    fn names_round_trip() {
        for h in 0..N_HOLES as u8 {
            assert_eq!(from_name(&name(h)), Some(h));
        }
        assert_eq!(from_name("a1"), None); // a1 is a cut corner
        assert_eq!(from_name("zz"), None);
        assert_eq!(name(0), "c1");
    }

    #[test]
    fn start_is_full_board_minus_centre() {
        assert_eq!(FULL.count_ones(), 33);
        assert_eq!(START.count_ones(), 32);
        assert_eq!(START & (1u64 << CENTRE), 0);
    }

    #[test]
    fn there_are_exactly_76_moves() {
        assert_eq!(MOVES.len(), 76);
        assert_eq!(N_MOVES, 76);
    }

    #[test]
    fn every_move_is_three_collinear_evenly_spaced_holes() {
        for m in MOVES.iter() {
            let (fr, fc) = COORDS[m.from as usize];
            let (or_, oc) = COORDS[m.over as usize];
            let (tr, tc) = COORDS[m.to as usize];
            let (fr, fc) = (fr as i32, fc as i32);
            let (or_, oc) = (or_ as i32, oc as i32);
            let (tr, tc) = (tr as i32, tc as i32);
            assert_eq!(or_ * 2, fr + tr, "over must be midpoint of from/to");
            assert_eq!(oc * 2, fc + tc);
            assert_eq!((tr - fr).abs() + (tc - fc).abs(), 2);
        }
    }

    #[test]
    fn moves_are_unique() {
        let mut seen = std::collections::HashSet::new();
        for m in MOVES.iter() {
            assert!(seen.insert((m.from, m.over, m.to)), "duplicate move {:?}", m);
        }
    }

    #[test]
    fn moves_come_in_reversible_pairs() {
        let set: std::collections::HashSet<_> =
            MOVES.iter().map(|m| (m.from, m.over, m.to)).collect();
        for m in MOVES.iter() {
            assert!(set.contains(&(m.to, m.over, m.from)), "no reverse for {:?}", m);
        }
    }

    #[test]
    fn centre_hole_is_reachable_from_four_directions() {
        let into_centre: Vec<_> = MOVES.iter().filter(|m| m.to == CENTRE).collect();
        assert_eq!(into_centre.len(), 4);
    }

    #[test]
    fn hand_checked_move_exists_d2_to_d4() {
        let from = from_name("d2").unwrap();
        let over = from_name("d3").unwrap();
        let to = from_name("d4").unwrap();
        assert!(MOVES.iter().any(|m| m.from == from && m.over == over && m.to == to));
    }

    #[test]
    fn masks_agree_with_move_triples() {
        for (i, m) in MOVES.iter().enumerate() {
            let fb = 1u64 << m.from;
            let ob = 1u64 << m.over;
            let tb = 1u64 << m.to;
            assert_eq!(FROM_OVER[i], fb | ob);
            assert_eq!(TO_BIT[i], tb);
            assert_eq!(XOR[i], fb | ob | tb);
        }
    }
}
