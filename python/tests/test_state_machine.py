import pytest

import pegsolve
from solitaire_gui.engine import Engine
from solitaire_gui.game import Game, Mode, PlayResult

FIXTURE_NAMES = ["d2", "b3", "d3", "e3", "c4", "d4", "e4"]


def fixture_pos() -> int:
    pos = 0
    for n in FIXTURE_NAMES:
        pos |= 1 << pegsolve.hole_from_name(n)
    return pos


@pytest.fixture(scope="module")
def engine():
    return Engine.from_root(fixture_pos())


@pytest.fixture
def game(engine):
    g = Game(engine)
    g.position = fixture_pos()
    return g


def test_starts_in_edit_mode(game):
    assert game.mode is Mode.EDIT


def test_toggling_changes_the_position(game):
    before = game.position
    game.toggle_hole(0)
    assert game.position != before
    game.toggle_hole(0)
    assert game.position == before


def test_toggling_outside_edit_mode_raises(game):
    game.enter_play()
    with pytest.raises(RuntimeError):
        game.toggle_hole(0)


def test_cannot_enter_play_from_an_unreachable_position(game):
    game.position = (1 << pegsolve.hole_from_name("a3")) | (
        1 << pegsolve.hole_from_name("g5")
    )
    assert not game.can_play()
    assert game.status() == "unreachable"
    with pytest.raises(ValueError):
        game.enter_play()


def test_entering_play_produces_a_full_plan(game):
    game.enter_play()
    assert game.mode is Mode.PLAY
    assert len(game.plan) == bin(game.position).count("1") - 1
    assert game.current_move() == game.plan[0]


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
    assert game.status() == "dead_end"


def test_illegal_move_is_rejected_without_changing_state(game):
    game.enter_play()
    before = game.position
    legal = set(game.engine.legal_moves(before))
    illegal = next(mi for mi in range(pegsolve.N_MOVES) if mi not in legal)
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


def test_reshuffle_keeps_the_position(game):
    game.enter_play()
    pos = game.position
    for _ in range(30):
        game.reshuffle()
        assert game.position == pos
        assert len(game.plan) == bin(pos).count("1") - 1


def test_reshuffle_eventually_yields_a_different_plan(game):
    game.enter_play()
    plans = {tuple(game.plan)}
    for _ in range(200):
        game.reshuffle()
        plans.add(tuple(game.plan))
    assert len(plans) > 1, "sampling should not always return the same line"


def test_reset_returns_to_edit_mode(game):
    game.enter_play()
    game.play_move(game.current_move())
    game.reset()
    assert game.mode is Mode.EDIT
    assert game.plan == []
    assert game.history == []
