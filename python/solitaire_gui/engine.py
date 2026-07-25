"""Thin Python layer over the Rust `pegsolve` extension module.

Owns nothing but table lifecycle and presentation helpers. All the real work
happens in Rust.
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
    return [(h, *pegsolve.hole_coords(h)) for h in range(N_HOLES)]


def toggle(pos: int, hole: int) -> int:
    """Flip the peg at `hole`."""
    return pos ^ (1 << hole)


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
