/*!
 * Shared pipeline error type.
 */

use std::path::{Path, PathBuf};

/**
 * Error from any pipeline stage.
 */
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ScoreError {
    pub path: Option<PathBuf>,
    pub line: Option<usize>,
    pub message: String
}

impl ScoreError {
    pub fn new(
        path: Option<&Path>,
        line: Option<usize>,
        message: impl Into<String>
    ) -> Self {
        Self {
            path: path.map(Path::to_path_buf),
            line,
            message: message.into()
        }
    }

    pub fn at_line(line: usize, message: impl Into<String>) -> Self {
        Self::new(None, Some(line), message)
    }
}

impl std::fmt::Display for ScoreError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match (&self.path, self.line) {
            (Some(path), Some(line)) => {
                write!(f, "{}:{}: {}", path.display(), line, self.message)
            }
            (Some(path), None) => write!(f, "{}: {}", path.display(), self.message),
            (None, Some(line)) => write!(f, "line {}: {}", line, self.message),
            (None, None) => write!(f, "{}", self.message)
        }
    }
}

impl std::error::Error for ScoreError {}
