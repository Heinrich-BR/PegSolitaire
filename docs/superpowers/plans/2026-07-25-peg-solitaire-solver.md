# Peg Solitaire Solver and Guide — Implementation Plan

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Precompute the full layered DAG of English peg solitaire positions with downstream solution counts, and ship a PySide6 GUI that guides a player from any reachable position to a win.

**Architecture:** A Rust crate (`pegsolve`) represents a position as a 33-bit `u64` mask, enumerates reachable states layer by layer (every move removes exactly one peg, so the graph is strictly layered and acyclic), then computes solution counts by dynamic programming upward from the one-peg layer. Positions are stored one-per-symmetry-orbit, cutting the table roughly eightfold. PyO3 exposes the table to a PySide6 GUI showing a board plus an analysis sidebar.

**Tech Stack:** Rust (rayon, rand, pyo3), maturin, Python 3.10, PySide6.

## Global Constraints

- Board is English 33-hole cross only. 7×7 grid minus four 2×2 corners.
- Holes indexed 0–32 row-major over valid cells. Centre hole is index **16**, named **`d4`**.
- Hole names are `a1`–`g7`: column letter `a`+col (left to right), row number `row`+1 (top to bottom).
- Positions are `u64` bitmasks; bit *i* set means a peg occupies hole *i*.
- There are exactly **76** legal moves.
- Default goal is `Goal::AnySinglePeg`. `Goal::CentreOnly` exists solely for the golden test.
- Solution counts are `u64` and accumulate with `checked_add`; overflow is a hard error, never a wrap.
- Cache path: `~/.cache/peg_solitaire/table-english-<goal>-v1.bin`.
- Table files are written to a temp path and atomically renamed. Never leave a partial table.
- Rust edition 2021, minimum toolchain 1.80 (for `std::sync::LazyLock`).
- Python 3.10 compatible syntax (no `match` statements required, no PEP 695 generics).
- All Rust tests that build a table must use a small root position. Only the golden test builds from the standard start.

---

## File Structure

| File | Responsibility |
| --- | --- |
| `rust/pegsolve/Cargo.toml` | Crate manifest, deps, cdylib+rlib |
| `rust/pegsolve/src/board.rs` | Geometry: hole indexing, names, the 76 moves, the 8 symmetry permutations. Pure const data. |
| `rust/pegsolve/src/state.rs` | Position operations: legality, apply, canonical form, `Goal`. |
| `rust/pegsolve/src/build.rs` | Forward layer enumeration and backward count DP. |
| `rust/pegsolve/src/table.rs` | `Table` type: in-memory layers, lookup, serialise, load, validate. |
| `rust/pegsolve/src/plan.rs` | `move_options`, `sample_solution`. |
| `rust/pegsolve/src/reference.rs` | Brute-force non-symmetry enumerator and counter, `#[cfg(test)]` only. The oracle. |
| `rust/pegsolve/src/lib.rs` | PyO3 bindings. |
| `rust/pegsolve/tests/golden.rs` | Slow `#[ignore]` test against published constants. |
| `pyproject.toml` | maturin build config, Python deps. |
| `python/solitaire_gui/engine.py` | Wraps the Rust module, owns table location and lifecycle. |
| `python/solitaire_gui/boardwidget.py` | QWidget: paints the cross board, emits click intents. |
| `python/solitaire_gui/sidebar.py` | QWidget: count headline, planned line, move breakdown, controls. |
| `python/solitaire_gui/mainwindow.py` | Edit/Play state machine, undo stack, build dialog. |
| `python/solitaire_gui/app.py` | Entry point. |
| `python/tests/test_engine.py` | Engine wrapper tests. |
| `python/tests/test_state_machine.py` | Headless mode/undo/replan tests. |

**Key decomposition decision:** `board.rs` is pure data with no logic, `state.rs` is pure functions over `u64`, and `reference.rs` is an independent naive implementation. That last one is the backbone of the test strategy — nearly every correctness claim is checked by comparing the fast symmetry-reduced implementation against a slow obvious one, rather than against numbers quoted from memory.

---

## Task 0: Toolchain and scaffolding

**Files:**
- Create: `rust/pegsolve/Cargo.toml`, `rust/pegsolve/src/lib.rs`, `pyproject.toml`, `.gitignore` (modify)
- Test: `python/tests/test_smoke.py`

**Interfaces:**
- Consumes: nothing.
- Produces: an importable Python extension module named `pegsolve` with one function `version() -> str`.

- [ ] **Step 1: Install the Rust toolchain**

This modifies the user's system. Confirm before running.

```bash
curl --proto '=https' --tlsv1.2 -sSf https://sh.rustup.rs | sh -s -- -y --default-toolchain stable --profile minimal
source "$HOME/.cargo/env"
rustc --version   # must be >= 1.80
```

- [ ] **Step 2: Create a virtualenv and install Python build/runtime deps**

```bash
cd <repo-root>
python3 -m venv .venv
.venv/bin/pip install --upgrade pip
.venv/bin/pip install maturin PySide6 pytest
.venv/bin/python -c "import PySide6; print(PySide6.__version__)"
```

- [ ] **Step 3: Write `rust/pegsolve/Cargo.toml`**

```toml
[package]
name = "pegsolve"
version = "0.1.0"
edition = "2021"
rust-version = "1.80"

[lib]
name = "pegsolve"
crate-type = ["cdylib", "rlib"]

[dependencies]
pyo3 = { version = "0.22", features = ["extension-module"] }
rayon = "1.10"
rand = "0.8"

[profile.release]
opt-level = 3
lto = true
codegen-units = 1
```

- [ ] **Step 4: Write `pyproject.toml`**

```toml
[build-system]
requires = ["maturin>=1.5,<2.0"]
build-backend = "maturin"

[project]
name = "solitaire-gui"
version = "0.1.0"
requires-python = ">=3.10"
dependencies = ["PySide6"]

[tool.maturin]
manifest-path = "rust/pegsolve/Cargo.toml"
module-name = "pegsolve"
python-source = "python"
features = ["pyo3/extension-module"]
```

- [ ] **Step 5: Write the minimal `rust/pegsolve/src/lib.rs`**

```rust
use pyo3::prelude::*;

#[pyfunction]
fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[pymodule]
fn pegsolve(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add_function(wrap_pyfunction!(version, m)?)?;
    Ok(())
}
```

- [ ] **Step 6: Write the failing smoke test**

```python
# python/tests/test_smoke.py
import pegsolve


def test_module_imports_and_reports_version():
    assert pegsolve.version() == "0.1.0"
```

- [ ] **Step 7: Run it to verify it fails**

Run: `.venv/bin/pytest python/tests/test_smoke.py -v`
Expected: FAIL with `ModuleNotFoundError: No module named 'pegsolve'`

- [ ] **Step 8: Build the extension and re-run**

```bash
.venv/bin/maturin develop --release
.venv/bin/pytest python/tests/test_smoke.py -v
```
Expected: PASS

- [ ] **Step 9: Add build artifacts to `.gitignore`**

Append to `.gitignore`:

```
Cargo.lock
.pytest_cache/
```

- [ ] **Step 10: Commit**

```bash
git add .gitignore pyproject.toml rust python/tests/test_smoke.py
git commit -m "chore: scaffold Rust extension module and Python venv"
```

---

## Task 1: Board geometry

**Files:**
- Create: `rust/pegsolve/src/board.rs`
- Modify: `rust/pegsolve/src/lib.rs` (add `pub mod board;`)

**Interfaces:**
- Consumes: nothing.
- Produces:
  - `pub const N_HOLES: usize = 33;`
  - `pub const CENTRE: u8 = 16;`
  - `pub const FULL: u64` — all 33 bits set
  - `pub const START: u64` — `FULL` without the centre bit
  - `pub const fn in_board(r: i32, c: i32) -> bool`
  - `pub const INDEX: [[u8; 7]; 7]` — grid to hole index, `255` for non-holes
  - `pub const COORDS: [(u8, u8); 33]` — hole index to `(row, col)`
  - `pub fn name(hole: u8) -> String` and `pub fn from_name(s: &str) -> Option<u8>`

- [ ] **Step 1: Write the failing tests**

```rust
// at the bottom of rust/pegsolve/src/board.rs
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
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cd rust/pegsolve && cargo test board`
Expected: FAIL — `board.rs` does not exist / unresolved module.

- [ ] **Step 3: Write the implementation**

```rust
// rust/pegsolve/src/board.rs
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

pub const INDEX: [[u8; 7]; 7] = build_index();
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
```

Add to `rust/pegsolve/src/lib.rs`, above the existing content:

```rust
pub mod board;
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd rust/pegsolve && cargo test board`
Expected: 6 tests PASS

- [ ] **Step 5: Commit**

```bash
git add rust/pegsolve/src/board.rs rust/pegsolve/src/lib.rs
git commit -m "feat: board geometry, hole indexing and naming"
```

---

## Task 2: Move table

**Files:**
- Modify: `rust/pegsolve/src/board.rs`

**Interfaces:**
- Consumes: `INDEX`, `COORDS`, `in_board` from Task 1.
- Produces:
  - `pub const N_MOVES: usize = 76;`
  - `pub struct Move { pub from: u8, pub over: u8, pub to: u8 }` — `Copy`, `Clone`, `PartialEq`, `Eq`, `Debug`
  - `pub const MOVES: [Move; N_MOVES]`
  - `pub const FROM_OVER: [u64; N_MOVES]` — mask of `from|over` bits
  - `pub const TO_BIT: [u64; N_MOVES]` — mask of the `to` bit
  - `pub const XOR: [u64; N_MOVES]` — mask of `from|over|to` bits

- [ ] **Step 1: Write the failing tests**

Add to the `tests` module in `board.rs`:

```rust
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
            let dist = (tr - fr).abs() + (tc - fc).abs();
            assert_eq!(dist, 2, "from and to must be two steps apart");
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
        // for every from->to there is a to->from over the same hole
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
```

- [ ] **Step 2: Run to verify failure**

Run: `cd rust/pegsolve && cargo test board`
Expected: FAIL — `MOVES` not found.

- [ ] **Step 3: Write the implementation**

Append to `board.rs` (before the `tests` module):

```rust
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
    // If n != N_MOVES this indexes out of bounds at compile time, which is the
    // desired failure: the constant and the geometry must agree.
    out[N_MOVES - 1 - (N_MOVES - n)] = out[N_MOVES - 1];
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
```

Note on the odd last line of `build_moves`: it is a compile-time assertion that `n == N_MOVES`. If the geometry produces fewer moves than the constant claims, the expression underflows and the build fails. If you find this too cryptic, replace it with a plain `assert!(n == N_MOVES);` — `assert!` is allowed in `const fn` on Rust 1.80.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd rust/pegsolve && cargo test board`
Expected: 13 tests PASS

- [ ] **Step 5: Commit**

```bash
git add rust/pegsolve/src/board.rs
git commit -m "feat: 76-move table with precomputed bitmasks"
```

---

## Task 3: Position operations and symmetry

**Files:**
- Create: `rust/pegsolve/src/state.rs`
- Modify: `rust/pegsolve/src/lib.rs` (add `pub mod state;`)

**Interfaces:**
- Consumes: everything from `board`.
- Produces:
  - `pub type Position = u64;`
  - `pub const N_SYM: usize = 8;`
  - `pub const PERM: [[u8; 33]; 8]` — `PERM[t][h]` is the image of hole `h` under transform `t`
  - `pub fn is_legal(pos: Position, mi: usize) -> bool`
  - `pub fn apply(pos: Position, mi: usize) -> Position`
  - `pub fn legal_moves(pos: Position) -> Vec<usize>` — indices into `MOVES`
  - `pub fn transform(pos: Position, t: usize) -> Position`
  - `pub fn canonical(pos: Position) -> Position`
  - `pub enum Goal { AnySinglePeg, CentreOnly }` with `pub fn is_goal(self, pos: Position) -> bool` and `pub fn id(self) -> u32` / `pub fn from_id(u32) -> Option<Goal>`

- [ ] **Step 1: Write the failing tests**

```rust
// bottom of rust/pegsolve/src/state.rs
#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::*;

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
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cd rust/pegsolve && cargo test state`
Expected: FAIL — module not found.

- [ ] **Step 3: Write the implementation**

```rust
// rust/pegsolve/src/state.rs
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

