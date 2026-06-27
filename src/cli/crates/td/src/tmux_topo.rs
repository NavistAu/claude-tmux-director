//! Thin tmux command layer for topology operations `tb` deliberately lacks.
use std::process::Command;

#[derive(Debug, thiserror::Error)]
pub enum TmuxError {
    #[error("tmux not running")]
    NotRunning,
    #[error("tmux command failed: {0}")]
    Failed(String),
    #[error(transparent)]
    Io(#[from] std::io::Error),
}

pub type Result<T> = std::result::Result<T, TmuxError>;

pub fn tmux(args: &[&str]) -> Result<String> {
    let out = Command::new("tmux").args(args).output().map_err(|e| {
        if e.kind() == std::io::ErrorKind::NotFound { TmuxError::NotRunning } else { TmuxError::Io(e) }
    })?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr);
        if err.contains("no server running") || err.contains("server not found") {
            return Err(TmuxError::NotRunning);
        }
        return Err(TmuxError::Failed(err.trim().to_string()));
    }
    Ok(String::from_utf8_lossy(&out.stdout).to_string())
}
