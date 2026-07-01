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

/// Run a tmux command and return its stdout.
///
/// Test-isolation override: if `TD_TMUX_SOCKET` is set and non-empty the function
/// prepends `-L <socket>` so that the command targets a private tmux server instead
/// of the user's default server. This env var must never be set in production.
pub fn tmux(args: &[&str]) -> Result<String> {
    let mut cmd = Command::new("tmux");
    if let Ok(sock) = std::env::var("TD_TMUX_SOCKET")
        && !sock.is_empty() { cmd.arg("-L").arg(sock); }
    cmd.args(args);
    let out = cmd.output().map_err(|e| {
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

/// Create a detached session; returns its `$id`. `cwd` sets start dir (`-c`).
pub fn new_session(live_name: &str, cwd: &str) -> Result<String> {
    let out = tmux(&["new-session", "-d", "-s", live_name, "-c", cwd, "-P", "-F", "#{session_id}"])?;
    Ok(out.trim().to_string())
}
/// Create a window in a session (`$id` or live name target); returns `@id`.
/// `name` sets the window's live name (`-n`).
pub fn new_window(session_target: &str, name: &str, cwd: &str) -> Result<String> {
    let out = tmux(&["new-window", "-d", "-t", session_target, "-n", name, "-c", cwd, "-P", "-F", "#{window_id}"])?;
    Ok(out.trim().to_string())
}
/// Split a pane (`%id` target); returns the new pane `%id`. `horiz` → `-h`.
pub fn split_pane(pane_target: &str, horiz: bool, cwd: &str) -> Result<String> {
    let dir = if horiz { "-h" } else { "-v" };
    let out = tmux(&["split-window", dir, "-d", "-t", pane_target, "-c", cwd, "-P", "-F", "#{pane_id}"])?;
    Ok(out.trim().to_string())
}
pub fn kill_pane(id: &str) -> Result<()> { ignore_gone(tmux(&["kill-pane", "-t", id])) }
pub fn kill_window(id: &str) -> Result<()> { ignore_gone(tmux(&["kill-window", "-t", id])) }
pub fn kill_session(id: &str) -> Result<()> { ignore_gone(tmux(&["kill-session", "-t", id])) }

/// Tolerate only "object not found / already gone" errors from a kill command.
/// All other failures (permission denied, unexpected output, etc.) propagate.
fn ignore_gone(r: Result<String>) -> Result<()> {
    match r {
        Ok(_) => Ok(()),
        Err(TmuxError::Failed(msg))
            if msg.contains("can't find") || msg.contains("not found") || msg.contains("no such") => Ok(()),
        Err(e) => Err(e),
    }
}

/// Read a user option at EXACTLY one scope (no tmux option inheritance).
/// `scope` is `"-p"` (pane), `"-w"` (window), or `""` (session default).
/// Returns `None` if the option is unset or empty at that exact scope.
pub fn get_scoped_option(scope: &str, id: &str, key: &str) -> Option<String> {
    let mut args = vec!["show-options"];
    if !scope.is_empty() { args.push(scope); }
    args.extend(["-q", "-v", "-t", id, key]);
    match tmux(&args) {
        Ok(v) => {
            let t = v.trim();
            if t.is_empty() { None } else { Some(t.to_string()) }
        }
        Err(_) => None,
    }
}

/// Set the label option on a window or session.
///
/// Windows use `@td_w` (not `@td`) to avoid tmux's option inheritance shadowing the
/// session-scoped `@td` when `#{@td}` is formatted from a `list-sessions` call.
pub fn set_window_label(id: &str, path: &str) -> Result<()> { tmux(&["set-option", "-w", "-t", id, "@td_w", path]).map(|_| ()) }
pub fn set_session_label(id: &str, path: &str) -> Result<()> { tmux(&["set-option", "-t", id, "@td", path]).map(|_| ()) }
/// Set `@tb_name` + `@tb_ns` on a pane (interop with `tb`).
pub fn set_pane_label(id: &str, path: &str, ns: &str) -> Result<()> {
    tmux(&["set-option", "-p", "-t", id, "@tb_name", path])?;
    tmux(&["set-option", "-p", "-t", id, "@tb_ns", ns])?;
    Ok(())
}
/// First pane id of a window (`@id` target).
pub fn first_pane_of(window_id: &str) -> Result<String> {
    let out = tmux(&["list-panes", "-t", window_id, "-F", "#{pane_id}"])?;
    out.lines().next().map(|s| s.to_string()).ok_or_else(|| TmuxError::Failed("no pane in new window".into()))
}
pub fn rename_session(id: &str, new_name: &str) -> Result<()> { tmux(&["rename-session", "-t", id, new_name]).map(|_| ()) }
pub fn rename_window(id: &str, name: &str) -> Result<()> { tmux(&["rename-window", "-t", id, name]).map(|_| ()) }
pub fn session_name_exists(name: &str) -> bool {
    tmux(&["has-session", "-t", format!("={}", name).as_str()]).is_ok()
}
pub fn cwd() -> String { std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_else(|_| ".".into()) }
