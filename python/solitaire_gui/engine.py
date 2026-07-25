"""Thin Python layer over the Rust `pegsolve` extension module.

Owns nothing but table lifecycle and presentation helpers. All the real work
happens in Rust.
"""

from __future__ import annotations

import math
from dataclasses import dataclass

import pegsolve

START: int = pegsolve.START
CENTRE: int = pegsolve.CENTRE
N_HOLES: int = pegsolve.N_HOLES

_SCIENTIFIC_ABOVE = 10**12


@dataclass(frozen=True)
class MoveOption:
    """A legal move, with the solutions and playthroughs remaining after it."""

    index: int
    frm: int
    over: int
    to: int
    count: int
    games: int

    @property
    def name(self) -> str:
        return "{}-{}".format(pegsolve.hole_name(self.frm), pegsolve.hole_name(self.to))

    @property
    def rate(self) -> float:
        """Fraction of playthroughs after this move that win."""
        return self.count / self.games if self.games else 0.0


def hole_grid() -> list[tuple[int, int, int]]:
    """`(hole_index, row, col)` for every hole, in index order."""
    return [(h, *pegsolve.hole_coords(h)) for h in range(N_HOLES)]


def toggle(pos: int, hole: int) -> int:
    """Flip the peg at `hole`."""
    return pos ^ (1 << hole)


def format_percent(rate: float) -> str:
    """A fraction in [0, 1] rendered as a percentage.

    Rates span many orders of magnitude — a forced win is 100%, the standard
    start is 0.0142% — so the number of decimals adapts, falling back to
    scientific notation rather than printing "0.0000%".
    """
    pct = rate * 100.0
    if pct <= 0.0:
        return "0%"
    if pct >= 10.0:
        return "{:.1f}%".format(pct)
    if pct >= 0.1:
        return "{:.2f}%".format(pct)
    if pct >= 0.0001:
        return "{:.4f}%".format(pct)
    exp = math.floor(math.log10(pct))
    return "{:.2f} x 10^{} %".format(pct / (10**exp), exp)


def format_count(n: int) -> str:
    """Digit-grouped below a trillion, four-significant-figure scientific above."""
    if n < _SCIENTIFIC_ABOVE:
        return "{:,}".format(n)
    exp = len(str(n)) - 1
    return "{:.3f} x 10^{}".format(n / (10**exp), exp)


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

    def games(self, pos: int) -> int | None:
        """Complete playthroughs below `pos`, won or lost."""
        return self._t.games(pos)

    def solution_rate(self, pos: int) -> float | None:
        """Fraction of downstream playthroughs that win."""
        return self._t.solution_rate(pos)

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
