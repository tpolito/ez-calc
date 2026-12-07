//! Where a pad's text lives on disk.
//!
//! Today there is a single scratch buffer, but everything goes through
//! `Document` so that named `.calc` files can be added later without
//! touching the view.

use std::io;
use std::path::{Path, PathBuf};

pub struct Document {
    path: PathBuf,
}

impl Document {
    /// The default scratch buffer, e.g. `~/.local/share/ez-calc/scratch.calc`
    /// on Linux or `~/Library/Application Support/ez-calc/scratch.calc` on macOS.
    pub fn scratch() -> Self {
        let dir = dirs::data_dir().unwrap_or_else(|| PathBuf::from(".")).join("ez-calc");
        Self { path: dir.join("scratch.calc") }
    }

    #[allow(dead_code)] // used once named files land
    pub fn at(path: impl Into<PathBuf>) -> Self {
        Self { path: path.into() }
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn load(&self) -> String {
        std::fs::read_to_string(&self.path).unwrap_or_default()
    }

    /// Atomic save: write a sibling temp file, then rename over the original.
    pub fn save(&self, text: &str) -> io::Result<()> {
        if let Some(dir) = self.path.parent() {
            std::fs::create_dir_all(dir)?;
        }
        let tmp = self.path.with_extension("calc.tmp");
        std::fs::write(&tmp, text)?;
        std::fs::rename(&tmp, &self.path)
    }
}