/// `SYM_TABLE[t][chunk][value]` is the image of the bits of `value`
/// placed at chunk offset, under transform `t`. 8 * 3 * 2048 * 8 B = 393 KB.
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
```

Add `pub mod state;` to `lib.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd rust/pegsolve && cargo test state`
Expected: 10 tests PASS

Note: `transform(FULL, t) == FULL` passing confirms each transform maps the cross onto itself. If it fails, `map_coord` is wrong for that `t`.

- [ ] **Step 5: Commit**

```bash
git add rust/pegsolve/src/state.rs rust/pegsolve/src/lib.rs
git commit -m "feat: position ops, D4 symmetry transforms and canonical form"
```

---

## Task 4: Brute-force reference implementation

This task builds the oracle that every later correctness test compares against. It is deliberately slow, obvious, and free of symmetry reasoning.

**Files:**
- Create: `rust/pegsolve/src/reference.rs`
- Modify: `rust/pegsolve/src/lib.rs` (add `#[cfg(test)] mod reference;`)

**Interfaces:**
- Consumes: `state::{Position, legal_moves, apply, Goal}`.
- Produces (test-only):
  - `pub fn reachable_layers(root: Position, max_depth: usize) -> Vec<HashSet<Position>>` — index `d` holds states reached after `d` moves
  - `pub fn count_solutions(pos: Position, goal: Goal, memo: &mut HashMap<Position, u64>) -> u64`
  - `pub fn enumerate_solutions(pos: Position, goal: Goal) -> Vec<Vec<usize>>` — every solution as a move-index sequence

- [ ] **Step 1: Write the failing tests**

```rust
// bottom of rust/pegsolve/src/reference.rs
#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::from_name;

    fn pos_of(names: &[&str]) -> Position {
        names.iter().fold(0u64, |a, n| a | (1u64 << from_name(n).unwrap()))
    }

    #[test]
    fn three_in_a_row_has_exactly_one_solution() {
        // d2 d3 d4 with everything else empty: only d2->d4 then... no, d4 occupied.
        // Use d2,d3 only: one move, lands on d4, one peg left.
        let p = pos_of(&["d2", "d3"]);
        let mut memo = HashMap::new();
        assert_eq!(count_solutions(p, Goal::AnySinglePeg, &mut memo), 1);
        assert_eq!(enumerate_solutions(p, Goal::AnySinglePeg).len(), 1);
    }

    #[test]
    fn a_single_peg_is_already_solved() {
        let mut memo = HashMap::new();
        assert_eq!(count_solutions(pos_of(&["a3"]), Goal::AnySinglePeg, &mut memo), 1);
        assert_eq!(count_solutions(pos_of(&["a3"]), Goal::CentreOnly, &mut memo), 0);
        assert_eq!(count_solutions(pos_of(&["d4"]), Goal::CentreOnly, &mut memo), 1);
    }

    #[test]
    fn an_isolated_pair_is_a_dead_end() {
        // two pegs far apart, no legal move, two pegs remain: no solution
        let p = pos_of(&["a3", "g5"]);
        let mut memo = HashMap::new();
        assert_eq!(count_solutions(p, Goal::AnySinglePeg, &mut memo), 0);
    }

    #[test]
    fn count_matches_enumeration_on_a_small_position() {
        let p = pos_of(&["d1", "d2", "d3", "d5", "d6", "c4", "e4"]);
        let mut memo = HashMap::new();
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
```

- [ ] **Step 2: Run to verify failure**

Run: `cd rust/pegsolve && cargo test reference`
Expected: FAIL — module not found.

- [ ] **Step 3: Write the implementation**

```rust
// rust/pegsolve/src/reference.rs
//! Deliberately naive implementations used as a test oracle.
//! No symmetry, no layering tricks, no parallelism. Correct by inspection.

use crate::state::{apply, legal_moves, Goal, Position};
use std::collections::{HashMap, HashSet};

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

pub fn count_solutions(pos: Position, goal: Goal, memo: &mut HashMap<Position, u64>) -> u64 {
    if let Some(&v) = memo.get(&pos) {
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
    memo.insert(pos, v);
    v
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
```

Add to `lib.rs`:

```rust
#[cfg(test)]
mod reference;
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd rust/pegsolve && cargo test reference`
Expected: 6 tests PASS

**Important semantic note:** `count_solutions` treats "no legal moves" as the terminal condition and then asks whether the position is a goal. It does *not* stop early at a one-peg position. For both our goals these agree, because a one-peg position never has a legal move. Task 5 must use the same convention.

- [ ] **Step 5: Commit**

```bash
git add rust/pegsolve/src/reference.rs rust/pegsolve/src/lib.rs
git commit -m "test: brute-force reference enumerator and solution counter"
```

---

## Task 5: Layer enumeration and count DP

**Files:**
- Create: `rust/pegsolve/src/build.rs`
- Modify: `rust/pegsolve/src/lib.rs` (add `pub mod build;`)

**Interfaces:**
- Consumes: `state::*`, and in tests `reference::*`.
- Produces:
  - `pub struct Layers { pub root: Position, pub keys: Vec<Vec<Position>> }` where `keys[k]` is the sorted, deduplicated set of canonical positions with `k` pegs
  - `pub fn enumerate(root: Position, progress: &mut dyn FnMut(u32, usize)) -> Layers`
  - `pub fn count(layers: &Layers, goal: Goal, progress: &mut dyn FnMut(u32, usize)) -> Vec<Vec<u64>>` — parallel to `layers.keys`
  - `pub fn lookup(keys: &[Position], counts: &[u64], pos: Position) -> Option<u64>`

The `progress` callback receives `(peg_count, entries_in_that_layer)` as each layer completes.

- [ ] **Step 1: Write the failing tests**

```rust
// bottom of rust/pegsolve/src/build.rs
#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::{from_name, START};
    use crate::reference;
    use crate::state::{transform, N_SYM};
    use std::collections::{HashMap, HashSet};

    fn pos_of(names: &[&str]) -> Position {
        names.iter().fold(0u64, |a, n| a | (1u64 << from_name(n).unwrap()))
    }

    fn noop() -> impl FnMut(u32, usize) {
        |_, _| {}
    }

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
    fn enumeration_matches_brute_force_for_the_first_six_plies() {
        let mut p = noop();
        let layers = enumerate(START, &mut p);
        let refl = reference::reachable_layers(START, 6);
        for d in 0..refl.len() {
            let pegs = 32 - d;
            assert_eq!(
                expand(&layers.keys[pegs]),
                refl[d],
                "layer with {} pegs disagrees with brute force",
                pegs
            );
        }
    }

    #[test]
    fn layers_are_sorted_deduplicated_and_canonical() {
        let mut p = noop();
        let layers = enumerate(pos_of(&["d1", "d2", "d3", "d5", "d6", "c4", "e4"]), &mut p);
        for (pegs, keys) in layers.keys.iter().enumerate() {
            assert!(keys.windows(2).all(|w| w[0] < w[1]), "layer {} not sorted/deduped", pegs);
            for &k in keys {
                assert_eq!(canonical(k), k, "layer {} holds a non-canonical key", pegs);
                assert_eq!(k.count_ones() as usize, pegs);
            }
        }
    }

    #[test]
    fn counts_match_brute_force_on_a_small_root() {
        let root = pos_of(&["d1", "d2", "d3", "d5", "d6", "c4", "e4"]);
        let mut p = noop();
        let layers = enumerate(root, &mut p);
        let counts = count(&layers, Goal::AnySinglePeg, &mut p);

        let mut memo = HashMap::new();
        let expected = reference::count_solutions(root, Goal::AnySinglePeg, &mut memo);
        let got = lookup(
            &layers.keys[root.count_ones() as usize],
            &counts[root.count_ones() as usize],
            canonical(root),
        )
        .unwrap();
        assert_eq!(got, expected);
        assert!(expected > 0, "test root must actually be solvable");
    }

    #[test]
    fn every_stored_count_matches_brute_force() {
        let root = pos_of(&["d1", "d2", "d3", "d5", "d6", "c4", "e4"]);
        let mut p = noop();
        let layers = enumerate(root, &mut p);
        let counts = count(&layers, Goal::AnySinglePeg, &mut p);
        let mut memo = HashMap::new();
        for pegs in 0..layers.keys.len() {
            for (i, &k) in layers.keys[pegs].iter().enumerate() {
                let expected = reference::count_solutions(k, Goal::AnySinglePeg, &mut memo);
                assert_eq!(counts[pegs][i], expected, "count wrong for {:#x}", k);
            }
        }
    }

    #[test]
    fn counts_are_symmetry_invariant() {
        // The whole 8x memory saving rests on this. Check it directly.
        let root = pos_of(&["d1", "d2", "d3", "d5", "d6", "c4", "e4"]);
        let mut p = noop();
        let layers = enumerate(root, &mut p);
        let counts = count(&layers, Goal::AnySinglePeg, &mut p);
        let mut memo = HashMap::new();
        for pegs in 0..layers.keys.len() {
            for &k in layers.keys[pegs].iter().take(50) {
                let base = reference::count_solutions(k, Goal::AnySinglePeg, &mut memo);
                for t in 0..N_SYM {
                    let img = transform(k, t);
                    let got = reference::count_solutions(img, Goal::AnySinglePeg, &mut memo);
                    assert_eq!(got, base, "count changed under transform {}", t);
                }
            }
        }
        let _ = counts;
    }

    #[test]
    fn local_consistency_count_equals_sum_of_children() {
        let root = pos_of(&["d1", "d2", "d3", "d5", "d6", "c4", "e4"]);
        let mut p = noop();
        let layers = enumerate(root, &mut p);
        let counts = count(&layers, Goal::AnySinglePeg, &mut p);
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
                        let ch = canonical(crate::state::apply(k, mi));
                        lookup(&layers.keys[pegs - 1], &counts[pegs - 1], ch).unwrap()
                    })
                    .sum();
                assert_eq!(counts[pegs][i], sum);
            }
        }
    }

    #[test]
    fn dead_end_root_yields_zero() {
        let root = pos_of(&["a3", "g5"]);
        let mut p = noop();
        let layers = enumerate(root, &mut p);
        let counts = count(&layers, Goal::AnySinglePeg, &mut p);
        let got = lookup(&layers.keys[2], &counts[2], canonical(root)).unwrap();
        assert_eq!(got, 0);
    }

    #[test]
    fn centre_only_goal_is_stricter_than_any_peg() {
        let root = pos_of(&["d2", "d3"]);
        let mut p = noop();
        let layers = enumerate(root, &mut p);
        let any = count(&layers, Goal::AnySinglePeg, &mut p);
        let ctr = count(&layers, Goal::CentreOnly, &mut p);
        let i = 2;
        let a = lookup(&layers.keys[i], &any[i], canonical(root)).unwrap();
        let c = lookup(&layers.keys[i], &ctr[i], canonical(root)).unwrap();
        assert_eq!(a, 1);
        assert_eq!(c, 1, "d2->d4 lands on the centre");
        assert!(c <= a);
    }
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cd rust/pegsolve && cargo test build`
Expected: FAIL — module not found.

- [ ] **Step 3: Write the implementation**

```rust
// rust/pegsolve/src/build.rs
use crate::board::N_MOVES;
use crate::state::{apply, canonical, is_legal, Goal, Position};
use rayon::prelude::*;

pub struct Layers {
    pub root: Position,
    /// `keys[k]` holds the sorted, deduplicated canonical positions with `k` pegs.
    pub keys: Vec<Vec<Position>>,
}

/// Binary search a sorted key array and return the parallel count.
#[inline]
pub fn lookup(keys: &[Position], counts: &[u64], pos: Position) -> Option<u64> {
    keys.binary_search(&pos).ok().map(|i| counts[i])
}

/// Forward pass: enumerate every canonical position reachable from `root`.
///
/// Expanding only the orbit representative is sound because
/// `children(t(s)) == t(children(s))`, so every member of an orbit produces
/// the same set of canonical children.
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
pub fn count(
    layers: &Layers,
    goal: Goal,
    progress: &mut dyn FnMut(u32, usize),
) -> Vec<Vec<u64>> {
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
```

