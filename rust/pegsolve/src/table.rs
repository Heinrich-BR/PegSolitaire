//! The solution-count table: in-memory layers, validated persistence, cache.

use crate::build;
use crate::state::{canonical, Goal, Position};
use std::fs::File;
use std::io::{self, BufReader, BufWriter, Read, Write};
use std::path::{Path, PathBuf};

const MAGIC: &[u8; 8] = b"PEGSOLV\x01";
const FORMAT_VERSION: u32 = 1;
const BOARD_ID: u32 = 0; // english33

pub struct Table {
    root: Position,
    goal: Goal,
    keys: Vec<Vec<Position>>,
    counts: Vec<Vec<u64>>,
}

pub fn build(root: Position, goal: Goal, progress: &mut dyn FnMut(u32, usize)) -> Table {
    let layers = build::enumerate(root, progress);
    let counts = build::count(&layers, goal, progress);
    Table { root, goal, keys: layers.keys, counts }
}

impl Table {
    pub fn root(&self) -> Position {
        self.root
    }

    pub fn goal(&self) -> Goal {
        self.goal
    }

    /// Downstream solution count, or `None` if the position is not in the table.
    ///
    /// Membership is tested on the canonical form. For a symmetric root such as
    /// `board::START` that is exactly "reachable from the root". For an
    /// asymmetric root it is slightly weaker, which only affects test fixtures.
    pub fn count(&self, pos: Position) -> Option<u64> {
        let pegs = pos.count_ones() as usize;
        if pegs >= self.keys.len() {
            return None;
        }
        build::lookup(&self.keys[pegs], &self.counts[pegs], canonical(pos))
    }

    pub fn is_reachable(&self, pos: Position) -> bool {
        self.count(pos).is_some()
    }

    pub fn total_states(&self) -> usize {
        self.keys.iter().map(|k| k.len()).sum()
    }

    pub fn layer_sizes(&self) -> Vec<usize> {
        self.keys.iter().map(|k| k.len()).collect()
    }

    /// Total positions in the full, non-symmetry-reduced state space, obtained
    /// by summing the orbit size of every stored key.
    pub fn full_state_count(&self) -> u64 {
        use rayon::prelude::*;
        self.keys
            .par_iter()
            .map(|layer| {
                layer.par_iter().map(|&k| crate::state::orbit_size(k) as u64).sum::<u64>()
            })
            .sum()
    }

    /// Per-layer sizes in the full, non-symmetry-reduced state space.
    pub fn layer_full_sizes(&self) -> Vec<u64> {
        use rayon::prelude::*;
        self.keys
            .iter()
            .map(|layer| {
                layer.par_iter().map(|&k| crate::state::orbit_size(k) as u64).sum::<u64>()
            })
            .collect()
    }

    pub fn save(&self, path: &Path) -> io::Result<()> {
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let tmp = path.with_extension("tmp");
        {
            let mut w = BufWriter::new(File::create(&tmp)?);
            w.write_all(MAGIC)?;
            w.write_all(&FORMAT_VERSION.to_le_bytes())?;
            w.write_all(&BOARD_ID.to_le_bytes())?;
            w.write_all(&self.goal.id().to_le_bytes())?;
            w.write_all(&self.root.to_le_bytes())?;
            w.write_all(&(self.keys.len() as u32).to_le_bytes())?;
            for layer in &self.keys {
                w.write_all(&(layer.len() as u64).to_le_bytes())?;
            }
            for layer in &self.keys {
                for &k in layer {
                    w.write_all(&k.to_le_bytes())?;
                }
            }
            for layer in &self.counts {
                for &c in layer {
                    w.write_all(&c.to_le_bytes())?;
                }
            }
            w.flush()?;
        }
        std::fs::rename(&tmp, path)
    }

    pub fn load(path: &Path, root: Position, goal: Goal) -> io::Result<Table> {
        let mut r = BufReader::new(File::open(path)?);

        let mut magic = [0u8; 8];
        r.read_exact(&mut magic)?;
        if &magic != MAGIC {
            return Err(bad("bad magic"));
        }
        if read_u32(&mut r)? != FORMAT_VERSION {
            return Err(bad("format version mismatch"));
        }
        if read_u32(&mut r)? != BOARD_ID {
            return Err(bad("board mismatch"));
        }
        if Goal::from_id(read_u32(&mut r)?) != Some(goal) {
            return Err(bad("goal mismatch"));
        }
        if read_u64(&mut r)? != root {
            return Err(bad("root mismatch"));
        }

        let n_layers = read_u32(&mut r)? as usize;
        if n_layers > 34 {
            return Err(bad("implausible layer count"));
        }
        let mut lens = Vec::with_capacity(n_layers);
        for _ in 0..n_layers {
            lens.push(read_u64(&mut r)? as usize);
        }

        let mut keys = Vec::with_capacity(n_layers);
        for &len in &lens {
            keys.push(read_u64_vec(&mut r, len)?);
        }
        let mut counts = Vec::with_capacity(n_layers);
        for &len in &lens {
            counts.push(read_u64_vec(&mut r, len)?);
        }

        let mut trailing = [0u8; 1];
        if r.read(&mut trailing)? != 0 {
            return Err(bad("trailing bytes after table"));
        }

        Ok(Table { root, goal, keys, counts })
    }
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg.to_string())
}

