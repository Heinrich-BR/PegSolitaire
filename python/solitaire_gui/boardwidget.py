"""Paints the 33-hole cross and turns clicks into move intents."""

from __future__ import annotations

from PySide6.QtCore import QPointF, QRectF, Qt, Signal
from PySide6.QtGui import QBrush, QColor, QPainter, QPen, QRadialGradient
from PySide6.QtWidgets import QWidget

from .engine import hole_grid
from .game import Mode

BG = QColor("#2a2f3d")
HOLE = QColor("#0d1017")
PEG_LIGHT = QColor("#f2d9a8")
PEG_DARK = QColor("#8a6428")
SRC = QColor("#4ade80")
JUMP = QColor("#f87171")
SEL = QColor("#6ea8fe")


class BoardWidget(QWidget):
    """Renders a position and emits what the user tried to do.

    Knows nothing about the engine: it is given a position and a highlight,
    and reports clicks upward.
    """

    holeClicked = Signal(int)
    moveRequested = Signal(int, int)

    def __init__(self, parent=None) -> None:
        super().__init__(parent)
        self._pos = 0
        self._highlight: tuple[int, int, int] | None = None
        self._mode = Mode.EDIT
        self._selected: int | None = None
        self._grid = hole_grid()
        self.setMinimumSize(360, 360)

    # -- state -----------------------------------------------------------

    def set_position(self, pos: int) -> None:
        self._pos = pos
        self.update()

    def set_highlight(self, triple: tuple[int, int, int] | None) -> None:
        self._highlight = triple
        self.update()

    def set_mode(self, mode: Mode) -> None:
        self._mode = mode
        self._selected = None
        self.update()

    def clear_selection(self) -> None:
        self._selected = None
        self.update()

    @property
    def selected(self) -> int | None:
        return self._selected

    # -- geometry --------------------------------------------------------

    def _cell(self) -> float:
        return min(self.width(), self.height()) / 7.6

    def _origin(self) -> tuple[float, float]:
        cell = self._cell()
        return (self.width() - 7 * cell) / 2, (self.height() - 7 * cell) / 2

    def _rect_for(self, r: int, c: int) -> QRectF:
        cell = self._cell()
        ox, oy = self._origin()
        pad = cell * 0.11
        return QRectF(ox + c * cell + pad, oy + r * cell + pad, cell - 2 * pad, cell - 2 * pad)

    def _hole_at(self, x: float, y: float) -> int | None:
        p = QPointF(x, y)
        for h, r, c in self._grid:
            if self._rect_for(r, c).adjusted(-2, -2, 2, 2).contains(p):
                return h
        return None

    # -- painting --------------------------------------------------------

    def paintEvent(self, _event) -> None:
        p = QPainter(self)
        p.setRenderHint(QPainter.Antialiasing)

        cell = self._cell()
        ox, oy = self._origin()
        p.setPen(Qt.NoPen)
        p.setBrush(BG)
        p.drawRoundedRect(
            QRectF(ox - cell * 0.2, oy - cell * 0.2, 7 * cell + cell * 0.4, 7 * cell + cell * 0.4),
            cell * 0.25,
            cell * 0.25,
        )

        for h, r, c in self._grid:
            rect = self._rect_for(r, c)

            if self._pos & (1 << h):
                g = QRadialGradient(
                    rect.center() - QPointF(rect.width() * 0.16, rect.height() * 0.2),
                    rect.width() * 0.9,
                )
                g.setColorAt(0.0, PEG_LIGHT)
                g.setColorAt(1.0, PEG_DARK)
                p.setBrush(QBrush(g))
            else:
                p.setBrush(HOLE)
            p.setPen(Qt.NoPen)
            p.drawEllipse(rect)

            ring = self._ring_for(h)
            if ring is not None:
                colour, dashed = ring
                pen = QPen(colour, max(2.0, cell * 0.07))
                if dashed:
                    pen.setStyle(Qt.DashLine)
                p.setPen(pen)
                p.setBrush(Qt.NoBrush)
                p.drawEllipse(rect.adjusted(-cell * 0.06, -cell * 0.06, cell * 0.06, cell * 0.06))

        p.end()

    def _ring_for(self, hole: int):
        """Returns `(colour, dashed)` or None."""
        if self._selected == hole:
            return SEL, False
        if self._highlight is None:
            return None
        frm, over, to = self._highlight
        if hole == frm:
            return SRC, False
        if hole == over:
            return JUMP, False
        if hole == to:
            return SRC, True
        return None

    # -- interaction -----------------------------------------------------

    def mousePressEvent(self, event) -> None:
        h = self._hole_at(event.position().x(), event.position().y())
        if h is None:
            self._selected = None
            self.update()
            return

        if self._mode is Mode.EDIT:
            self.holeClicked.emit(h)
            return

        if self._selected is None:
            if self._pos & (1 << h):
                self._selected = h
                self.update()
            return

        if h == self._selected:
            self._selected = None
            self.update()
            return

        frm, self._selected = self._selected, None
        self.update()
        self.moveRequested.emit(frm, h)