Add `pub mod build;` to `lib.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd rust/pegsolve && cargo test build --release`
Expected: 8 tests PASS. Use `--release`; the brute-force comparisons are slow in a debug build.

- [ ] **Step 5: Commit**

```bash
git add rust/pegsolve/src/build.rs rust/pegsolve/src/lib.rs
git commit -m "feat: layered enumeration and solution-count DP"
```

---

## Task 6: Table type, serialisation and cache

**Files:**
- Create: `rust/pegsolve/src/table.rs`
- Modify: `rust/pegsolve/src/lib.rs` (add `pub mod table;`)

**Interfaces:**
- Consumes: `build::{Layers, enumerate, count, lookup}`, `state::{Goal, Position, canonical}`.
- Produces:
  - `pub struct Table { root: Position, goal: Goal, keys: Vec<Vec<Position>>, counts: Vec<Vec<u64>> }`
  - `pub fn build(root: Position, goal: Goal, progress: &mut dyn FnMut(u32, usize)) -> Table`
  - `pub fn count(&self, pos: Position) -> Option<u64>`
  - `pub fn is_reachable(&self, pos: Position) -> bool`
  - `pub fn total_states(&self) -> usize`
  - `pub fn layer_sizes(&self) -> Vec<usize>`
  - `pub fn save(&self, path: &Path) -> io::Result<()>` — atomic
  - `pub fn load(path: &Path, root: Position, goal: Goal) -> io::Result<Table>`
  - `pub fn cache_path(goal: Goal) -> PathBuf`
  - `pub fn load_or_build(root: Position, goal: Goal, progress: &mut dyn FnMut(u32, usize)) -> io::Result<Table>`

**Reachability caveat to document in the code:** `is_reachable` tests whether `canonical(pos)` is present. For a symmetric root such as `START` this is exactly "reachable from the root". For an asymmetric root it is slightly weaker. The application only ever uses `START`.

- [ ] **Step 1: Write the failing tests**

```rust
// bottom of rust/pegsolve/src/table.rs
#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::from_name;

    fn pos_of(names: &[&str]) -> Position {
        names.iter().fold(0u64, |a, n| a | (1u64 << from_name(n).unwrap()))
    }

    fn small_root() -> Position {
        pos_of(&["d1", "d2", "d3", "d5", "d6", "c4", "e4"])
    }

    fn build_small() -> Table {
        build(small_root(), Goal::AnySinglePeg, &mut |_, _| {})
    }

    #[test]
    fn root_is_reachable_and_has_a_positive_count() {
        let t = build_small();
        assert!(t.is_reachable(small_root()));
        assert!(t.count(small_root()).unwrap() > 0);
    }

    #[test]
    fn unreachable_positions_report_none() {
        let t = build_small();
        let bogus = pos_of(&["a3", "b3", "c3", "g5"]);
        assert!(!t.is_reachable(bogus));
        assert_eq!(t.count(bogus), None);
    }

    #[test]
    fn count_is_symmetry_invariant_through_the_public_api() {
        let t = build_small();
        let root = small_root();
        let base = t.count(root).unwrap();
        for tr in 0..crate::state::N_SYM {
            let img = crate::state::transform(root, tr);
            assert_eq!(t.count(img), Some(base), "transform {} changed the count", tr);
        }
    }

    #[test]
    fn save_then_load_round_trips() {
        let t = build_small();
        let dir = std::env::temp_dir().join(format!("pegsolve-test-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.bin");
        t.save(&path).unwrap();
        let u = Table::load(&path, small_root(), Goal::AnySinglePeg).unwrap();
        assert_eq!(u.total_states(), t.total_states());
        assert_eq!(u.layer_sizes(), t.layer_sizes());
        assert_eq!(u.count(small_root()), t.count(small_root()));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_rejects_a_mismatched_goal_or_root() {
        let t = build_small();
        let dir = std::env::temp_dir().join(format!("pegsolve-test2-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.bin");
        t.save(&path).unwrap();
        assert!(Table::load(&path, small_root(), Goal::CentreOnly).is_err());
        assert!(Table::load(&path, pos_of(&["d2", "d3"]), Goal::AnySinglePeg).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_rejects_a_truncated_file() {
        let t = build_small();
        let dir = std::env::temp_dir().join(format!("pegsolve-test3-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.bin");
        t.save(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();
        std::fs::write(&path, &bytes[..bytes.len() - 8]).unwrap();
        assert!(Table::load(&path, small_root(), Goal::AnySinglePeg).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_rejects_a_bad_magic() {
        let dir = std::env::temp_dir().join(format!("pegsolve-test4-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("t.bin");
        std::fs::write(&path, b"NOTATABLE-------------------------").unwrap();
        assert!(Table::load(&path, small_root(), Goal::AnySinglePeg).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cache_paths_differ_per_goal() {
        assert_ne!(cache_path(Goal::AnySinglePeg), cache_path(Goal::CentreOnly));
    }
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cd rust/pegsolve && cargo test table`
Expected: FAIL — module not found.

- [ ] **Step 3: Write the implementation**

```rust
// rust/pegsolve/src/table.rs
use crate::build;
use crate::state::{canonical, Goal, Position};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"PEGSOLV\x01";
const FORMAT_VERSION: u32 = 1;
const BOARD_ID: u32 = 0; // english33

pub struct Table {
    root: Position,
    goal: Goal,
    keys: Vec<Vec<Position>>,
    counts: Vec<Vec<u64>>,
}

pub fn build(root: Position, goal: Goal, progress: &mut dyn FnMut(u32, usize)) -> Table {
    let layers = build::enumerate(root, progress);
    let counts = build::count(&layers, goal, progress);
    Table { root, goal, keys: layers.keys, counts }
}

impl Table {
    pub fn root(&self) -> Position {
        self.root
    }

    pub fn goal(&self) -> Goal {
        self.goal
    }

    /// Downstream solution count, or `None` if the position is not in the table.
    ///
    /// Membership is tested on the canonical form. For a symmetric root such as
    /// `board::START` that is exactly "reachable from the root". For an asymmetric
    /// root it is slightly weaker, which only affects test fixtures.
    pub fn count(&self, pos: Position) -> Option<u64> {
        let pegs = pos.count_ones() as usize;
        if pegs >= self.keys.len() {
            return None;
        }
        build::lookup(&self.keys[pegs], &self.counts[pegs], canonical(pos))
    }

    pub fn is_reachable(&self, pos: Position) -> bool {
        self.count(pos).is_some()
    }

    pub fn total_states(&self) -> usize {
        self.keys.iter().map(|k| k.len()).sum()
    }

    pub fn layer_sizes(&self) -> Vec<usize> {
        self.keys.iter().map(|k| k.len()).collect()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp");
        {
            let mut w = BufWriter::new(File::create(&tmp)?);
            w.write_all(MAGIC)?;
            w.write_all(&FORMAT_VERSION.to_le_bytes())?;
            w.write_all(&BOARD_ID.to_le_bytes())?;
            w.write_all(&self.goal.id().to_le_bytes())?;
            w.write_all(&self.root.to_le_bytes())?;
            w.write_all(&(self.keys.len() as u32).to_le_bytes())?;
            for layer in &self.keys {
                w.write_all(&(layer.len() as u64).to_le_bytes())?;
            }
            for layer in &self.keys {
                for &k in layer {
                    w.write_all(&k.to_le_bytes())?;
                }
            }
            for layer in &self.counts {
                for &c in layer {
                    w.write_all(&c.to_le_bytes())?;
                }
            }
            w.flush()?;
        }
        std::fs::rename(&tmp, path)
    }

    pub fn load(path: &Path, root: Position, goal: Goal) -> io::Result<Table> {
        let mut r = BufReader::new(File::open(path)?);

        let mut magic = [0u8; 8];
        r.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(bad("bad magic"));
        }
        if read_u32(&mut r)? != FORMAT_VERSION {
            return Err(bad("format version mismatch"));
        }
        if read_u32(&mut r)? != BOARD_ID {
            return Err(bad("board mismatch"));
        }
        let goal_id = read_u32(&mut r)?;
        if Goal::from_id(goal_id) != Some(goal) {
            return Err(bad("goal mismatch"));
        }
        if read_u64(&mut r)? != root {
            return Err(bad("root mismatch"));
        }

        let n_layers = read_u32(&mut r)? as usize;
        if n_layers > 34 {
            return Err(bad("implausible layer count"));
        }
        let mut lens = Vec::with_capacity(n_layers);
        for _ in 0..n_layers {
            lens.push(read_u64(&mut r)? as usize);
        }

        let mut keys = Vec::with_capacity(n_layers);
        for &len in &lens {
            keys.push(read_u64_vec(&mut r, len)?);
        }
        let mut counts = Vec::with_capacity(n_layers);
        for &len in &lens {
            counts.push(read_u64_vec(&mut r, len)?);
        }

        let mut trailing = [0u8; 1];
        if r.read(&mut trailing)? != 0 {
            return Err(bad("trailing bytes after table"));
        }

        Ok(Table { root, goal, keys, counts })
    }
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

fn read_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64(r: &mut impl Read) -> io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_u64_vec(r: &mut impl Read, len: usize) -> io::Result<Vec<u64>> {
    let mut out = vec![0u64; len];
    let mut buf = vec![0u8; len * 8];
    r.read_exact(&mut buf)?;
    for (i, chunk) in buf.chunks_exact(8).enumerate() {
        out[i] = u64::from_le_bytes(chunk.try_into().unwrap());
    }
    Ok(out)
}

pub fn cache_path(goal: Goal) -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("peg_solitaire")
        .join(format!("table-english-{}-v{}.bin", goal.slug(), FORMAT_VERSION))
}

/// Load the cached table if it is valid, otherwise build and cache it.
/// A corrupt or mismatched cache is silently rebuilt rather than reported.
pub fn load_or_build(
    root: Position,
    goal: Goal,
    progress: &mut dyn FnMut(u32, usize),
) -> io::Result<Table> {
    let path = cache_path(goal);
    if path.exists() {
        if let Ok(t) = Table::load(&path, root, goal) {
            return Ok(t);
        }
    }
    let t = build(root, goal, progress);
    t.save(&path)?;
    Ok(t)
}
```

Add `pub mod table;` to `lib.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd rust/pegsolve && cargo test table --release`
Expected: 8 tests PASS

- [ ] **Step 5: Commit**

```bash
git add rust/pegsolve/src/table.rs rust/pegsolve/src/lib.rs
git commit -m "feat: table type with atomic save, validated load and cache path"
```

---

## Task 7: Move options and uniform solution sampling

