"""Wires the board, the sidebar and the game state machine together."""

from __future__ import annotations

import pegsolve
from PySide6.QtCore import Qt
from PySide6.QtWidgets import (
    QApplication,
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

TOP_LAYER = 32


def load_engine_with_progress(app: QApplication) -> Engine:
    """Load or build the table, showing a modal progress dialog.

    Runs on the main thread deliberately. The Rust build holds the GIL for its
    whole duration, so moving it to a `QThread` would freeze the dialog just the
    same while adding cross-thread complexity. Instead the per-layer callback,
    which does run with the GIL, pumps the event loop. There is no cancel button
    because the build cannot be interrupted part-way — it takes a few seconds.
    """
    dialog = QProgressDialog("Preparing the solution table…", None, 0, 2 * TOP_LAYER)
    dialog.setWindowTitle("Peg Solitaire")
    dialog.setWindowModality(Qt.ApplicationModal)
    dialog.setCancelButton(None)
    dialog.setMinimumDuration(0)
    dialog.setAutoClose(False)
    dialog.setValue(0)
    app.processEvents()

    seen = {"steps": 0}

    def progress(pegs: int, entries: int) -> None:
        seen["steps"] += 1
        dialog.setValue(min(seen["steps"], 2 * TOP_LAYER))
        dialog.setLabelText(
            "Building the solution table (first run only).\n"
            "Layer {} pegs: {:,} positions".format(pegs, entries)
        )
        app.processEvents()

    try:
        engine = Engine.load_or_build(progress=progress)
    finally:
        dialog.close()
    return engine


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
        self.resize(960, 640)

        self.board.holeClicked.connect(self.on_hole_clicked)
        self.board.moveRequested.connect(self.on_move_requested)
        self.sidebar.playClicked.connect(self.on_play)
        self.sidebar.editClicked.connect(self.on_edit)
        self.sidebar.undoClicked.connect(self.on_undo)
        self.sidebar.reshuffleClicked.connect(self.on_reshuffle)
        self.sidebar.resetClicked.connect(self.on_reset)
        self.sidebar.moveChosen.connect(self.attempt_move)

        self.statusBar().showMessage(
            "Edit mode: click holes to match your board, then press Guided play."
        )
        self.refresh()

    # -- refresh ---------------------------------------------------------

    def refresh(self) -> None:
        g = self.game
        self.board.set_position(g.position)
        self.board.set_mode(g.mode)

        mi = g.current_move()
        self.board.set_highlight(pegsolve.move_triple(mi) if mi is not None else None)

        plan_names = []
        for step in g.plan:
            frm, _over, to = pegsolve.move_triple(step)
            plan_names.append(
                "{}-{}".format(pegsolve.hole_name(frm), pegsolve.hole_name(to))
            )

        status = g.status()
        self.sidebar.update_view(
            status=status,
            count=g.count(),
            games=g.games(),
            rate=g.solution_rate(),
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

    def attempt_move(self, mi: int) -> None:
        g = self.game
        if g.mode is not Mode.PLAY:
            self.statusBar().showMessage("Press Guided play first.", 2500)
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
            self.statusBar().showMessage("Off-plan but still winnable — re-planned.", 3000)
        elif result is PlayResult.LOSING:
            self.statusBar().showMessage("Dead end. Undo to recover.", 5000)
        else:
            self.statusBar().clearMessage()

    # -- sidebar handlers ------------------------------------------------

    def on_play(self) -> None:
        try:
            self.game.enter_play()
        except ValueError as exc:
            QMessageBox.warning(self, "Cannot start", str(exc))
            return
        self.statusBar().showMessage(
            "Guided play: click the ringed peg, then its landing hole.", 4000
        )
        self.refresh()

    def on_edit(self) -> None:
        self.game.enter_edit()
        self.statusBar().showMessage("Edit mode: click holes to toggle pegs.", 3000)
        self.refresh()

    def on_undo(self) -> None:
        self.game.undo()
        self.refresh()

    def on_reshuffle(self) -> None:
        self.game.reshuffle()
        self.statusBar().showMessage("Sampled a different solution.", 2000)
        self.refresh()

    def on_reset(self) -> None:
        self.game.position = START
        self.game.reset()
        self.statusBar().showMessage("Reset to the standard start.", 2000)
        self.refresh()
