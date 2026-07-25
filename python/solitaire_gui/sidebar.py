"""Analysis panel: solution count, planned line, per-move breakdown."""

from __future__ import annotations

from PySide6.QtCore import Qt, Signal
from PySide6.QtGui import QColor
from PySide6.QtWidgets import (
    QFrame,
    QHBoxLayout,
    QLabel,
    QListWidget,
    QListWidgetItem,
    QPushButton,
    QVBoxLayout,
    QWidget,
)

from .engine import format_count, format_percent
from .game import Mode

LABEL_CSS = "font-size:10px; letter-spacing:1px; color:#5b6472;"
GREEN = QColor("#15803d")
GREY = QColor("#9aa0a6")


def _label(text: str, css: str) -> QLabel:
    lab = QLabel(text)
    lab.setStyleSheet(css)
    return lab


class Sidebar(QWidget):
    """Read-only view of the analysis, plus the control buttons."""

    undoClicked = Signal()
    reshuffleClicked = Signal()
    resetClicked = Signal()
    editClicked = Signal()
    playClicked = Signal()
    moveChosen = Signal(int)

    def __init__(self, parent=None) -> None:
        super().__init__(parent)
        self.setFixedWidth(300)
        root = QVBoxLayout(self)
        root.setContentsMargins(16, 16, 16, 16)
        root.setSpacing(8)

        root.addWidget(_label("SOLUTIONS FROM HERE", LABEL_CSS))
        self.count_label = _label("--", "font-size:22px; font-weight:700;")
        self.count_label.setTextInteractionFlags(Qt.TextSelectableByMouse)
        root.addWidget(self.count_label)

        self.rate_label = _label("", "font-size:13px;")
        self.rate_label.setWordWrap(True)
        root.addWidget(self.rate_label)

        self.meta_label = _label("", "color:#5b6472; font-size:12px;")
        root.addWidget(self.meta_label)

        self.status_label = _label("", "font-size:12px;")
        self.status_label.setWordWrap(True)
        root.addWidget(self.status_label)

        line = QFrame()
        line.setFrameShape(QFrame.HLine)
        root.addWidget(line)

        root.addWidget(_label("PLANNED LINE", LABEL_CSS))
        self.plan_list = QListWidget()
        self.plan_list.setStyleSheet("font-family:monospace; font-size:12px;")
        root.addWidget(self.plan_list, 3)

        root.addWidget(_label("MOVE BREAKDOWN", LABEL_CSS))
        self.moves_list = QListWidget()
        self.moves_list.setStyleSheet("font-family:monospace; font-size:12px;")
        self.moves_list.setToolTip(
            "Solutions and win rate after each legal move.\nDouble-click a move to play it."
        )
        self.moves_list.itemDoubleClicked.connect(self._emit_move)
        root.addWidget(self.moves_list, 2)

        row1 = QHBoxLayout()
        self.btn_play = QPushButton("Guided play")
        self.btn_edit = QPushButton("Edit position")
        row1.addWidget(self.btn_play)
        row1.addWidget(self.btn_edit)
        row2 = QHBoxLayout()
        self.btn_undo = QPushButton("Undo")
        self.btn_reshuffle = QPushButton("Reshuffle")
        self.btn_reset = QPushButton("Reset")
        row2.addWidget(self.btn_undo)
        row2.addWidget(self.btn_reshuffle)
        row2.addWidget(self.btn_reset)
        root.addLayout(row1)
        root.addLayout(row2)

        self.btn_play.clicked.connect(self.playClicked)
        self.btn_edit.clicked.connect(self.editClicked)
        self.btn_undo.clicked.connect(self.undoClicked)
        self.btn_reshuffle.clicked.connect(self.reshuffleClicked)
        self.btn_reset.clicked.connect(self.resetClicked)

    def _emit_move(self, item: QListWidgetItem) -> None:
        mi = item.data(Qt.UserRole)
        if mi is not None:
            self.moveChosen.emit(int(mi))

    def update_view(
        self, *, status, count, games, rate, pegs, plan_names, options, mode
    ) -> None:
        if status == "unreachable":
            self.count_label.setText("--")
            self.status_label.setText(
                "This position cannot arise from the standard centre-empty start."
            )
            self.status_label.setStyleSheet("color:#b91c1c; font-size:12px; font-weight:600;")
        elif status == "dead_end":
            self.count_label.setText("0")
            self.status_label.setText("Dead end. No solutions from here — undo a move.")
            self.status_label.setStyleSheet("color:#a16207; font-size:12px; font-weight:600;")
        else:
            self.count_label.setText(format_count(count or 0))
            self.status_label.setText("Reachable from the standard start.")
            self.status_label.setStyleSheet("color:#15803d; font-size:12px;")

        if status == "unreachable" or games is None:
            self.rate_label.setText("")
        else:
            self.rate_label.setText(
                "<b>{}</b> of {} playthroughs win".format(
                    format_percent(rate or 0.0), format_count(games)
                )
            )
            self.rate_label.setStyleSheet("font-size:13px; color:#1f2937;")

        self.meta_label.setText(
            "{} pegs · {} moves to a win".format(pegs, max(0, pegs - 1))
        )

        self.plan_list.clear()
        if plan_names:
            for i, nm in enumerate(plan_names):
                item = QListWidgetItem(("▶ " if i == 0 else "   ") + nm)
                if i == 0:
                    item.setForeground(GREEN)
                self.plan_list.addItem(item)
        else:
            self.plan_list.addItem(QListWidgetItem("(no plan)"))

        self.moves_list.clear()
        for opt in options:
            item = QListWidgetItem(
                "{:<8}{:>14}{:>12}".format(
                    opt.name, format_count(opt.count), format_percent(opt.rate)
                )
            )
            item.setData(Qt.UserRole, opt.index)
            if opt.count == 0:
                item.setForeground(GREY)
            self.moves_list.addItem(item)

        playing = mode is Mode.PLAY
        self.btn_play.setEnabled(not playing and status == "ok")
        self.btn_edit.setEnabled(playing)
        self.btn_undo.setEnabled(playing)
        self.btn_reshuffle.setEnabled(playing and status == "ok")