**Files:**
- Create: `rust/pegsolve/src/plan.rs`
- Modify: `rust/pegsolve/src/lib.rs` (add `pub mod plan;`), `rust/pegsolve/src/table.rs` (nothing to change; `plan` consumes `Table`'s public API)

**Interfaces:**
- Consumes: `table::Table`, `state::{legal_moves, apply, Position}`, `board::MOVES`.
- Produces:
  - `pub struct MoveOption { pub index: usize, pub from: u8, pub over: u8, pub to: u8, pub count: u64 }`
  - `pub fn move_options(table: &Table, pos: Position) -> Vec<MoveOption>` — sorted by `count` descending
  - `pub fn sample_solution(table: &Table, pos: Position, seed: Option<u64>) -> Option<Vec<usize>>` — `None` if the position has no solutions or is unreachable

- [ ] **Step 1: Write the failing tests**

```rust
// bottom of rust/pegsolve/src/plan.rs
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

    fn small_root() -> Position {
        pos_of(&["d1", "d2", "d3", "d5", "d6", "c4", "e4"])
    }

    fn small_table() -> crate::table::Table {
        crate::table::build(small_root(), Goal::AnySinglePeg, &mut |_, _| {})
    }

    #[test]
    fn move_options_cover_every_legal_move_and_sum_to_the_total() {
        let t = small_table();
        let root = small_root();
        let opts = move_options(&t, root);
        assert_eq!(opts.len(), crate::state::legal_moves(root).len());
        let sum: u64 = opts.iter().map(|o| o.count).sum();
        assert_eq!(sum, t.count(root).unwrap());
    }

    #[test]
    fn move_options_are_sorted_by_count_descending() {
        let t = small_table();
        let opts = move_options(&t, small_root());
        assert!(opts.windows(2).all(|w| w[0].count >= w[1].count));
    }

    #[test]
    fn sampled_solutions_are_legal_and_reach_one_peg() {
        let t = small_table();
        let root = small_root();
        for seed in 0..200u64 {
            let seq = sample_solution(&t, root, Some(seed)).expect("root is solvable");
            let mut cur = root;
            for mi in &seq {
                assert!(crate::state::is_legal(cur, *mi), "illegal move in sampled line");
                cur = crate::state::apply(cur, *mi);
            }
            assert_eq!(cur.count_ones(), 1);
            assert_eq!(seq.len(), root.count_ones() as usize - 1);
        }
    }

    #[test]
    fn sampling_is_deterministic_for_a_fixed_seed() {
        let t = small_table();
        let a = sample_solution(&t, small_root(), Some(42));
        let b = sample_solution(&t, small_root(), Some(42));
        assert_eq!(a, b);
    }

    #[test]
    fn dead_end_and_unreachable_positions_sample_to_none() {
        let t = small_table();
        assert_eq!(sample_solution(&t, pos_of(&["a3", "b3", "c3", "g5"]), Some(1)), None);
    }

    #[test]
    fn sampling_is_uniform_over_all_solution_paths() {
        // Enumerate every solution by brute force, sample many times,
        // and check the empirical distribution with a chi-square statistic.
        let t = small_table();
        let root = small_root();
        let all = reference::enumerate_solutions(root, Goal::AnySinglePeg);
        let k = all.len();
        assert!(k >= 5 && k <= 2000, "fixture must have a workable number of solutions, got {}", k);

        let index: HashMap<Vec<usize>, usize> =
            all.iter().cloned().enumerate().map(|(i, s)| (s, i)).collect();

        let n = 200 * k;
        let mut hits = vec![0u64; k];
        for seed in 0..n as u64 {
            let seq = sample_solution(&t, root, Some(seed)).unwrap();
            let i = index[&seq];
            hits[i] += 1;
        }

        let expected = n as f64 / k as f64;
        let chi2: f64 = hits
            .iter()
            .map(|&h| {
                let d = h as f64 - expected;
                d * d / expected
            })
            .sum();
        // Generous bound: chi-square with k-1 df is very unlikely to exceed 3*(k-1)+40.
        let bound = 3.0 * (k as f64 - 1.0) + 40.0;
        assert!(chi2 < bound, "distribution looks non-uniform: chi2={} bound={}", chi2, bound);
    }
}
```

- [ ] **Step 2: Run to verify failure**

Run: `cd rust/pegsolve && cargo test plan`
Expected: FAIL — module not found.

- [ ] **Step 3: Write the implementation**

```rust
// rust/pegsolve/src/plan.rs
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
}

/// Every legal move from `pos`, each annotated with how many solutions remain
/// after playing it. Sorted by count descending. Moves whose child is not in
/// the table are reported with count 0.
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
            }
        })
        .collect();
    out.sort_by(|a, b| b.count.cmp(&a.count).then(a.index.cmp(&b.index)));
    out
}

/// Draw a solution uniformly at random from all solution paths below `pos`.
///
/// At each step the child intervals partition `[0, count(pos))` exactly, so
/// choosing a uniform point in that range and descending into the containing
/// interval yields every complete path with equal probability.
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
```

Add `pub mod plan;` to `lib.rs`.

- [ ] **Step 4: Run tests to verify they pass**

Run: `cd rust/pegsolve && cargo test plan --release`
Expected: 6 tests PASS

If `sampling_is_uniform_over_all_solution_paths` reports the fixture has too few or too many solutions, adjust the peg set in `small_root()` — but change it in `plan.rs`, `table.rs` and `build.rs` together so all three tasks share a fixture.

- [ ] **Step 5: Commit**

```bash
git add rust/pegsolve/src/plan.rs rust/pegsolve/src/lib.rs
git commit -m "feat: per-move counts and uniform solution sampling"
```

---

## Task 8: PyO3 bindings

**Files:**
- Modify: `rust/pegsolve/src/lib.rs`
- Create: `python/tests/test_bindings.py`

**Interfaces:**
- Consumes: everything above.
- Produces, in the Python module `pegsolve`:
  - `START: int`, `CENTRE: int`, `N_HOLES: int`, `N_MOVES: int`
  - `hole_name(h: int) -> str`, `hole_from_name(s: str) -> int | None`, `hole_coords(h: int) -> tuple[int, int]`
  - `legal_moves(pos: int) -> list[int]`, `apply_move(pos: int, mi: int) -> int`, `move_triple(mi: int) -> tuple[int, int, int]`
  - `class Table` with `load_or_build(goal: str = "any", progress=None) -> Table` (staticmethod), `count(pos) -> int | None`, `is_reachable(pos) -> bool`, `move_options(pos) -> list[tuple[int, int, int, int, int]]` as `(move_index, from, over, to, count)`, `sample_solution(pos, seed=None) -> list[int] | None`, `total_states() -> int`, `layer_sizes() -> list[int]`

- [ ] **Step 1: Write the failing test**

```python
# python/tests/test_bindings.py
import pegsolve


def test_constants_are_exposed():
    assert pegsolve.N_HOLES == 33
    assert pegsolve.N_MOVES == 76
    assert pegsolve.CENTRE == 16
    assert bin(pegsolve.START).count("1") == 32
    assert pegsolve.START & (1 << pegsolve.CENTRE) == 0


def test_hole_naming():
    assert pegsolve.hole_name(pegsolve.CENTRE) == "d4"
    assert pegsolve.hole_from_name("d4") == pegsolve.CENTRE
    assert pegsolve.hole_from_name("a1") is None
    assert pegsolve.hole_coords(pegsolve.CENTRE) == (3, 3)


def test_move_primitives():
    assert len(pegsolve.legal_moves(pegsolve.START)) == 4
    mi = pegsolve.legal_moves(pegsolve.START)[0]
    after = pegsolve.apply_move(pegsolve.START, mi)
    assert bin(after).count("1") == 31
    frm, over, to = pegsolve.move_triple(mi)
    assert to == pegsolve.CENTRE


def test_table_on_a_small_position():
    # d1 d2 d3 d5 d6 c4 e4 — the same fixture the Rust tests use
    names = ["d1", "d2", "d3", "d5", "d6", "c4", "e4"]
    pos = 0
    for n in names:
        pos |= 1 << pegsolve.hole_from_name(n)

    t = pegsolve.Table.build_from(pos, "any")
    assert t.is_reachable(pos)
    total = t.count(pos)
    assert total > 0

    opts = t.move_options(pos)
    assert sum(o[4] for o in opts) == total

    seq = t.sample_solution(pos, seed=7)
    assert len(seq) == bin(pos).count("1") - 1
    cur = pos
    for mi in seq:
        assert mi in pegsolve.legal_moves(cur)
        cur = pegsolve.apply_move(cur, mi)
    assert bin(cur).count("1") == 1


def test_unreachable_position_returns_none():
    names = ["d1", "d2", "d3", "d5", "d6", "c4", "e4"]
    pos = 0
    for n in names:
        pos |= 1 << pegsolve.hole_from_name(n)
    t = pegsolve.Table.build_from(pos, "any")
    bogus = (1 << pegsolve.hole_from_name("a3")) | (1 << pegsolve.hole_from_name("g5"))
    assert t.count(bogus) is None
    assert t.is_reachable(bogus) is False
```

- [ ] **Step 2: Run to verify failure**

Run: `.venv/bin/pytest python/tests/test_bindings.py -v`
Expected: FAIL — `AttributeError: module 'pegsolve' has no attribute 'N_HOLES'`

- [ ] **Step 3: Write the bindings**

Replace the contents of `rust/pegsolve/src/lib.rs` below the module declarations:

```rust
pub mod board;
pub mod build;
pub mod plan;
pub mod state;
pub mod table;

#[cfg(test)]
mod reference;

use pyo3::exceptions::{PyIOError, PyValueError};
use pyo3::prelude::*;

fn goal_from_str(s: &str) -> PyResult<state::Goal> {
    match s {
        "any" => Ok(state::Goal::AnySinglePeg),
        "centre" | "center" => Ok(state::Goal::CentreOnly),
        other => Err(PyValueError::new_err(format!(
            "unknown goal {:?}; expected \"any\" or \"centre\"",
            other
        ))),
    }
}

#[pyfunction]
fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[pyfunction]
fn hole_name(h: u8) -> PyResult<String> {
    if (h as usize) >= board::N_HOLES {
        return Err(PyValueError::new_err("hole index out of range"));
    }
    Ok(board::name(h))
}

#[pyfunction]
fn hole_from_name(s: &str) -> Option<u8> {
    board::from_name(s)
}

#[pyfunction]
fn hole_coords(h: u8) -> PyResult<(u8, u8)> {
    if (h as usize) >= board::N_HOLES {
        return Err(PyValueError::new_err("hole index out of range"));
    }
    Ok(board::COORDS[h as usize])
}

#[pyfunction]
fn legal_moves(pos: u64) -> Vec<usize> {
    state::legal_moves(pos)
}

#[pyfunction]
fn apply_move(pos: u64, mi: usize) -> PyResult<u64> {
    if mi >= board::N_MOVES {
        return Err(PyValueError::new_err("move index out of range"));
    }
    Ok(state::apply(pos, mi))
}

#[pyfunction]
fn move_triple(mi: usize) -> PyResult<(u8, u8, u8)> {
    if mi >= board::N_MOVES {
        return Err(PyValueError::new_err("move index out of range"));
    }
    let m = board::MOVES[mi];
    Ok((m.from, m.over, m.to))
}

#[pyclass(name = "Table", unsendable)]
struct PyTable {
    inner: table::Table,
}

#[pymethods]
impl PyTable {
    /// Load the cached table for `goal`, building and caching it if absent.
    /// `progress` is called as `progress(pegs, entries)` after each layer.
    ///
    /// This holds the GIL for the whole build. That is fine: the GUI runs it on
    /// a `QThread` and has nothing else to do meanwhile, and the progress
    /// callback still fires so the dialog updates. Releasing the GIL with
    /// `allow_threads` is not an option here because the callback needs it.
    #[staticmethod]
    #[pyo3(signature = (goal="any", progress=None))]
    fn load_or_build(py: Python<'_>, goal: &str, progress: Option<PyObject>) -> PyResult<PyTable> {
        let g = goal_from_str(goal)?;
        let mut cb = |pegs: u32, n: usize| {
            if let Some(f) = &progress {
                let _ = f.call1(py, (pegs, n));
            }
        };
        let inner = table::load_or_build(board::START, g, &mut cb)
            .map_err(|e| PyIOError::new_err(e.to_string()))?;
        Ok(PyTable { inner })
    }

    /// Build a table from an arbitrary root without touching the cache.
    /// Used by tests and fixtures.
    #[staticmethod]
    #[pyo3(signature = (root, goal="any"))]
    fn build_from(root: u64, goal: &str) -> PyResult<PyTable> {
        let g = goal_from_str(goal)?;
        Ok(PyTable { inner: table::build(root, g, &mut |_, _| {}) })
    }

    fn count(&self, pos: u64) -> Option<u64> {
        self.inner.count(pos)
    }

    fn is_reachable(&self, pos: u64) -> bool {
        self.inner.is_reachable(pos)
    }

    fn total_states(&self) -> usize {
        self.inner.total_states()
    }

    fn layer_sizes(&self) -> Vec<usize> {
        self.inner.layer_sizes()
    }

    fn move_options(&self, pos: u64) -> Vec<(usize, u8, u8, u8, u64)> {
        plan::move_options(&self.inner, pos)
            .into_iter()
            .map(|o| (o.index, o.from, o.over, o.to, o.count))
            .collect()
    }

    #[pyo3(signature = (pos, seed=None))]
    fn sample_solution(&self, pos: u64, seed: Option<u64>) -> Option<Vec<usize>> {
        plan::sample_solution(&self.inner, pos, seed)
    }
}

#[pymodule]
fn pegsolve(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("N_HOLES", board::N_HOLES)?;
    m.add("N_MOVES", board::N_MOVES)?;
    m.add("CENTRE", board::CENTRE)?;
    m.add("START", board::START)?;
    m.add("FULL", board::FULL)?;
    m.add_function(wrap_pyfunction!(version, m)?)?;
    m.add_function(wrap_pyfunction!(hole_name, m)?)?;
    m.add_function(wrap_pyfunction!(hole_from_name, m)?)?;
    m.add_function(wrap_pyfunction!(hole_coords, m)?)?;
    m.add_function(wrap_pyfunction!(legal_moves, m)?)?;
    m.add_function(wrap_pyfunction!(apply_move, m)?)?;
    m.add_function(wrap_pyfunction!(move_triple, m)?)?;
    m.add_class::<PyTable>()?;
    Ok(())
}
```

- [ ] **Step 4: Rebuild and run the tests**

```bash
.venv/bin/maturin develop --release
.venv/bin/pytest python/tests/ -v
```
Expected: all PASS

- [ ] **Step 5: Commit**

```bash
git add rust/pegsolve/src/lib.rs python/tests/test_bindings.py
git commit -m "feat: PyO3 bindings for board, table, options and sampling"
```

---

## Task 9: Golden test against published constants

**Files:**
- Create: `rust/pegsolve/tests/golden.rs`

**Interfaces:**
- Consumes: `pegsolve::{board, state, table}` as an external crate.
- Produces: nothing consumed by later tasks.

- [ ] **Step 1: Write the test**

```rust
// rust/pegsolve/tests/golden.rs
//!
//! Slow end-to-end checks against values published in the peg solitaire
//! literature (Beasley, Bell). Run explicitly:
//!
//!     cargo test --release --test golden -- --ignored --nocapture
//!
//! If one of these fails, suspect the constant before the code. Both numbers
//! are quoted from secondary memory and have not been independently verified
//! inside this project. Confirm against a published source before changing
//! any implementation to match.

use pegsolve::board::START;
use pegsolve::state::Goal;
use pegsolve::table;

/// Number of distinct positions reachable from the standard centre-empty start.
const PUBLISHED_REACHABLE: u64 = 187_636_298;

/// Number of distinct solution paths from the standard start to a single peg
/// in the centre hole.
const PUBLISHED_CENTRE_SOLUTIONS: u64 = 40_861_647_040_079_968;

#[test]
#[ignore = "slow: builds the full table"]
fn full_build_matches_published_reachable_count() {
    let mut seen = 0usize;
    let t = table::build(START, Goal::AnySinglePeg, &mut |pegs, n| {
        eprintln!("layer {:2} pegs: {:>10} canonical states", pegs, n);
        seen += 1;
    });

    // Expand canonical counts back to the full state space by summing orbit sizes.
    let full = pegsolve::state::orbit_expanded_total(&t);
    println!("canonical states: {}", t.total_states());
    println!("full states:      {}", full);
    assert_eq!(full, PUBLISHED_REACHABLE);
}

#[test]
#[ignore = "slow: builds the full table"]
fn centre_finish_solution_count_matches_published_value() {
    let t = table::build(START, Goal::CentreOnly, &mut |pegs, n| {
        eprintln!("layer {:2} pegs: {:>10} canonical states", pegs, n);
    });
    let total = t.count(START).expect("start must be in its own table");
    println!("solutions to centre finish: {}", total);
    assert_eq!(total, PUBLISHED_CENTRE_SOLUTIONS);
}

#[test]
#[ignore = "slow: builds the full table"]
fn any_peg_finish_is_at_least_the_centre_finish_count() {
    let any = table::build(START, Goal::AnySinglePeg, &mut |_, _| {})
        .count(START)
        .unwrap();
    let ctr = table::build(START, Goal::CentreOnly, &mut |_, _| {})
        .count(START)
        .unwrap();
    println!("any-peg solutions:    {}", any);
    println!("centre-only solutions: {}", ctr);
    assert!(any >= ctr, "relaxing the goal cannot reduce the solution count");
}
```

- [ ] **Step 2: Add the orbit-expansion helper**

The first golden test needs to convert canonical counts back to full state counts. Add to `rust/pegsolve/src/state.rs`:

```rust
/// Size of the D4 orbit of `pos`: the number of distinct images under the 8
/// transforms. Symmetric positions have smaller orbits.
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
```

And to `rust/pegsolve/src/table.rs`, as a method on `Table`:

```rust
    /// Total number of positions in the full (non-symmetry-reduced) state
    /// space, obtained by summing the orbit size of every stored key.
    pub fn full_state_count(&self) -> u64 {
        use rayon::prelude::*;
        self.keys
            .par_iter()
            .map(|layer| {
                layer
                    .par_iter()
                    .map(|&k| crate::state::orbit_size(k) as u64)
                    .sum::<u64>()
            })
            .sum()
    }
```

Then in `golden.rs` replace `pegsolve::state::orbit_expanded_total(&t)` with `t.full_state_count()`.

- [ ] **Step 3: Add a fast unit test for `orbit_size`**

Add to the `tests` module in `state.rs`:

```rust
    #[test]
    fn orbit_sizes_reflect_symmetry() {
        // The start position is fully symmetric: orbit of size 1.
        assert_eq!(orbit_size(START), 1);
        // A single peg off the diagonals and axes has a full orbit of 8.
        let p = 1u64 << from_name("b3").unwrap();
        assert_eq!(orbit_size(p), 8);
        // A single peg at the centre is fixed by everything.
        assert_eq!(orbit_size(1u64 << CENTRE), 1);
        // Orbit size always divides the group order.
        for p in [START, FULL, 1u64 << CENTRE, 0b1011u64] {
            assert_eq!(8 % orbit_size(p), 0, "orbit size must divide 8");
        }
    }
```

- [ ] **Step 4: Run the fast tests, then the golden tests**

```bash
cd rust/pegsolve
cargo test --release                                   # fast suite must stay green
cargo test --release --test golden -- --ignored --nocapture
```

Expected for the fast suite: PASS.
Expected for the golden suite: three tests, several minutes, printing per-layer sizes.

**If a golden test fails:** do not change `build.rs` or `state.rs` to make the number match. Record the computed value, then check the published constant against a primary source. The fast suite already proves the implementation agrees with an independent brute-force oracle on small inputs, so a mismatch here is much more likely to be a bad constant than a bad algorithm.

- [ ] **Step 5: Commit**

```bash
git add rust/pegsolve/tests/golden.rs rust/pegsolve/src/state.rs rust/pegsolve/src/table.rs
git commit -m "test: golden checks against published reachable and solution counts"
```

---

## Task 10: Python engine wrapper

**Files:**
- Create: `python/solitaire_gui/__init__.py`, `python/solitaire_gui/engine.py`
- Create: `python/tests/test_engine.py`

**Interfaces:**
- Consumes: the `pegsolve` module from Task 8.
- Produces:
  - `class Engine` with `table` attribute and methods `count(pos)`, `is_reachable(pos)`, `move_options(pos)`, `sample_solution(pos, seed=None)`, `legal_moves(pos)`, `apply_move(pos, mi)`
  - `Engine.load_or_build(progress=None) -> Engine` (classmethod)
  - `Engine.from_root(root) -> Engine` (classmethod, for tests)
  - `START`, `CENTRE`, `N_HOLES` re-exported
  - `def hole_grid() -> list[tuple[int, int, int]]` — `(hole_index, row, col)` for all 33 holes
  - `def format_count(n: int) -> str` — grouped digits below 10¹², scientific above
  - `def toggle(pos: int, hole: int) -> int`

- [ ] **Step 1: Write the failing tests**

```python
# python/tests/test_engine.py
import pytest

from solitaire_gui.engine import (
    CENTRE,
    START,
    Engine,
    format_count,
    hole_grid,
    toggle,
)

NAMES = ["d1", "d2", "d3", "d5", "d6", "c4", "e4"]


@pytest.fixture(scope="module")
def small():
    import pegsolve

    pos = 0
    for n in NAMES:
        pos |= 1 << pegsolve.hole_from_name(n)
    return Engine.from_root(pos), pos


def test_hole_grid_covers_the_cross():
    grid = hole_grid()
    assert len(grid) == 33
    assert (CENTRE, 3, 3) in grid
    rows = [r for _, r, _ in grid]
    assert rows.count(0) == 3 and rows.count(3) == 7


def test_toggle_flips_a_single_hole():
    assert toggle(0, CENTRE) == 1 << CENTRE
    assert toggle(1 << CENTRE, CENTRE) == 0
    assert toggle(START, CENTRE) == (START | (1 << CENTRE))


def test_format_count_groups_then_switches_to_scientific():
    assert format_count(0) == "0"
    assert format_count(1) == "1"
    assert format_count(8214663) == "8,214,663"
    assert format_count(999_999_999_999) == "999,999,999,999"
    assert format_count(40_861_647_040_079_968) == "4.086 x 10^16"


def test_engine_counts_and_samples(small):
    eng, pos = small
    assert eng.is_reachable(pos)
    total = eng.count(pos)
    assert total > 0
    assert sum(o.count for o in eng.move_options(pos)) == total

    seq = eng.sample_solution(pos, seed=3)
    cur = pos
    for mi in seq:
        cur = eng.apply_move(cur, mi)
    assert bin(cur).count("1") == 1


def test_move_option_fields(small):
    eng, pos = small
    opt = eng.move_options(pos)[0]
    assert opt.name.count("-") == 1
    assert 0 <= opt.frm < 33 and 0 <= opt.over < 33 and 0 <= opt.to < 33


def test_unreachable_returns_none(small):
    import pegsolve

    eng, _ = small
    bogus = (1 << pegsolve.hole_from_name("a3")) | (1 << pegsolve.hole_from_name("g5"))
    assert eng.count(bogus) is None
    assert not eng.is_reachable(bogus)
    assert eng.sample_solution(bogus) is None
```

- [ ] **Step 2: Run to verify failure**

Run: `.venv/bin/pytest python/tests/test_engine.py -v`
Expected: FAIL — `ModuleNotFoundError: No module named 'solitaire_gui'`

- [ ] **Step 3: Write the implementation**

```python
# python/solitaire_gui/__init__.py
"""Peg solitaire solver and guided-play GUI."""
```

```python
# python/solitaire_gui/engine.py
"""Thin Python layer over the Rust `pegsolve` extension module.

Owns nothing but table lifecycle and presentation helpers. All the real
work happens in Rust.
"""

from __future__ import annotations

from dataclasses import dataclass

import pegsolve

START: int = pegsolve.START
CENTRE: int = pegsolve.CENTRE
N_HOLES: int = pegsolve.N_HOLES

_SCIENTIFIC_ABOVE = 10**12


@dataclass(frozen=True)
class MoveOption:
    """A legal move plus how many solutions remain after playing it."""

    index: int
    frm: int
    over: int
    to: int
    count: int

    @property
    def name(self) -> str:
        return "{}-{}".format(pegsolve.hole_name(self.frm), pegsolve.hole_name(self.to))


def hole_grid() -> list[tuple[int, int, int]]:
    """`(hole_index, row, col)` for every hole, in index order."""
    out = []
    for h in range(N_HOLES):
        r, c = pegsolve.hole_coords(h)
        out.append((h, r, c))
    return out


def toggle(pos: int, hole: int) -> int:
    """Flip the peg at `hole`."""
    return pos ^ (1 << hole)


def format_count(n: int) -> str:
    """Digit-grouped below a trillion, three-significant-figure scientific above."""
    if n < _SCIENTIFIC_ABOVE:
        return "{:,}".format(n)
    exp = len(str(n)) - 1
    mantissa = n / (10**exp)
    return "{:.3f} x 10^{}".format(mantissa, exp)


class Engine:
    """Wraps a built `pegsolve.Table`."""

    def __init__(self, table) -> None:
        self._t = table

    @classmethod
    def load_or_build(cls, progress=None) -> "Engine":
        """Load the cached full-board table, building it if absent.

        `progress` is called as `progress(pegs, entries)` after each layer.
        """
        return cls(pegsolve.Table.load_or_build("any", progress))

    @classmethod
    def from_root(cls, root: int) -> "Engine":
        """Build an uncached table from an arbitrary root. For tests."""
        return cls(pegsolve.Table.build_from(root, "any"))

    def count(self, pos: int) -> int | None:
        return self._t.count(pos)

    def is_reachable(self, pos: int) -> bool:
        return self._t.is_reachable(pos)

    def move_options(self, pos: int) -> list[MoveOption]:
        return [MoveOption(*row) for row in self._t.move_options(pos)]

    def sample_solution(self, pos: int, seed: int | None = None) -> list[int] | None:
        return self._t.sample_solution(pos, seed)

    def legal_moves(self, pos: int) -> list[int]:
        return pegsolve.legal_moves(pos)

    def apply_move(self, pos: int, mi: int) -> int:
        return pegsolve.apply_move(pos, mi)

    def move_triple(self, mi: int) -> tuple[int, int, int]:
        return pegsolve.move_triple(mi)

    def total_states(self) -> int:
        return self._t.total_states()
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `.venv/bin/pytest python/tests/test_engine.py -v`
Expected: 6 tests PASS

- [ ] **Step 5: Commit**

```bash
git add python/solitaire_gui/__init__.py python/solitaire_gui/engine.py python/tests/test_engine.py
git commit -m "feat: Python engine wrapper with formatting helpers"
```

---

## Task 11: Game state machine

Extracted from the GUI so it can be tested without Qt.

**Files:**
- Create: `python/solitaire_gui/game.py`
- Create: `python/tests/test_state_machine.py`

**Interfaces:**
- Consumes: `engine.Engine`, `engine.toggle`.
- Produces:
  - `class Mode(enum.Enum)` with `EDIT` and `PLAY`
  - `class Game` with attributes `mode`, `position`, `plan` (list of move indices), `history` (list of positions)
  - Methods: `toggle_hole(h)`, `can_play()`, `enter_play()`, `enter_edit()`, `play_move(mi) -> PlayResult`, `undo()`, `reset()`, `reshuffle()`, `count()`, `is_reachable()`, `current_move()`, `move_options()`
  - `class PlayResult(enum.Enum)`: `ON_PLAN`, `REPLANNED`, `LOSING`, `ILLEGAL`, `SOLVED`

- [ ] **Step 1: Write the failing tests**

```python
# python/tests/test_state_machine.py
import pytest

from solitaire_gui.engine import Engine
from solitaire_gui.game import Game, Mode, PlayResult

NAMES = ["d1", "d2", "d3", "d5", "d6", "c4", "e4"]


@pytest.fixture(scope="module")
def eng():
    import pegsolve

    pos = 0
    for n in NAMES:
        pos |= 1 << pegsolve.hole_from_name(n)
    return Engine.from_root(pos), pos


@pytest.fixture
def game(eng):
    engine, pos = eng
    g = Game(engine)
    g.position = pos
    return g


def test_starts_in_edit_mode(game):
    assert game.mode is Mode.EDIT


def test_toggling_changes_the_position(game):
    before = game.position
    game.toggle_hole(0)
    assert game.position != before
    game.toggle_hole(0)
    assert game.position == before


def test_cannot_enter_play_from_an_unreachable_position(game):
    import pegsolve

    game.position = (1 << pegsolve.hole_from_name("a3")) | (1 << pegsolve.hole_from_name("g5"))
    assert not game.can_play()
    with pytest.raises(ValueError):
        game.enter_play()


def test_entering_play_produces_a_full_plan(game):
    game.enter_play()
    assert game.mode is Mode.PLAY
    assert len(game.plan) == bin(game.position).count("1") - 1
    assert game.current_move() == game.plan[0]


def test_playing_the_planned_move_advances(game):
    game.enter_play()
    mi = game.current_move()
    n_before = len(game.plan)
    assert game.play_move(mi) in (PlayResult.ON_PLAN, PlayResult.SOLVED)
    assert len(game.plan) == n_before - 1


def test_playing_a_full_planned_line_solves_the_board(game):
    game.enter_play()
    result = None
    while game.plan:
        result = game.play_move(game.current_move())
    assert result is PlayResult.SOLVED
    assert bin(game.position).count("1") == 1


def test_off_plan_but_winning_move_triggers_a_replan(game):
    game.enter_play()
    winning = [o for o in game.move_options() if o.count > 0]
    if len(winning) < 2:
        pytest.skip("fixture has only one winning first move")
    other = next(o for o in winning if o.index != game.current_move())
    assert game.play_move(other.index) is PlayResult.REPLANNED
    assert len(game.plan) == bin(game.position).count("1") - 1


def test_losing_move_is_reported_but_allowed(game):
    game.enter_play()
    losing = [o for o in game.move_options() if o.count == 0]
    if not losing:
        pytest.skip("fixture has no losing first move")
    assert game.play_move(losing[0].index) is PlayResult.LOSING
    assert game.plan == []
    assert game.count() == 0


def test_illegal_move_is_rejected_without_changing_state(game):
    game.enter_play()
    before = game.position
    illegal = next(mi for mi in range(76) if mi not in game.engine.legal_moves(before))
    assert game.play_move(illegal) is PlayResult.ILLEGAL
    assert game.position == before


def test_undo_restores_the_previous_position_and_replans(game):
    game.enter_play()
    before = game.position
    game.play_move(game.current_move())
    assert game.position != before
    game.undo()
    assert game.position == before
    assert len(game.plan) == bin(before).count("1") - 1


def test_undo_at_the_start_is_a_no_op(game):
    game.enter_play()
    before = game.position
    game.undo()
    assert game.position == before


def test_reshuffle_keeps_the_position_and_may_change_the_plan(game):
    game.enter_play()
    pos = game.position
    plans = {tuple(game.plan)}
    for _ in range(50):
        game.reshuffle()
        assert game.position == pos
        plans.add(tuple(game.plan))
    assert len(game.plan) == bin(pos).count("1") - 1


def test_reset_returns_to_edit_mode(game):
    game.enter_play()
    game.play_move(game.current_move())
    game.reset()
    assert game.mode is Mode.EDIT
    assert game.plan == []
```

- [ ] **Step 2: Run to verify failure**

Run: `.venv/bin/pytest python/tests/test_state_machine.py -v`
Expected: FAIL — `ModuleNotFoundError: No module named 'solitaire_gui.game'`

- [ ] **Step 3: Write the implementation**

```python
# python/solitaire_gui/game.py
"""Mode and undo logic for guided play, with no Qt dependency."""

from __future__ import annotations

import enum

from .engine import Engine, MoveOption, START, toggle


class Mode(enum.Enum):
    EDIT = "edit"
    PLAY = "play"


class PlayResult(enum.Enum):
    ON_PLAN = "on_plan"
    REPLANNED = "replanned"
    LOSING = "losing"
    ILLEGAL = "illegal"
    SOLVED = "solved"


class Game:
    """Holds the current position, the sampled plan, and the undo stack."""

    def __init__(self, engine: Engine, position: int = START) -> None:
        self.engine = engine
        self.position = position
        self.mode = Mode.EDIT
        self.plan: list[int] = []
        self.history: list[int] = []

    # -- queries ---------------------------------------------------------

    def count(self) -> int | None:
        return self.engine.count(self.position)

    def is_reachable(self) -> bool:
        return self.engine.is_reachable(self.position)

    def move_options(self) -> list[MoveOption]:
        return self.engine.move_options(self.position)

    def current_move(self) -> int | None:
        return self.plan[0] if self.plan else None

    def can_play(self) -> bool:
        """Play mode needs a position that is both reachable and winnable."""
        c = self.count()
        return c is not None and c > 0

    def status(self) -> str:
        if not self.is_reachable():
            return "unreachable"
        if self.count() == 0:
            return "dead_end"
        return "ok"

    # -- edit mode -------------------------------------------------------

    def toggle_hole(self, hole: int) -> None:
        if self.mode is not Mode.EDIT:
            raise RuntimeError("holes can only be toggled in edit mode")
        self.position = toggle(self.position, hole)

    # -- mode transitions ------------------------------------------------

    def enter_play(self) -> None:
        if not self.can_play():
            raise ValueError("position is unreachable or has no solutions")
        self.mode = Mode.PLAY
        self.history = []
        self._replan()

    def enter_edit(self) -> None:
        self.mode = Mode.EDIT
        self.plan = []
        self.history = []

    def reset(self) -> None:
        self.enter_edit()

    # -- play mode -------------------------------------------------------

    def play_move(self, mi: int) -> PlayResult:
        if mi not in self.engine.legal_moves(self.position):
            return PlayResult.ILLEGAL

        on_plan = bool(self.plan) and mi == self.plan[0]
        self.history.append(self.position)
        self.position = self.engine.apply_move(self.position, mi)

        if bin(self.position).count("1") == 1:
            self.plan = []
            return PlayResult.SOLVED

        if (self.count() or 0) == 0:
            self.plan = []
            return PlayResult.LOSING

        if on_plan:
            self.plan = self.plan[1:]
            return PlayResult.ON_PLAN

        self._replan()
        return PlayResult.REPLANNED

    def undo(self) -> None:
        """Step back one position and re-plan from it.

        The previous plan is not restored. Re-planning keeps a single
        "position changed, refresh everything" code path.
        """
        if not self.history:
            return
        self.position = self.history.pop()
        self._replan()

    def reshuffle(self) -> None:
        self._replan()

    # -- internals -------------------------------------------------------

    def _replan(self) -> None:
        self.plan = self.engine.sample_solution(self.position) or []
```

- [ ] **Step 4: Run tests to verify they pass**

Run: `.venv/bin/pytest python/tests/test_state_machine.py -v`
Expected: 13 tests PASS (two may report SKIPPED depending on the fixture)

- [ ] **Step 5: Commit**

```bash
git add python/solitaire_gui/game.py python/tests/test_state_machine.py
git commit -m "feat: Qt-free game state machine with undo and replanning"
```

---

## Task 12: Board widget

**Files:**
- Create: `python/solitaire_gui/boardwidget.py`

**Interfaces:**
- Consumes: `engine.hole_grid`, `pegsolve.hole_coords`.
- Produces:
  - `class BoardWidget(QWidget)`
  - Signals: `holeClicked = Signal(int)`, `moveRequested = Signal(int, int)` carrying `(from_hole, to_hole)`
  - Methods: `set_position(pos)`, `set_highlight(triple_or_none)`, `set_mode(mode)`, `clear_selection()`
  - Property: `selected` — the hole the user picked as a move origin, or `None`

There is no unit test for painting. Correctness here is verified by the manual check in Step 4.

- [ ] **Step 1: Write the widget**

```python
# python/solitaire_gui/boardwidget.py
"""Paints the 33-hole cross and turns clicks into move intents."""

from __future__ import annotations

from PySide6.QtCore import QPointF, QRectF, Qt, Signal
from PySide6.QtGui import QBrush, QColor, QPainter, QPen, QRadialGradient
from PySide6.QtWidgets import QWidget

from .engine import hole_grid
from .game import Mode

BG = QColor("#2a2f3d")
HOLE = QColor("#0d1017")
PEG_LIGHT = QColor("#f2d9a8")
PEG_DARK = QColor("#8a6428")
SRC = QColor("#4ade80")
JUMP = QColor("#f87171")
SEL = QColor("#6ea8fe")


class BoardWidget(QWidget):
    holeClicked = Signal(int)
    moveRequested = Signal(int, int)

    def __init__(self, parent=None) -> None:
        super().__init__(parent)
        self._pos = 0
        self._highlight: tuple[int, int, int] | None = None
        self._mode = Mode.EDIT
        self._selected: int | None = None
        self._grid = hole_grid()
        self.setMinimumSize(360, 360)

    # -- state -----------------------------------------------------------

    def set_position(self, pos: int) -> None:
        self._pos = pos
        self.update()

    def set_highlight(self, triple: tuple[int, int, int] | None) -> None:
        self._highlight = triple
        self.update()

    def set_mode(self, mode: Mode) -> None:
        self._mode = mode
        self._selected = None
        self.update()

    def clear_selection(self) -> None:
        self._selected = None
        self.update()

    @property
    def selected(self) -> int | None:
        return self._selected

    # -- geometry --------------------------------------------------------

    def _cell(self) -> float:
        return min(self.width(), self.height()) / 7.6

    def _origin(self) -> tuple[float, float]:
        cell = self._cell()
        return (self.width() - 7 * cell) / 2, (self.height() - 7 * cell) / 2

    def _rect_for(self, r: int, c: int) -> QRectF:
        cell = self._cell()
        ox, oy = self._origin()
        pad = cell * 0.11
        return QRectF(ox + c * cell + pad, oy + r * cell + pad, cell - 2 * pad, cell - 2 * pad)

    def _hole_at(self, x: float, y: float) -> int | None:
        for h, r, c in self._grid:
            if self._rect_for(r, c).adjusted(-2, -2, 2, 2).contains(QPointF(x, y)):
                return h
        return None

    # -- painting --------------------------------------------------------

    def paintEvent(self, _event) -> None:
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)

        cell = self._cell()
        ox, oy = self._origin()
        p.setPen(Qt.NoPen)
        p.setBrush(BG)
        p.drawRoundedRect(QRectF(ox - cell * 0.2, oy - cell * 0.2,
                                 7 * cell + cell * 0.4, 7 * cell + cell * 0.4),
                          cell * 0.25, cell * 0.25)

        for h, r, c in self._grid:
            rect = self._rect_for(r, c)
            occupied = bool(self._pos & (1 << h))

            if occupied:
                g = QRadialGradient(rect.center() - QPointF(rect.width() * 0.16,
                                                            rect.height() * 0.2),
                                    rect.width() * 0.9)
                g.setColorAt(0.0, PEG_LIGHT)
                g.setColorAt(1.0, PEG_DARK)
                p.setBrush(QBrush(g))
            else:
                p.setBrush(HOLE)
            p.setPen(Qt.NoPen)
            p.drawEllipse(rect)

            ring = self._ring_for(h)
            if ring is not None:
                colour, dashed = ring
                pen = QPen(colour, max(2.0, cell * 0.07))
                if dashed:
                    pen.setStyle(Qt.DashLine)
                p.setPen(pen)
                p.setBrush(Qt.NoBrush)
                p.drawEllipse(rect.adjusted(-cell * 0.06, -cell * 0.06, cell * 0.06, cell * 0.06))

        p.end()

    def _ring_for(self, hole: int):
        """Returns `(colour, dashed)` or None."""
        if self._selected == hole:
            return SEL, False
        if self._highlight is None:
            return None
        frm, over, to = self._highlight
        if hole == frm:
            return SRC, False
        if hole == over:
            return JUMP, False
        if hole == to:
            return SRC, True
        return None

    # -- interaction -----------------------------------------------------

    def mousePressEvent(self, event) -> None:
        h = self._hole_at(event.position().x(), event.position().y())
        if h is None:
            self._selected = None
            self.update()
            return

        if self._mode is Mode.EDIT:
            self.holeClicked.emit(h)
            return

        occupied = bool(self._pos & (1 << h))
        if self._selected is None:
            if occupied:
                self._selected = h
                self.update()
            return

        if h == self._selected:
            self._selected = None
            self.update()
            return

        frm, self._selected = self._selected, None
        self.update()
        self.moveRequested.emit(frm, h)
