import pytest

import pegsolve
from solitaire_gui.engine import (
    CENTRE,
    START,
    Engine,
    format_count,
    format_percent,
    hole_grid,
    toggle,
)

FIXTURE_NAMES = ["d2", "b3", "d3", "e3", "c4", "d4", "e4"]


def fixture_pos() -> int:
    pos = 0
    for n in FIXTURE_NAMES:
        pos |= 1 << pegsolve.hole_from_name(n)
    return pos


@pytest.fixture(scope="module")
def eng():
    return Engine.from_root(fixture_pos())


def test_hole_grid_covers_the_cross():
    grid = hole_grid()
    assert len(grid) == 33
    assert (CENTRE, 3, 3) in grid
    rows = [r for _, r, _ in grid]
    assert rows.count(0) == 3
    assert rows.count(3) == 7


def test_toggle_flips_a_single_hole():
    assert toggle(0, CENTRE) == 1 << CENTRE
    assert toggle(1 << CENTRE, CENTRE) == 0
    assert toggle(START, CENTRE) == START | (1 << CENTRE)


def test_format_count_groups_then_switches_to_scientific():
    assert format_count(0) == "0"
    assert format_count(1) == "1"
    assert format_count(8214663) == "8,214,663"
    assert format_count(999_999_999_999) == "999,999,999,999"
    assert format_count(40_861_647_040_079_968) == "4.086 x 10^16"


def test_engine_counts_and_samples(eng):
    pos = fixture_pos()
    assert eng.is_reachable(pos)
    assert eng.count(pos) == 20
    assert sum(o.count for o in eng.move_options(pos)) == 20

    cur = pos
    for mi in eng.sample_solution(pos, seed=3):
        cur = eng.apply_move(cur, mi)
    assert bin(cur).count("1") == 1


def test_move_option_names_read_as_from_to(eng):
    opt = eng.move_options(fixture_pos())[0]
    assert opt.name.count("-") == 1
    frm, to = opt.name.split("-")
    assert pegsolve.hole_from_name(frm) == opt.frm
    assert pegsolve.hole_from_name(to) == opt.to


def test_unreachable_returns_none(eng):
    bogus = (1 << pegsolve.hole_from_name("a3")) | (1 << pegsolve.hole_from_name("g5"))
    assert eng.count(bogus) is None
    assert not eng.is_reachable(bogus)
    assert eng.sample_solution(bogus) is None


def test_format_percent_adapts_to_magnitude():
    assert format_percent(0.0) == "0%"
    assert format_percent(1.0) == "100.0%"
    assert format_percent(0.5) == "50.0%"
    assert format_percent(0.0123) == "1.23%"
    # the standard start: 81723294080159936 / 577116156815309849672
    assert format_percent(0.00014161) == "0.0142%"
    # far below a ten-thousandth of a percent falls back to scientific
    assert format_percent(3.4e-9) == "3.40 x 10^-7 %"


def test_games_dominate_solutions_and_rate_agrees(eng):
    pos = fixture_pos()
    solutions = eng.count(pos)
    games = eng.games(pos)
    assert games > solutions, "most playthroughs should lose"
    assert abs(eng.solution_rate(pos) - solutions / games) < 1e-12
    assert 0.0 < eng.solution_rate(pos) < 1.0


def test_move_option_games_sum_to_the_parent(eng):
    pos = fixture_pos()
    opts = eng.move_options(pos)
    assert sum(o.games for o in opts) == eng.games(pos)
    for o in opts:
        assert o.games >= o.count
        assert o.rate == (o.count / o.games if o.games else 0.0)


def test_unreachable_has_no_games(eng):
    import pegsolve

    bogus = pegsolve.FULL & ~(1 << pegsolve.hole_from_name("c1"))
    assert eng.games(bogus) is None
    assert eng.solution_rate(bogus) is None
