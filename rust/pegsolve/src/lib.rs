//! Peg solitaire solver core, exposed to Python via PyO3.

pub mod board;
pub mod build;
pub mod plan;
pub mod state;
pub mod table;

#[cfg(test)]
mod reference;

use pyo3::exceptions::{PyIOError, PyValueError};
use pyo3::prelude::*;

fn goal_from_str(s: &str) -> PyResult<state::Goal> {
    match s {
        "any" => Ok(state::Goal::AnySinglePeg),
        "centre" | "center" => Ok(state::Goal::CentreOnly),
        other => Err(PyValueError::new_err(format!(
            "unknown goal {:?}; expected \"any\" or \"centre\"",
            other
        ))),
    }
}

#[pyfunction]
fn version() -> &'static str {
    env!("CARGO_PKG_VERSION")
}

#[pyfunction]
fn hole_name(h: u8) -> PyResult<String> {
    if (h as usize) >= board::N_HOLES {
        return Err(PyValueError::new_err("hole index out of range"));
    }
    Ok(board::name(h))
}

#[pyfunction]
fn hole_from_name(s: &str) -> Option<u8> {
    board::from_name(s)
}

#[pyfunction]
fn hole_coords(h: u8) -> PyResult<(u8, u8)> {
    if (h as usize) >= board::N_HOLES {
        return Err(PyValueError::new_err("hole index out of range"));
    }
    Ok(board::COORDS[h as usize])
}

#[pyfunction]
fn legal_moves(pos: u64) -> Vec<usize> {
    state::legal_moves(pos)
}

#[pyfunction]
fn apply_move(pos: u64, mi: usize) -> PyResult<u64> {
    if mi >= board::N_MOVES {
        return Err(PyValueError::new_err("move index out of range"));
    }
    Ok(state::apply(pos, mi))
}

#[pyfunction]
fn move_triple(mi: usize) -> PyResult<(u8, u8, u8)> {
    if mi >= board::N_MOVES {
        return Err(PyValueError::new_err("move index out of range"));
    }
    let m = board::MOVES[mi];
    Ok((m.from, m.over, m.to))
}

/// The solution-count table.
///
/// Deliberately *not* `unsendable`: the GUI builds it on a worker thread and
/// then hands it to the main thread. The underlying data is plain `Vec<u64>`,
/// so this is sound.
#[pyclass(name = "Table")]
struct PyTable {
    inner: table::Table,
}

#[pymethods]
impl PyTable {
    /// Load the cached table for `goal`, building and caching it if absent.
    /// `progress` is called as `progress(pegs, entries)` after each layer.
    ///
    /// This holds the GIL for the whole build. That is fine: the GUI runs it on
    /// a `QThread` with nothing else to do, and the progress callback still
    /// fires so the dialog updates. `allow_threads` is not an option here
    /// because the callback needs the GIL.
    #[staticmethod]
    #[pyo3(signature = (goal="any", progress=None))]
    fn load_or_build(py: Python<'_>, goal: &str, progress: Option<PyObject>) -> PyResult<PyTable> {
        let g = goal_from_str(goal)?;
        let mut cb = |pegs: u32, n: usize| {
            if let Some(f) = &progress {
                let _ = f.call1(py, (pegs, n));
            }
        };
        let inner = table::load_or_build(board::START, g, &mut cb)
            .map_err(|e| PyIOError::new_err(e.to_string()))?;
        Ok(PyTable { inner })
    }

    /// Build a table from an arbitrary root without touching the cache.
    #[staticmethod]
    #[pyo3(signature = (root, goal="any"))]
    fn build_from(py: Python<'_>, root: u64, goal: &str) -> PyResult<PyTable> {
        let g = goal_from_str(goal)?;
        let inner = py.allow_threads(|| table::build(root, g, &mut |_, _| {}));
        Ok(PyTable { inner })
    }

    fn count(&self, pos: u64) -> Option<u64> {
        self.inner.count(pos)
    }

    fn games(&self, pos: u64) -> Option<u128> {
        self.inner.games(pos)
    }

    /// Fraction of downstream playthroughs that win, in `[0, 1]`.
    fn solution_rate(&self, pos: u64) -> Option<f64> {
        self.inner.solution_rate(pos)
    }

    fn is_reachable(&self, pos: u64) -> bool {
        self.inner.is_reachable(pos)
    }

    fn total_states(&self) -> usize {
        self.inner.total_states()
    }

    fn layer_sizes(&self) -> Vec<usize> {
        self.inner.layer_sizes()
    }

    fn move_options(&self, pos: u64) -> Vec<(usize, u8, u8, u8, u64, u128)> {
        plan::move_options(&self.inner, pos)
            .into_iter()
            .map(|o| (o.index, o.from, o.over, o.to, o.count, o.games))
            .collect()
    }

    #[pyo3(signature = (pos, seed=None))]
    fn sample_solution(&self, pos: u64, seed: Option<u64>) -> Option<Vec<usize>> {
        plan::sample_solution(&self.inner, pos, seed)
    }
}

#[pymodule]
fn pegsolve(m: &Bound<'_, PyModule>) -> PyResult<()> {
    m.add("N_HOLES", board::N_HOLES)?;
    m.add("N_MOVES", board::N_MOVES)?;
    m.add("CENTRE", board::CENTRE)?;
    m.add("START", board::START)?;
    m.add("FULL", board::FULL)?;
    m.add_function(wrap_pyfunction!(version, m)?)?;
    m.add_function(wrap_pyfunction!(hole_name, m)?)?;
    m.add_function(wrap_pyfunction!(hole_from_name, m)?)?;
    m.add_function(wrap_pyfunction!(hole_coords, m)?)?;
    m.add_function(wrap_pyfunction!(legal_moves, m)?)?;
    m.add_function(wrap_pyfunction!(apply_move, m)?)?;
    m.add_function(wrap_pyfunction!(move_triple, m)?)?;
    m.add_class::<PyTable>()?;
    Ok(())
}
