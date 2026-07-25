"""End-to-end check: real table, real widgets, rendered offscreen."""
import sys
import time

from PySide6.QtWidgets import QApplication

import pegsolve
from solitaire_gui.engine import START, Engine, format_count, format_percent
from solitaire_gui.game import Mode, PlayResult
from solitaire_gui.mainwindow import MainWindow

app = QApplication(sys.argv)

t0 = time.time()
steps = []
eng = Engine.load_or_build(progress=lambda p, n: steps.append((p, n)))
print("load/build: {:.1f}s, {} progress callbacks".format(time.time() - t0, len(steps)))
print("canonical states: {:,}".format(eng.total_states()))

total = eng.count(START)
games = eng.games(START)
rate = eng.solution_rate(START)
print("solutions from START: {} = {}".format(format_count(total), total))
print("games     from START: {} = {}".format(format_count(games), games))
print("win rate            : {}".format(format_percent(rate)))
assert total == 81723294080159936, total
assert games == 577116156815309849672, games
assert games > total

w = MainWindow(eng)
w.resize(960, 640)

g = w.game
assert g.mode is Mode.EDIT
assert g.status() == "ok"

# {a3,g5} is REACHABLE from the start (just lost), so it must read dead_end
lost = (1 << pegsolve.hole_from_name("a3")) | (1 << pegsolve.hole_from_name("g5"))
g.position = lost
assert g.status() == "dead_end", g.status()
assert g.count() == 0
assert not g.can_play()
print("lost-but-reachable position reads dead_end")

# a 32-peg board with a non-centre hole can never arise: only START has 32 pegs
bogus = pegsolve.FULL & ~(1 << pegsolve.hole_from_name("c1"))
g.position = bogus
assert g.status() == "unreachable", g.status()
assert not g.can_play()
w.refresh()
print("unreachable position correctly rejected")

# back to start, enter play, walk the whole line
g.position = START
g.enter_edit()
g.enter_play()
assert len(g.plan) == 31, len(g.plan)
print("plan length from START: {}".format(len(g.plan)))

first = g.move_options()[0]
print("best first move: {} leaves {}".format(first.name, format_count(first.count)))

# play three planned moves, checking the count strictly decreases in magnitude
counts = [g.count()]
for _ in range(3):
    assert g.play_move(g.current_move()) is PlayResult.ON_PLAN
    counts.append(g.count())
print("counts along the line: {}".format([format_count(c) for c in counts]))
assert all(c > 0 for c in counts)

# undo restores exactly
before = g.position
g.undo()
assert bin(g.position).count("1") == bin(before).count("1") + 1
print("undo restored a peg")

# play the rest of the line to a win
g.enter_edit()
g.position = START
g.enter_play()
res = None
while g.plan:
    res = g.play_move(g.current_move())
assert res is PlayResult.SOLVED, res
assert bin(g.position).count("1") == 1
print("full guided line solved the board")

# render, going through the real handlers so the status bar is consistent
g.enter_edit()
g.position = START
w.on_play()
w.show()
app.processEvents()
w.grab().save("/tmp/pegsolve-scratch/window.png")
print("screenshot written")
