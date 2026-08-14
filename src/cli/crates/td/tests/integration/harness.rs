use std::process::{Command, Output};
use std::sync::atomic::{AtomicU64, Ordering};

static COUNTER: AtomicU64 = AtomicU64::new(0);

/// A private tmux server started on a unique socket for test isolation.
/// The server is killed when `Server` is dropped.
pub struct Server {
    pub socket: String,
}

impl Server {
    pub fn new() -> Self {
        let n = COUNTER.fetch_add(1, Ordering::Relaxed);
        let socket = format!("tdtest-{}-{}", std::process::id(), n);

        // Start the server with a seed session so tmux doesn't complain about
        // an empty server, and td's capture() has something to enumerate.
        //
        // `-f /dev/null` is CRITICAL: it starts the private server with an EMPTY
        // config so it never sources the user's ~/.config/tmux/tmux.conf. Without
        // this, every test server (dozens per run) re-runs the user's full
        // oh-my-tmux startup (run-shell/_apply_configuration/set-environment -g),
        // which thrashes their environment and looks like their session's config
        // repeatedly reloading. The private server is pinned to its own socket, so
        // an empty config does not affect td's behaviour under test.
        let status = Command::new("tmux")
            .args([
                "-L",
                &socket,
                "-f",
                "/dev/null",
                "new-session",
                "-d",
                "-s",
                "seed",
                "-x",
                "80",
                "-y",
                "24",
            ])
            .status()
            .expect("failed to spawn tmux for test server");
        if !status.success() {
            panic!("tmux new-session failed for socket {socket}: {status}");
        }

        Server { socket }
    }

    /// Run `td` (the built binary) with `TD_TMUX_SOCKET` set to this server's socket.
    pub fn td(&self, args: &[&str]) -> TdOutput {
        let bin = env!("CARGO_BIN_EXE_td");
        let out = Command::new(bin)
            .env("TD_TMUX_SOCKET", &self.socket)
            .args(args)
            .output()
            .expect("failed to run td binary");
        TdOutput::from(out)
    }

    /// Run a raw tmux command against this server's socket (for test-side setup/inspection).
    pub fn tmux(&self, args: &[&str]) -> Output {
        Command::new("tmux")
            .arg("-L")
            .arg(&self.socket)
            .args(args)
            .output()
            .expect("failed to run tmux")
    }
}

impl Drop for Server {
    fn drop(&mut self) {
        let _ = Command::new("tmux")
            .args(["-L", &self.socket, "kill-server"])
            .output();
    }
}

// ---------------------------------------------------------------------------
// TdOutput — wraps a completed `td` process
// ---------------------------------------------------------------------------

pub struct TdOutput {
    pub stdout: String,
    pub stderr: String,
    pub code: i32,
}

impl TdOutput {
    fn from(out: Output) -> Self {
        TdOutput {
            stdout: String::from_utf8_lossy(&out.stdout).to_string(),
            stderr: String::from_utf8_lossy(&out.stderr).to_string(),
            code: out.status.code().unwrap_or(-1),
        }
    }

    /// Parse stdout as JSON.
    pub fn json(&self) -> serde_json::Value {
        serde_json::from_str(&self.stdout).unwrap_or_else(|e| {
            panic!(
                "stdout is not valid JSON: {e}\nstdout={}\nstderr={}",
                self.stdout, self.stderr
            )
        })
    }

    /// Parse stderr as JSON (used for error responses that td writes to stderr).
    pub fn json_err(&self) -> serde_json::Value {
        serde_json::from_str(&self.stderr).unwrap_or_else(|e| {
            panic!(
                "stderr is not valid JSON: {e}\nstdout={}\nstderr={}",
                self.stdout, self.stderr
            )
        })
    }

    /// Assert exit code == 0; panic with stdout/stderr if not.
    pub fn assert_success(&self) {
        if self.code != 0 {
            panic!(
                "td exited with code {}\nstdout: {}\nstderr: {}",
                self.code, self.stdout, self.stderr
            );
        }
    }

    /// Assert exit code != 0; panic with stdout/stderr if it succeeded unexpectedly.
    pub fn assert_failure(&self) {
        if self.code == 0 {
            panic!(
                "td unexpectedly succeeded (code 0)\nstdout: {}\nstderr: {}",
                self.stdout, self.stderr
            );
        }
    }
}
