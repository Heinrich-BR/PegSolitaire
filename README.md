# Peg Solitaire Solver and Guide

Solves English peg solitaire exhaustively, then guides you through a win from
whatever position your physical board is currently in.

![The board and analysis sidebar](docs/screenshot.png)

## What it does

- Enumerates every position reachable from the standard centre-empty start —
  **187,636,299** of them, stored as **23,475,688** symmetry orbits.
- Computes, for every position, exactly how many distinct solution paths lead
  from it to a single remaining peg. From the start there are
  **81,723,294,080,159,936**.
- Samples a solution *uniformly at random* from all solutions below a position,
  so "Reshuffle" gives a genuinely different line rather than a reordering.
- Shows the next move on the board, and silently re-plans if you play a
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
PYTHONPATH=python .venv/bin/python -m solitaire_gui.app
```

The first launch builds the solution table: about 4 seconds on 20 cores, ~2 GB
peak memory, writing 359 MB to `~/.cache/peg_solitaire/`. Later launches load it
in about 0.2 seconds. Deleting that directory forces a rebuild.

**Edit mode** — click holes to toggle pegs until the board matches yours. The
sidebar tells you live whether the position is reachable and how many solutions
remain.

**Guided play** — the suggested move is ringed on the board: green for the peg
to move, red for the peg it jumps and removes, dashed green for the landing
hole. Click the peg, then the hole. Playing some other winning move is fine; the
plan silently re-samples. A move that makes the game unwinnable asks first.

## Tests

```bash
cd rust/pegsolve && cargo test --release      # 53 tests, ~3 s
.venv/bin/pytest                              # 29 tests
```

The Rust suite checks the fast symmetry-reduced implementation against a
brute-force reference implementation (`src/reference.rs`) on small positions —
enumeration, every stored count, and sampler uniformity via a chi-square test.
Nothing in the fast suite depends on a memorised constant.

A separate slow suite builds the full table and compares against published
figures:

```bash
cd rust/pegsolve && cargo test --release --test golden -- --ignored --nocapture
```

It confirms **40,861,647,040,079,968** solutions to the centre-finish game,
matching the literature exactly.

## How it works

Every move removes exactly one peg, so the graph of positions is strictly
layered by peg count and acyclic by construction — no cycle detection anywhere.
Positions are 33-bit masks in a `u64`; each of the 76 moves is one mask test and
one XOR.

Reachable positions are enumerated forward, layer by layer. Solution counts are
then computed backward from the one-peg layer, each position summing its
children's counts. Counts use `checked_add`: a silent `u64` wraparound would
corrupt everything downstream, so overflow aborts the build.

The board has an 8-fold symmetry group (four rotations times a mirror), and both
the start position and the goal set are invariant under it, so solution counts
are too: `count(t(s)) == count(s)`. Only one representative per orbit is stored,
which is where the 8× saving comes from. That is an argument rather than a
construction, so it is tested directly against the reference implementation.

Sampling walks down the layers: at each position the children's counts partition
`[0, count)` exactly, so drawing a uniform point in that range and descending
into the containing interval reaches every complete solution path with equal
probability.

## Layout

```
rust/pegsolve/src/
  board.rs      geometry, the 76 moves, symmetry permutations  (pure const data)
  state.rs      position ops, D4 transforms, canonical form
  build.rs      forward enumeration, backward count DP
  table.rs      persistence, validation, cache
  plan.rs       per-move counts, uniform sampling
  reference.rs  brute-force oracle (test builds only)
  lib.rs        PyO3 bindings

python/solitaire_gui/
  engine.py       wraps the Rust module
  game.py         mode/undo/re-plan logic, no Qt dependency
  boardwidget.py  paints the cross, emits click intents
  sidebar.py      count headline, planned line, move breakdown
  mainwindow.py   wiring
  app.py          entry point
```

`game.py` is deliberately Qt-free so the mode, undo and re-plan rules are tested
headlessly.