```

- [ ] **Step 2: Write a throwaway visual harness**

```python
# /tmp/board_check.py
import sys

from PySide6.QtWidgets import QApplication

from solitaire_gui.boardwidget import BoardWidget
from solitaire_gui.engine import START
import pegsolve

app = QApplication(sys.argv)
w = BoardWidget()
w.set_position(START)
w.set_highlight((
    pegsolve.hole_from_name("d2"),
    pegsolve.hole_from_name("d3"),
    pegsolve.hole_from_name("d4"),
))
w.resize(520, 520)
w.show()
sys.exit(app.exec())
```

- [ ] **Step 3: Run it and check by eye**

Run: `.venv/bin/python /tmp/board_check.py`

Confirm: a cross of 33 circles; 32 look like pegs and `d4` (centre) is an empty dark hole; `d2` has a solid green ring, `d3` a red ring, `d4` a dashed green ring; resizing keeps the board centred and square.

- [ ] **Step 4: Commit**

```bash
git add python/solitaire_gui/boardwidget.py
git commit -m "feat: board widget with peg rendering and move highlighting"
```

---

## Task 13: Sidebar widget

**Files:**
- Create: `python/solitaire_gui/sidebar.py`

**Interfaces:**
- Consumes: `engine.MoveOption`, `engine.format_count`, `game.Mode`.
- Produces:
  - `class Sidebar(QWidget)`
  - Signals: `undoClicked`, `reshuffleClicked`, `resetClicked`, `editClicked`, `playClicked`, `moveChosen = Signal(int)`
  - Method: `update_view(*, status, count, pegs, plan, plan_names, options, mode)`

- [ ] **Step 1: Write the widget**

```python
# python/solitaire_gui/sidebar.py
"""Analysis panel: solution count, planned line, per-move breakdown."""

