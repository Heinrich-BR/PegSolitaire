import pytest

import pegsolve

FIXTURE_NAMES = ["d2", "b3", "d3", "e3", "c4", "d4", "e4"]


@pytest.fixture(scope="module")
def fixture_pos():
    pos = 0
    for n in FIXTURE_NAMES:
        pos |= 1 << pegsolve.hole_from_name(n)
    return pos


@pytest.fixture(scope="module")
def table(fixture_pos):
    return pegsolve.Table.build_from(fixture_pos, "any")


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
    moves = pegsolve.legal_moves(pegsolve.START)
    assert len(moves) == 4
    after = pegsolve.apply_move(pegsolve.START, moves[0])
    assert bin(after).count("1") == 31
    _frm, _over, to = pegsolve.move_triple(moves[0])
    assert to == pegsolve.CENTRE


def test_out_of_range_indices_raise():
    with pytest.raises(ValueError):
        pegsolve.move_triple(999)
    with pytest.raises(ValueError):
        pegsolve.hole_name(99)


def test_unknown_goal_raises(fixture_pos):
    with pytest.raises(ValueError):
        pegsolve.Table.build_from(fixture_pos, "nonsense")


def test_counts_and_options(table, fixture_pos):
    assert table.is_reachable(fixture_pos)
    total = table.count(fixture_pos)
    assert total == 20
    opts = table.move_options(fixture_pos)
    assert sum(o[4] for o in opts) == total


def test_sampled_solution_is_legal(table, fixture_pos):
    seq = table.sample_solution(fixture_pos, seed=7)
    assert len(seq) == bin(fixture_pos).count("1") - 1
    cur = fixture_pos
    for mi in seq:
        assert mi in pegsolve.legal_moves(cur)
        cur = pegsolve.apply_move(cur, mi)
    assert bin(cur).count("1") == 1


def test_unreachable_position_returns_none(table):
    bogus = (1 << pegsolve.hole_from_name("a3")) | (1 << pegsolve.hole_from_name("g5"))
    assert table.count(bogus) is None
    assert table.is_reachable(bogus) is False
    assert table.sample_solution(bogus) is None
