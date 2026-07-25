# Peg Solitaire Solver and Guide — Design

**Date:** 2026-07-25
**Status:** Approved, ready for implementation planning

## Purpose

Solve English peg solitaire completely, then use that solution to guide a player.

The application precomputes the full layered DAG of reachable board states together with
the number of solutions downstream of each one. A GUI then lets the user enter the position
currently on their physical board, tells them how many solutions remain from there, and walks
them move by move to a win.

## Scope decisions

| Decision | Choice | Consequence |
| --- | --- | --- |
| Board | English 33-hole cross | 187,636,298 reachable states |
| Goal | One peg remaining, anywhere | More forgiving than centre-finish; still symmetry-invariant |
| Accepted inputs | Positions reachable from the standard start only | One precomputed table answers every query |
| Engine | Rust | Table build in minutes rather than hours |
| GUI | Python + PySide6, via PyO3 bindings | Modern widgets, real threading for the one long operation |
| Layout | Board plus persistent analysis sidebar | Solution count is a first-class, always-visible number |
| Table storage | Symmetry-reduced, cached to disk | ~23.5M entries, ~376 MB instead of ~3.0 GB |

Explicitly out of scope: other board shapes, positions unreachable from the standard start,
arbitrary user-specified goal patterns, and network or multiplayer features.

## Architecture

### Board and state representation

A position is a `u64` bitmask. The board is a 7x7 grid minus the four 2x2 corners, giving 33
holes indexed 0-32 in row-major order. Bit *i* set means a peg occupies hole *i*. Holes are
named `a1`-`g7`, columns left to right and rows top to bottom, so the centre hole is `d4`.

There are 76 legal moves. Each is a `(from, over, to)` triple, precomputed into three parallel
arrays of masks:

```
legal(pos, m)  ==  (pos & from_over[m]) == from_over[m]  &&  (pos & to_bit[m]) == 0
apply(pos, m)  ==  pos ^ xor_mask[m]
```

Every move removes exactly one peg. The state graph is therefore strictly layered by peg count
into 33 levels, with edges only from level *k* to level *k-1*. Acyclicity is structural, so no
cycle detection is needed anywhere in the system.

### Symmetry reduction

The dihedral group D4 (four rotations times a mirror, 8 elements) acts on the board. Both the
starting position and the goal set are invariant under it. Solution counts are therefore
symmetry-invariant:

> For any transform `t` in D4, `count(t(s)) == count(s)`.

This holds because `t` maps legal move sequences from `s` bijectively onto legal move sequences
from `t(s)`, and maps goal states to goal states. Only one representative per orbit needs
storing, reducing 187,636,298 states to an expected ~23.5M.

Each transform is a fixed permutation of the 33 hole indices, applied through lookup tables over
three 11-bit chunks: 8 transforms x 3 chunks x 2048 entries x 8 bytes = 393 KB, roughly 20 ns per
canonicalisation. `canonical(pos)` is the minimum of the 8 images.

This is the one place where correctness depends on an argument rather than direct construction,
so it is tested explicitly (see Testing).

### Table construction

**Forward pass** — enumerate reachable states layer by layer:

```
layer[32] = { canonical(START) }
for k = 32 down to 2:
    layer[k-1] = sort_dedup{ canonical(apply(s, m)) : s in layer[k], m legal in s }
```

Expanding only the orbit representative is valid because `children(t(s)) == t(children(s))`, so
every member of an orbit yields the same set of canonical children.

**Backward pass** — compute counts layer by layer upward:

```
count[s] = 1                                      if popcount(s) == 1
count[s] = sum over legal m of count[canonical(apply(s, m))]   otherwise
```

A state with two or more pegs and no legal move yields 0 without special-casing. Lookups into
layer *k-1* are binary searches over its sorted key array.

Both passes parallelise across layer chunks with rayon. Counts accumulate with `checked_add`;
overflow is a hard build error, not a warning. Headroom above the expected maximum is roughly
100x, but a silent `u64` wraparound would corrupt every downstream count, so it must fail loudly.
If it ever does trigger, the fix is widening the count type to `u128`.

Expected peak build memory is modest: the largest canonical layer is roughly 3.2M entries, and
its child-candidate buffer roughly 32M `u64` (~256 MB).

### Persistence

Each layer is stored as a sorted `Vec<u64>` of keys plus a parallel `Vec<u64>` of counts.

File: `~/.cache/peg_solitaire/table-english-any-v1.bin`

Header: magic bytes, format version, board identifier, goal identifier, and per-layer entry
counts. The file is written to a temporary path and atomically renamed on completion, so a
cancelled or crashed build never leaves a partial table in place. On load, any header mismatch or
size inconsistency triggers a silent rebuild rather than an error.

### Engine API

Exposed to Python through PyO3:

| Call | Returns |
| --- | --- |
| `is_reachable(pos)` | Whether `canonical(pos)` appears in the table |
| `count(pos)` | Downstream solution count, or `None` if unreachable |
| `move_options(pos)` | `[(from, over, to, count), ...]` for every legal move |
| `sample_solution(pos, seed=None)` | A complete move sequence to a one-peg finish; `seed` omitted means system entropy |
| `legal_moves(pos)`, `apply(pos, m)` | Plumbing for the GUI |
| `load_or_build(path, goal, progress_cb)` | Table lifecycle, with per-layer progress callback |

`goal` is a build-time parameter with two values, `AnySinglePeg` and `CentreOnly`. The application
always uses `AnySinglePeg`; `CentreOnly` exists so the golden test can check against the published
centre-finish figure. The goal is recorded in the file header, so the two tables cache separately
and never get confused for one another.

