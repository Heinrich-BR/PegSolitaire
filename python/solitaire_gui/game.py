"""Mode and undo logic for guided play, with no Qt dependency."""

from __future__ import annotations

import enum

from .engine import START, Engine, MoveOption, toggle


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

    def games(self) -> int | None:
        return self.engine.games(self.position)

    def solution_rate(self) -> float | None:
        return self.engine.solution_rate(self.position)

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
