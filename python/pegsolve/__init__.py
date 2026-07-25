"""Rust solver core for English peg solitaire.

The compiled extension lives in the `pegsolve.pegsolve` submodule; everything
public is re-exported here so callers can just `import pegsolve`.
"""

from .pegsolve import *  # noqa: F401,F403
