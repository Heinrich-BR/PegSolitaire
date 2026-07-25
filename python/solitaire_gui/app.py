"""Entry point."""

from __future__ import annotations

import sys

from PySide6.QtWidgets import QApplication

from .mainwindow import MainWindow, load_engine_with_progress


def main() -> int:
    app = QApplication(sys.argv)
    app.setApplicationName("Peg Solitaire")
    engine = load_engine_with_progress(app)
    window = MainWindow(engine)
    window.show()
    return app.exec()


if __name__ == "__main__":
    raise SystemExit(main())