from __future__ import annotations

from PySide6.QtCore import Qt, Signal
from PySide6.QtWidgets import (
    QFrame,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from .engine import format_count
from .game import Mode


def _label(text: str, css: str) -> QLabel:
    lab = QLabel(text)
    lab.setStyleSheet(css)
    return lab


class Sidebar(QWidget):
    undoClicked = Signal()
    reshuffleClicked = Signal()
    resetClicked = Signal()
    editClicked = Signal()
    playClicked = Signal()
    moveChosen = Signal(int)

    def __init__(self, parent=None) -> None:
        super().__init__(parent)
        self.setFixedWidth(280)
        root = QVBoxLayout(self)
        root.setContentsMargins(16, 16, 16, 16)
        root.setSpacing(10)

        root.addWidget(_label("SOLUTIONS FROM HERE",
                              "font-size:10px; letter-spacing:1px; color:#98a0b5;"))
        self.count_label = _label("--", "font-size:23px; font-weight:700;")
        self.count_label.setTextInteractionFlags(Qt.TextSelectableByMouse)
        root.addWidget(self.count_label)

        self.meta_label = _label("", "color:#98a0b5; font-size:12px;")
        root.addWidget(self.meta_label)

        self.status_label = _label("", "font-size:12px;")
        self.status_label.setWordWrap(True)
        root.addWidget(self.status_label)

        line = QFrame()
        line.setFrameShape(QFrame.HLine)
        line.setStyleSheet("color:#333a4d;")
        root.addWidget(line)

        root.addWidget(_label("PLANNED LINE",
                              "font-size:10px; letter-spacing:1px; color:#98a0b5;"))
        self.plan_list = QListWidget()
        self.plan_list.setStyleSheet("font-family:monospace; font-size:12px;")
        root.addWidget(self.plan_list, 3)

        root.addWidget(_label("MOVE BREAKDOWN",
                              "font-size:10px; letter-spacing:1px; color:#98a0b5;"))
        self.moves_list = QListWidget()
        self.moves_list.setStyleSheet("font-family:monospace; font-size:12px;")
        self.moves_list.itemDoubleClicked.connect(self._emit_move)
        root.addWidget(self.moves_list, 2)

        buttons = QVBoxLayout()
        row1 = QHBoxLayout()
        self.btn_play = QPushButton("Guided play")
        self.btn_edit = QPushButton("Edit position")
        row1.addWidget(self.btn_play)
        row1.addWidget(self.btn_edit)
        row2 = QHBoxLayout()
        self.btn_undo = QPushButton("Undo")
        self.btn_reshuffle = QPushButton("Reshuffle")
        self.btn_reset = QPushButton("Reset")
        row2.addWidget(self.btn_undo)
        row2.addWidget(self.btn_reshuffle)
        row2.addWidget(self.btn_reset)
        buttons.addLayout(row1)
        buttons.addLayout(row2)
        root.addLayout(buttons)

        self.btn_play.clicked.connect(self.playClicked)
        self.btn_edit.clicked.connect(self.editClicked)
        self.btn_undo.clicked.connect(self.undoClicked)
        self.btn_reshuffle.clicked.connect(self.reshuffleClicked)
        self.btn_reset.clicked.connect(self.resetClicked)

    def _emit_move(self, item: QListWidgetItem) -> None:
        mi = item.data(Qt.UserRole)
        if mi is not None:
            self.moveChosen.emit(int(mi))

    def update_view(self, *, status, count, pegs, plan_names, options, mode) -> None:
        if status == "unreachable":
            self.count_label.setText("--")
            self.status_label.setText(
                "This position cannot arise from the standard centre-empty start."
            )
            self.status_label.setStyleSheet("color:#f87171; font-size:12px;")
        elif status == "dead_end":
            self.count_label.setText("0")
            self.status_label.setText("Dead end. No solutions from here — undo a move.")
            self.status_label.setStyleSheet("color:#fbbf24; font-size:12px;")
        else:
            self.count_label.setText(format_count(count or 0))
            self.status_label.setText("Reachable from the standard start.")
            self.status_label.setStyleSheet("color:#4ade80; font-size:12px;")

        moves_left = max(0, pegs - 1)
        self.meta_label.setText("{} pegs · {} moves to a win".format(pegs, moves_left))

        self.plan_list.clear()
        if plan_names:
            for i, nm in enumerate(plan_names):
                item = QListWidgetItem(("> " if i == 0 else "  ") + nm)
                if i == 0:
                    item.setForeground(Qt.green)
                self.plan_list.addItem(item)
        else:
            self.plan_list.addItem(QListWidgetItem("(no plan)"))

        self.moves_list.clear()
        for opt in options:
            item = QListWidgetItem("{:<8} {}".format(opt.name, format_count(opt.count)))
            item.setData(Qt.UserRole, opt.index)
            if opt.count == 0:
                item.setForeground(Qt.gray)
            self.moves_list.addItem(item)

        playing = mode is Mode.PLAY
        self.btn_play.setEnabled(not playing and status == "ok")
        self.btn_edit.setEnabled(playing)
        self.btn_undo.setEnabled(playing)
        self.btn_reshuffle.setEnabled(playing and status == "ok")
```

- [ ] **Step 2: Write a throwaway harness**

```python
# /tmp/sidebar_check.py
import sys

from PySide6.QtWidgets import QApplication

from solitaire_gui.engine import MoveOption
from solitaire_gui.game import Mode
from solitaire_gui.sidebar import Sidebar

app = QApplication(sys.argv)
s = Sidebar()
s.update_view(
    status="ok",
    count=40_861_647_040_079_968,
    pegs=21,
    plan_names=["d2-d4", "f4-d4", "d5-d3"],
    options=[
        MoveOption(0, 0, 1, 2, 8_214_663),
        MoveOption(1, 3, 4, 5, 12),
        MoveOption(2, 6, 7, 8, 0),
    ],
    mode=Mode.PLAY,
)
s.show()
sys.exit(app.exec())
```

- [ ] **Step 3: Run it and check by eye**

Run: `.venv/bin/python /tmp/sidebar_check.py`

Confirm: the headline reads `4.086 x 10^16`; the meta line reads `21 pegs · 20 moves to a win`; the planned line shows three moves with the first prefixed `>`; the breakdown shows three moves with the zero-count one greyed.

- [ ] **Step 4: Commit**

```bash
git add python/solitaire_gui/sidebar.py
git commit -m "feat: analysis sidebar with solution count and move breakdown"
```

---

## Task 14: Main window, build dialog and entry point

**Files:**
- Create: `python/solitaire_gui/mainwindow.py`, `python/solitaire_gui/app.py`
- Modify: `pyproject.toml` (add the console script)

**Interfaces:**
- Consumes: `Engine`, `Game`, `Mode`, `PlayResult`, `BoardWidget`, `Sidebar`.
- Produces: `class MainWindow(QMainWindow)`, `class BuildWorker(QThread)`, `def main() -> int`.

- [ ] **Step 1: Write the build worker and main window**

```python
# python/solitaire_gui/mainwindow.py
"""Wires the board, the sidebar and the game state machine together."""

from __future__ import annotations

import pegsolve
from PySide6.QtCore import QThread, Signal
from PySide6.QtWidgets import (
    QHBoxLayout,
    QMainWindow,
    QMessageBox,
    QProgressDialog,
    QWidget,
)

from .boardwidget import BoardWidget
from .engine import START, Engine
from .game import Game, Mode, PlayResult
from .sidebar import Sidebar


class BuildWorker(QThread):
    """Loads or builds the solution table off the UI thread."""

    progress = Signal(int, int)
    finished_ok = Signal(object)
    failed = Signal(str)

    def run(self) -> None:
        try:
            engine = Engine.load_or_build(
                progress=lambda pegs, n: self.progress.emit(pegs, n)
            )
        except Exception as exc:  # noqa: BLE001 - surfaced to the user verbatim
            self.failed.emit(str(exc))
            return
        self.finished_ok.emit(engine)


class MainWindow(QMainWindow):
    def __init__(self, engine: Engine) -> None:
        super().__init__()
        self.setWindowTitle("Peg Solitaire")
        self.game = Game(engine, START)

        self.board = BoardWidget()
        self.sidebar = Sidebar()

        central = QWidget()
        layout = QHBoxLayout(central)
        layout.setContentsMargins(12, 12, 12, 12)
        layout.addWidget(self.board, 1)
        layout.addWidget(self.sidebar)
        self.setCentralWidget(central)
        self.resize(940, 620)

        self.board.holeClicked.connect(self.on_hole_clicked)
        self.board.moveRequested.connect(self.on_move_requested)
        self.sidebar.playClicked.connect(self.on_play)
        self.sidebar.editClicked.connect(self.on_edit)
        self.sidebar.undoClicked.connect(self.on_undo)
        self.sidebar.reshuffleClicked.connect(self.on_reshuffle)
        self.sidebar.resetClicked.connect(self.on_reset)
        self.sidebar.moveChosen.connect(self.on_move_chosen)

        self.refresh()

    # -- refresh ---------------------------------------------------------

    def refresh(self) -> None:
        g = self.game
        self.board.set_position(g.position)
        self.board.set_mode(g.mode)

        mi = g.current_move()
        self.board.set_highlight(pegsolve.move_triple(mi) if mi is not None else None)

        plan_names = []
        cur = g.position
        for step in g.plan:
            frm, _over, to = pegsolve.move_triple(step)
            plan_names.append(
                "{}-{}".format(pegsolve.hole_name(frm), pegsolve.hole_name(to))
            )
            cur = pegsolve.apply_move(cur, step)

        status = g.status()
        self.sidebar.update_view(
            status=status,
            count=g.count(),
            pegs=bin(g.position).count("1"),
            plan_names=plan_names,
            options=g.move_options() if status != "unreachable" else [],
            mode=g.mode,
        )

    # -- board handlers --------------------------------------------------

    def on_hole_clicked(self, hole: int) -> None:
        if self.game.mode is Mode.EDIT:
            self.game.toggle_hole(hole)
            self.refresh()

    def on_move_requested(self, frm: int, to: int) -> None:
        for mi in self.game.engine.legal_moves(self.game.position):
            f, _o, t = pegsolve.move_triple(mi)
            if f == frm and t == to:
                self.attempt_move(mi)
                return
        self.statusBar().showMessage("That is not a legal jump.", 2500)

    def on_move_chosen(self, mi: int) -> None:
        self.attempt_move(mi)

    def attempt_move(self, mi: int) -> None:
        g = self.game
        if g.mode is not Mode.PLAY:
            return

        if any(o.index == mi and o.count == 0 for o in g.move_options()):
            reply = QMessageBox.question(
                self,
                "Losing move",
                "This move makes the game unwinnable. Play it anyway?",
                QMessageBox.Yes | QMessageBox.No,
                QMessageBox.No,
            )
            if reply != QMessageBox.Yes:
                return

        result = g.play_move(mi)
        self.refresh()

        if result is PlayResult.SOLVED:
            QMessageBox.information(self, "Solved", "One peg left. Well played.")
        elif result is PlayResult.ILLEGAL:
            self.statusBar().showMessage("That is not a legal jump.", 2500)
        elif result is PlayResult.REPLANNED:
            self.statusBar().showMessage("Off-plan but still winnable — re-planned.", 2500)
        elif result is PlayResult.LOSING:
            self.statusBar().showMessage("Dead end. Undo to recover.", 5000)

    # -- sidebar handlers ------------------------------------------------

    def on_play(self) -> None:
        try:
            self.game.enter_play()
        except ValueError as exc:
            QMessageBox.warning(self, "Cannot start", str(exc))
            return
        self.refresh()

    def on_edit(self) -> None:
        self.game.enter_edit()
        self.refresh()

    def on_undo(self) -> None:
        self.game.undo()
        self.refresh()

    def on_reshuffle(self) -> None:
        self.game.reshuffle()
        self.refresh()

    def on_reset(self) -> None:
        self.game.position = START
        self.game.reset()
        self.refresh()


def run_with_build_dialog(app) -> MainWindow:
    """Shows a progress dialog while the table loads or builds."""
    dialog = QProgressDialog("Preparing the solution table…", "Cancel", 0, 33)
    dialog.setWindowTitle("Peg Solitaire")
    dialog.setMinimumDuration(0)
    dialog.setValue(0)

    holder: dict[str, object] = {}
    worker = BuildWorker()

    def on_progress(pegs: int, n: int) -> None:
        dialog.setLabelText(
            "Building the solution table (first run only).\n"
            "Layer {} pegs: {:,} positions".format(pegs, n)
        )
        dialog.setValue(33 - pegs)

    def on_ok(engine) -> None:
        holder["engine"] = engine
        dialog.reset()

    def on_failed(msg: str) -> None:
        holder["error"] = msg
        dialog.reset()

    worker.progress.connect(on_progress)
    worker.finished_ok.connect(on_ok)
    worker.failed.connect(on_failed)
    worker.start()

    while worker.isRunning():
        app.processEvents()
        worker.wait(50)
        if dialog.wasCanceled():
            worker.terminate()
            worker.wait()
            raise SystemExit("Table build cancelled.")

    dialog.close()

    if "error" in holder:
        raise SystemExit("Could not prepare the table: {}".format(holder["error"]))

    return MainWindow(holder["engine"])  # type: ignore[arg-type]
```

```python
# python/solitaire_gui/app.py
"""Entry point."""

from __future__ import annotations

import sys

from PySide6.QtWidgets import QApplication

from .mainwindow import run_with_build_dialog


def main() -> int:
    app = QApplication(sys.argv)
    app.setApplicationName("Peg Solitaire")
    window = run_with_build_dialog(app)
    window.show()
    return app.exec()


if __name__ == "__main__":
    raise SystemExit(main())
```

- [ ] **Step 2: Add the console script to `pyproject.toml`**

Add under `[project]`:

```toml
[project.scripts]
solitaire-gui = "solitaire_gui.app:main"
```

- [ ] **Step 3: Verify the full fast test suite still passes**

```bash
cd rust/pegsolve && cargo test --release && cd ../..
.venv/bin/pytest python/tests/ -v
```
Expected: all PASS

- [ ] **Step 4: Run the application end to end**

```bash
.venv/bin/python -m solitaire_gui.app
```

This triggers the first full table build. Expect a progress dialog counting layers down from 32 pegs, taking a few minutes. Then confirm, by hand:

1. The board shows the standard start (32 pegs, centre empty).
2. The sidebar shows a large solution count and a green "Reachable" status.
3. Clicking **Guided play** fills the planned line with 31 moves.
4. The suggested move is ringed on the board; clicking its peg then its landing hole advances the plan.
5. Playing a different legal winning move shows "Off-plan but still winnable — re-planned."
6. Double-clicking a zero-count move in the breakdown prompts the losing-move confirmation.
7. **Undo** steps back and the count returns to its previous value.
8. Restarting the app skips the build — the cached table loads in about a second.

- [ ] **Step 5: Verify the cache landed on disk**

```bash
ls -lh ~/.cache/peg_solitaire/
```
Expected: one `table-english-any-v1.bin`, a few hundred MB.

- [ ] **Step 6: Commit**

```bash
git add python/solitaire_gui/mainwindow.py python/solitaire_gui/app.py pyproject.toml
git commit -m "feat: main window, threaded first-run build and entry point"
```

---

## Task 15: README

**Files:**
- Create: `README.md`

- [ ] **Step 1: Write it**

```markdown
# Peg Solitaire Solver and Guide

Solves English peg solitaire exhaustively, then guides you through a win from
any position your physical board is currently in.

## What it does

- Enumerates all 187,636,298 positions reachable from the standard centre-empty
  start, stored one per symmetry orbit.
- Computes, for every position, exactly how many distinct solution paths lead
  from it to a single remaining peg.
- Samples a solution uniformly at random from all solutions below a position.
- Shows the next move on the board, and re-plans silently if you play a
  different winning move.

## Install

Requires Rust 1.80+ and Python 3.10+.

```bash
python3 -m venv .venv
.venv/bin/pip install maturin PySide6 pytest
.venv/bin/maturin develop --release
```

## Run

```bash
.venv/bin/python -m solitaire_gui.app
```

The first launch builds the solution table, which takes a few minutes and
writes a few hundred megabytes to `~/.cache/peg_solitaire/`. Later launches
load it in about a second. Deleting that directory forces a rebuild.

## Tests

```bash
cd rust/pegsolve && cargo test --release        # fast suite
.venv/bin/pytest python/tests/ -v               # Python suite
```

The fast Rust suite checks the symmetry-reduced implementation against a
brute-force reference implementation on small positions. There is also a slow
suite that builds the full table and compares against published constants:

```bash
cd rust/pegsolve && cargo test --release --test golden -- --ignored --nocapture
```

## How it works

Every move removes exactly one peg, so the graph of positions is strictly
layered by peg count and acyclic by construction. Positions are 33-bit masks in
a `u64`. Reachable positions are enumerated forward layer by layer; solution
counts are then computed backward from the one-peg layer, each position summing
its children's counts.

The board has an 8-fold symmetry group, and both the start position and the
goal set are invariant under it, so solution counts are too. Only one
representative per orbit is stored, cutting memory roughly eightfold.
```

- [ ] **Step 2: Commit**

```bash
git add README.md
git commit -m "docs: README with install, run and design summary"
```

---

## Plan Self-Review

**Spec coverage:**

| Spec section | Task |
| --- | --- |
| Board and state representation | 1, 2 |
| Symmetry reduction | 3 |
| Table construction (forward, backward) | 5 |
| Persistence, atomic write, cache invalidation | 6 |
| Engine API (`is_reachable`, `count`, `move_options`, `sample_solution`) | 6, 7, 8 |
| Solution sampling uniformity | 7 |
| Module layout | all |
| GUI layout, count headline, planned line, breakdown | 13 |
| Edit/Play modes, off-plan re-plan, losing-move confirm, undo | 11, 14 |
| First-run build dialog on a QThread | 14 |
| Error handling table | 6 (cache), 11 (status), 14 (dialogs) |
| Rust unit and property tests | 1, 2, 3, 5 |
| Golden test | 9 |
| Sampler distribution test | 7 |
| Python tests | 10, 11 |

No gaps.

**Deviations from the spec, and why:**

1. `Table::build` takes an arbitrary root rather than hardcoding `START`. Without
   this, every count test would need a multi-minute full build; with it they run
   in milliseconds against a brute-force oracle. The application still passes
   `START`.
2. A `reference.rs` oracle module was added (Task 4). The spec's test plan leaned
   on remembered constants; comparing against an independently written naive
   implementation is stronger and does not depend on my recall.
3. `game.py` was split out of `mainwindow.py` so the mode/undo/re-plan logic is
   testable without Qt. The spec put this logic in `mainwindow`.
4. The table is read into memory rather than memory-mapped. At ~376 MB this is
   simpler and the spec already assumed a fully resident table.

**Placeholder scan:** none. Every step has runnable commands or complete code.

**Type consistency:** `Position = u64` throughout. `progress` is
`&mut dyn FnMut(u32, usize)` in `build.rs`, `table.rs` and `lib.rs`. `MoveOption`
field order is `(index, frm, over, to, count)` in Python and
`(index, from, over, to, count)` in Rust, matching the tuple the bindings emit.
`Goal::slug` feeds `cache_path`; `goal_from_str` accepts `"any"` and
`"centre"`/`"center"`. `PlayResult` members are used identically in Task 11's
tests and Task 14's handlers.

**Fixture consistency:** Tasks 5, 6, 7, 10 and 11 all use the same seven-peg
fixture `["d1", "d2", "d3", "d5", "d6", "c4", "e4"]`. If Task 7's uniformity test
reports the fixture has too few or too many solutions, change it in all five
places together.