`move_options` is `count` applied to each child, so the sidebar's per-move breakdown adds no
measurable cost.

### Solution sampling

At each state, draw `r` uniformly from `[0, count(s))`, accumulate child counts until `r` falls
within a child's interval, then descend into that child. Repeat until one peg remains.

This is exactly uniform over all solution paths reachable from the starting position, not merely
arbitrary. The sampler is seedable for reproducible tests.

## Module layout

```
rust/pegsolve/
  board.rs   Geometry, the 76 moves, the 8 symmetry tables. Pure data.
  state.rs   Position operations: legal, apply, popcount, canonical.
  build.rs   Forward BFS and backward DP.
  table.rs   Serialise, load, validate, look up.
  plan.rs    sample_solution, move_options.
  lib.rs     PyO3 bindings.

python/solitaire_gui/
  engine.py       Wraps the Rust module; owns table location and lifecycle.
  boardwidget.py  QWidget painting the cross board; click handling.
  sidebar.py      Count headline, planned line, per-move breakdown, controls.
  mainwindow.py   Edit/Play state machine, undo stack, build progress dialog.
  app.py          Entry point.
```

Every Rust module is testable without the GUI. `boardwidget` and `sidebar` depend only on
positions and moves passed in, not on the engine, so both can be exercised with fabricated data.

## GUI behaviour

### Layout

Board on the left. A persistent sidebar on the right containing, top to bottom:

1. **Solutions from here** — the downstream solution count as a headline number. Displayed with
   digit grouping, falling back to scientific notation above 10^12 with the exact value available
   on hover. Recomputed after every board change.
2. Pegs remaining, and moves remaining to a win (always pegs remaining minus one).
3. Reachability badge.
4. **Planned line** — the sampled move sequence. Played moves struck through, current move
   highlighted.
5. **Move breakdown** — every legal move with its own downstream count, sorted descending, zeros
   greyed out. Expanded by default, collapsible.
6. Controls: Apply move, Undo, Reshuffle plan, Reset, Edit position.

### Modes

**Edit.** Clicking a hole toggles its peg. After every toggle the sidebar refreshes the
reachability badge and the solution count. Switching to Play requires a position that is both
reachable and has a non-zero solution count; otherwise the Play control is disabled and the badge
explains which condition failed.

**Play.** Clicking a peg and then a landing hole plays that move. Three cases:

- Matches the planned move: advance.
- Legal, off-plan, count above zero: silently re-sample a new plan from the new position. No
  warning; any move that still leads to a win is a fine move.
- Legal, count zero: confirm first ("this move makes the game unwinnable"), then allow it.
  Exploring a losing line is legitimate and undo is always available.

Undo is a stack of positions. Undoing restores the previous position and re-samples a plan from it
rather than restoring the plan that was active at the time; this keeps a single code path for
"position changed, refresh everything". Reaching a dead end reports the fact and offers undo rather
than blocking.

### First run

If no cached table exists, a modal dialog offers to build it, reporting per-layer progress from
the Rust callback. The build runs on a `QThread`; cancelling discards the temporary file.

## Error handling

| Case | Behaviour |
| --- | --- |
| Table missing | Offer to build, show progress |
| Table corrupt or version mismatch | Rebuild silently |
| Build cancelled | Discard temp file, return to Edit mode |
| Position unreachable from standard start | Red badge, count hidden, Play disabled |
| Position reachable but count zero | "Dead end, no solutions", Play disabled, offer undo |
| Off-plan move with solutions remaining | Re-plan silently |
| Off-plan move with no solutions remaining | Confirmation dialog, then allow |
| `u64` overflow during build | Hard error, build aborts |

## Testing

### Rust unit tests

- The move table contains exactly 76 entries; hand-verified samples for centre, edge, and arm holes.
- The 8 transforms form a group under composition and map valid holes to valid holes.
- `canonical` is idempotent, and constant across every member of an orbit.

### Rust property tests

- **Local consistency:** for random reachable states, `count(s)` equals the sum of its children's counts.
- **Symmetry invariance:** `count(s) == count(t(s))` for all 8 transforms. This is the assumption
  the entire 8x memory saving rests on, so it is verified directly rather than assumed.
- **Sampler legality:** sampled sequences consist of legal moves and terminate with one peg.

### Golden test (slow, excluded from the default suite)

Rebuild with the goal restricted to centre-only and verify:

- Total solutions from the standard start equals **40,861,647,040,079,968**.
- Reachable state counts per layer sum to **187,636,298**.

Both figures come from the published literature (Beasley, Bell). They are quoted from memory in
this design. If this test fails, the constants are the first suspect, not the code — verify
against an independent source or a second computation method before altering the implementation.

This requires a second full build, so it runs on demand rather than in CI.

### Sampler distribution test

Choose a late-game state with a few hundred solutions, enumerate all of them exhaustively by brute
force, sample many times, and confirm uniformity with a chi-square test.

### Python tests

- Engine wrapper round-trips positions and moves correctly.
- Mode state machine, undo stack, and re-plan logic tested headlessly. No pixel comparisons.

## Risks

**Quoted constants may be wrong.** The two golden values are from memory. Mitigated by treating a
golden-test failure as a question about the constant first.

**Symmetry reduction is an argument, not a construction.** Mitigated by the direct invariance
property test, and by the golden test which would catch any systematic undercount.

**Expected table size is an estimate.** The ~23.5M figure is projected from the known 187,636,298
total divided by the group order. The real figure differs because symmetric positions have smaller
orbits. Actual size is measured at build time; only the memory budget depends on it, and the design
tolerates a factor of two either way.