fn read_u32(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn read_u64(r: &mut impl Read) -> io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn read_u64_vec(r: &mut impl Read, len: usize) -> io::Result<Vec<u64>> {
    let mut out = vec![0u64; len];
    let mut buf = vec![0u8; len * 8];
    r.read_exact(&mut buf)?;
    for (i, chunk) in buf.chunks_exact(8).enumerate() {
        out[i] = u64::from_le_bytes(chunk.try_into().unwrap());
    }
    Ok(out)
}

pub fn cache_path(goal: Goal) -> PathBuf {
    let base = std::env::var_os("XDG_CACHE_HOME")
        .map(PathBuf::from)
        .or_else(|| std::env::var_os("HOME").map(|h| PathBuf::from(h).join(".cache")))
        .unwrap_or_else(std::env::temp_dir);
    base.join("peg_solitaire")
        .join(format!("table-english-{}-v{}.bin", goal.slug(), FORMAT_VERSION))
}

/// Load the cached table if it is valid, otherwise build and cache it.
/// A corrupt or mismatched cache is silently rebuilt rather than reported.
pub fn load_or_build(
    root: Position,
    goal: Goal,
    progress: &mut dyn FnMut(u32, usize),
) -> io::Result<Table> {
    let path = cache_path(goal);
    if path.exists() {
        if let Ok(t) = Table::load(&path, root, goal) {
            return Ok(t);
        }
    }
    let t = build(root, goal, progress);
    t.save(&path)?;
    Ok(t)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::board::from_name;

    fn pos_of(names: &[&str]) -> Position {
        names.iter().fold(0u64, |a, n| a | (1u64 << from_name(n).unwrap()))
    }

    fn fixture() -> Position {
        pos_of(&["d2", "b3", "d3", "e3", "c4", "d4", "e4"])
    }

    fn build_small() -> Table {
        build(fixture(), Goal::AnySinglePeg, &mut |_, _| {})
    }

    fn tmpdir(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("pegsolve-{}-{}", tag, std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn root_is_reachable_and_has_a_positive_count() {
        let t = build_small();
        assert!(t.is_reachable(fixture()));
        assert_eq!(t.count(fixture()), Some(20));
    }

    #[test]
    fn unreachable_positions_report_none() {
        let t = build_small();
        let bogus = pos_of(&["a3", "b3", "c3", "g5"]);
        assert!(!t.is_reachable(bogus));
        assert_eq!(t.count(bogus), None);
    }

    #[test]
    fn count_is_symmetry_invariant_through_the_public_api() {
        let t = build_small();
        let base = t.count(fixture()).unwrap();
        for tr in 0..crate::state::N_SYM {
            let img = crate::state::transform(fixture(), tr);
            assert_eq!(t.count(img), Some(base), "transform {} changed the count", tr);
        }
    }

    #[test]
    fn save_then_load_round_trips() {
        let t = build_small();
        let dir = tmpdir("rt");
        let path = dir.join("t.bin");
        t.save(&path).unwrap();
        let u = Table::load(&path, fixture(), Goal::AnySinglePeg).unwrap();
        assert_eq!(u.total_states(), t.total_states());
        assert_eq!(u.layer_sizes(), t.layer_sizes());
        assert_eq!(u.count(fixture()), t.count(fixture()));
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn save_is_atomic_and_leaves_no_temp_file() {
        let t = build_small();
        let dir = tmpdir("atomic");
        let path = dir.join("t.bin");
        t.save(&path).unwrap();
        assert!(path.exists());
        assert!(!path.with_extension("tmp").exists(), "temp file must be renamed away");
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_rejects_a_mismatched_goal_or_root() {
        let t = build_small();
        let dir = tmpdir("mismatch");
        let path = dir.join("t.bin");
        t.save(&path).unwrap();
        assert!(Table::load(&path, fixture(), Goal::CentreOnly).is_err());
        assert!(Table::load(&path, pos_of(&["d2", "d3"]), Goal::AnySinglePeg).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_rejects_a_truncated_or_extended_file() {
        let t = build_small();
        let dir = tmpdir("trunc");
        let path = dir.join("t.bin");
        t.save(&path).unwrap();
        let bytes = std::fs::read(&path).unwrap();

        std::fs::write(&path, &bytes[..bytes.len() - 8]).unwrap();
        assert!(Table::load(&path, fixture(), Goal::AnySinglePeg).is_err());

        let mut longer = bytes.clone();
        longer.extend_from_slice(&[0u8; 8]);
        std::fs::write(&path, &longer).unwrap();
        assert!(Table::load(&path, fixture(), Goal::AnySinglePeg).is_err());

        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn load_rejects_a_bad_magic() {
        let dir = tmpdir("magic");
        let path = dir.join("t.bin");
        std::fs::write(&path, b"NOTATABLE-------------------------").unwrap();
        assert!(Table::load(&path, fixture(), Goal::AnySinglePeg).is_err());
        std::fs::remove_dir_all(&dir).ok();
    }

    #[test]
    fn cache_paths_differ_per_goal() {
        assert_ne!(cache_path(Goal::AnySinglePeg), cache_path(Goal::CentreOnly));
    }

    #[test]
    fn full_state_count_expands_orbits() {
        let t = build_small();
        assert!(t.full_state_count() >= t.total_states() as u64);
        assert!(t.full_state_count() <= 8 * t.total_states() as u64);
    }
}
