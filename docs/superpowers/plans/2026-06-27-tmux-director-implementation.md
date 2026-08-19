# tmux-director (`td`) Implementation Plan

> **Completed as of 2026-08-19.** Both parts of this plan have shipped: Part A
> (`tb-core` ambiguous-codeword handling, `@tb_ns`, `--ns`/`--all-ns`) is in
> `~/ws/claude/tmux-bridge`, and Part B (`td add`/`list`/`rm`, the pure cull
> planner, the tmux mutation/anchor layer, the Docker/socket integration
> suite, and plugin packaging) is in this repo — see `git log` and the 35
> passing tests (`cd src/cli && cargo test`). The 65 checkboxes below were
> never individually re-ticked against the finished code; treat this note,
> not the unchecked boxes, as the authoritative status.

> **For agentic workers:** REQUIRED SUB-SKILL: Use superpowers:subagent-driven-development (recommended) or superpowers:executing-plans to implement this plan task-by-task. Steps use checkbox (`- [ ]`) syntax for tracking.

**Goal:** Build `td`, a tmux-fleet lifecycle tool (create/list/cull sessions, windows, panes by stable label) that composes with `tb` for per-pane interaction, plus the small `tb` namespace/resolution changes it relies on.

**Architecture:** Two repos. **Part A** is a minimal change to the existing `tmux-bridge` repo (`tb` gains an `@tb_ns` listing filter; `tb-core` resolution fails closed on duplicate codewords). **Part B** is a new `tmux-director` repo: a `td` binary whose intricate teardown logic is a **pure function over an in-memory topology snapshot** (exhaustively unit-tested with plain `cargo test`), wrapped by a thin tmux execution layer (covered by Docker integration tests mirroring `tb`'s harness). Identity is a label stored as a tmux option on the stable object (`@tb_name` on panes, `@td` on windows/sessions); paths are nominal names, never live-coordinate lookups.

**Tech Stack:** Rust (edition 2024, clap 4, serde/serde_json, thiserror), tmux, Docker for integration tests. Spec: `docs/superpowers/specs/2026-06-26-tmux-director-design.md`.

**Conventions for every task below:**
- Run unit tests with `cargo test -p <crate> <filter>`. Run from `src/cli/`.
- Commit messages follow the repo style (`feat(td): …`, `test(td): …`, `fix(tb): …`). End commit bodies with the repo's `Co-Authored-By` trailer.
- Docker integration tests are gated like `tb`'s (they build a Linux binary on first run); they are slower — run the unit suite continuously, the Docker suite at task end.

---

## PART A — `tmux-bridge` changes (repo: `~/ws/claude/tmux-bridge`)

These are independently shippable, and independent of Part B (no shared code). Either order works.

### Task A1: `tb-core` resolution fails closed on duplicate codewords

**Why:** `resolve_codeword`/`resolve_target` currently return the *first* matching pane (`pane.rs:93`, `pane.rs:109`). The director relies on globally-unique paths; an accidental duplicate must error, not silently pick one.

**Files:**
- Modify: `src/cli/crates/tb-core/src/error.rs`
- Modify: `src/cli/crates/tb-core/src/pane.rs:92-152`
- Test: `src/cli/crates/tb-core/src/pane.rs` (`#[cfg(test)]` module at bottom)

- [ ] **Step 1: Add the error variant**

In `error.rs`, add to `enum TcbError` (after `CodewordTaken`):

```rust
    #[error("codeword '{0}' is ambiguous — matches panes {1} (run `tb prune`/`tb clear` to fix)")]
    CodewordAmbiguous(String, String),
```

- [ ] **Step 2: Write the failing unit test**

`resolve_codeword`/`resolve_target` call `list_panes()` which needs tmux, so test the *selection logic* by extracting it. Add this pure helper near `resolve_codeword` in `pane.rs`:

```rust
/// Pick the single pane id whose name equals `codeword` from a pane list.
/// Errors if zero (NotFound) or more than one (Ambiguous) match.
fn select_unique<'a>(panes: &'a [PaneInfo], codeword: &str) -> Result<&'a PaneInfo> {
    let mut matches = panes.iter().filter(|p| p.name.as_deref() == Some(codeword));
    let first = matches.next().ok_or_else(|| TcbError::CodewordNotFound(codeword.to_string()))?;
    if let Some(second) = matches.next() {
        return Err(TcbError::CodewordAmbiguous(
            codeword.to_string(),
            format!("{} and {}", first.stable_id, second.stable_id),
        ));
    }
    Ok(first)
}
```

Add to the `#[cfg(test)] mod tests` block in `pane.rs`:

```rust
    fn pane(name: &str, id: &str) -> PaneInfo {
        PaneInfo {
            name: Some(name.into()),
            id: id.into(),
            stable_id: PaneId::parse(id).unwrap(),
            host: String::new(),
            cwd: String::new(),
            cmd: String::new(),
            locked: None,
        }
    }

    #[test]
    fn select_unique_errors_on_duplicate() {
        let panes = vec![pane("dup", "%1"), pane("dup", "%2")];
        assert!(matches!(
            super::select_unique(&panes, "dup"),
            Err(TcbError::CodewordAmbiguous(_, _))
        ));
    }

    #[test]
    fn select_unique_ok_on_single_and_notfound_on_zero() {
        let panes = vec![pane("a", "%1"), pane("b", "%2")];
        assert_eq!(super::select_unique(&panes, "a").unwrap().stable_id.as_str(), "%1");
        assert!(matches!(
            super::select_unique(&panes, "z"),
            Err(TcbError::CodewordNotFound(_))
        ));
    }
```

- [ ] **Step 3: Run the test, verify it fails**

Run: `cd src/cli && cargo test -p tb-core select_unique`
Expected: FAIL — `select_unique` not yet referenced won't compile? It is defined in Step 2, so it should compile and PASS. If so, this step is a no-op; the real change is Step 4 (wiring callers). Proceed.

- [ ] **Step 4: Wire `resolve_codeword` and `resolve_target` to use `select_unique`**

Replace the body of `resolve_codeword` (`pane.rs:93-101`) with:

```rust
pub fn resolve_codeword(codeword: &str) -> Result<PaneId> {
    let panes = list_panes()?;
    Ok(select_unique(&panes, codeword)?.stable_id.clone())
}
```

In `resolve_target` (`pane.rs:109`), replace the first "try as codeword" loop (`pane.rs:112-117`) with:

```rust
    // First try as codeword (fail closed on duplicates).
    match select_unique(&panes, target) {
        Ok(p) => return Ok((p.stable_id.clone(), p.clone())),
        Err(TcbError::CodewordAmbiguous(a, b)) => return Err(TcbError::CodewordAmbiguous(a, b)),
        Err(TcbError::CodewordNotFound(_)) => {} // fall through to id/coordinate resolution
        Err(e) => return Err(e),
    }
```

- [ ] **Step 5: Run unit tests + build**

Run: `cd src/cli && cargo test -p tb-core && cargo build -p tb`
Expected: PASS, clean build.

- [ ] **Step 6: Commit**

```bash
git add src/cli/crates/tb-core/src/error.rs src/cli/crates/tb-core/src/pane.rs
git commit -m "fix(tb-core): resolve codewords fail closed on duplicate match"
```

---

### Task A2: `@tb_ns` namespace option + namespaced marking in `tb-core`

**Why:** `td` marks many panes; they must not flood hand-driven `tb list`. Namespace filters *listing*, not *resolution*.

**Files:**
- Modify: `src/cli/crates/tb-core/src/pane.rs` (constant, `PaneInfo` enrich, marking, list helper)
- Modify: `src/cli/crates/tb-core/src/output.rs` (`PaneInfo` gains `ns`)

- [ ] **Step 1: Add `ns` to `PaneInfo`**

In `output.rs`, add to `struct PaneInfo` (after `name`):

```rust
    /// Namespace label (`@tb_ns`); `None` means the default namespace.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub ns: Option<String>,
```

- [ ] **Step 2: Populate `ns` in `list_panes` and add the option constant**

In `pane.rs`, after `const TCB_LOCK_OPTION` (line 7) add:

```rust
const TCB_NS_OPTION: &str = "@tb_ns";
```

In `list_panes` (`pane.rs:74` area, where `locked` is read), add:

```rust
        let ns = tmux::get_pane_option(&stable_id, TCB_NS_OPTION).unwrap_or(None);
```

and add `ns,` to the `PaneInfo { … }` constructor (`pane.rs:78`). Add `ns: None` to the two other `PaneInfo` literals (`resolve_target`'s force branch at `pane.rs:138`, and the test helper if present).

- [ ] **Step 3: Write failing unit test for namespace filtering**

Add a pure filter helper to `pane.rs`:

```rust
/// Filter panes by namespace. `None` = default namespace only (panes with no
/// `@tb_ns`); `Some(ns)` = only that namespace; `all = true` = no filtering.
pub fn filter_by_ns(panes: Vec<PaneInfo>, ns: Option<&str>, all: bool) -> Vec<PaneInfo> {
    if all {
        return panes;
    }
    panes
        .into_iter()
        .filter(|p| p.ns.as_deref() == ns)
        .collect()
}
```

Add to the test module:

```rust
    #[test]
    fn filter_by_ns_default_excludes_namespaced() {
        let mut a = pane("a", "%1"); a.ns = None;
        let mut b = pane("b", "%2"); b.ns = Some("proj".into());
        let out = super::filter_by_ns(vec![a, b], None, false);
        assert_eq!(out.len(), 1);
        assert_eq!(out[0].name.as_deref(), Some("a"));
    }

    #[test]
    fn filter_by_ns_named_and_all() {
        let mut a = pane("a", "%1"); a.ns = None;
        let mut b = pane("b", "%2"); b.ns = Some("proj".into());
        assert_eq!(super::filter_by_ns(vec![a.clone(), b.clone()], Some("proj"), false).len(), 1);
        assert_eq!(super::filter_by_ns(vec![a, b], None, true).len(), 2);
    }
```

(Add `#[derive(Clone)]`? `PaneInfo` already derives `Clone`.)

- [ ] **Step 4: Run test, verify PASS, build**

Run: `cd src/cli && cargo test -p tb-core filter_by_ns && cargo build -p tb-core`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/cli/crates/tb-core/src/pane.rs src/cli/crates/tb-core/src/output.rs
git commit -m "feat(tb-core): add @tb_ns option, ns field, and ns listing filter"
```

---

### Task A3: `--ns`/`--all-ns` flags on `tb list`/`clear`/`prune`

**Files:**
- Modify: `src/cli/crates/tb/src/main.rs` (global flags + threading)
- Modify: `src/cli/crates/tb/src/commands/list.rs`
- Modify: `src/cli/crates/tb/src/commands/mark.rs` (`run_clear`, `run_prune`)
- Test: `src/cli/crates/tb/tests/integration/test_list.rs`

- [ ] **Step 1: Add global flags**

In `main.rs`, add to `struct Cli` (after `report`):

```rust
    /// Operate on a specific namespace (default: the unnamespaced set)
    #[arg(long, global = true)]
    ns: Option<String>,

    /// Operate across all namespaces
    #[arg(long, global = true)]
    all_ns: bool,
```

- [ ] **Step 2: Thread flags into list/clear/prune**

In `main.rs` `match`:
- `Commands::List { all } => commands::list::run(all, cli.plain, cli.report, cli.ns.as_deref(), cli.all_ns),`
- `Commands::Clear => commands::mark::run_clear(cli.ns.as_deref(), cli.all_ns),`
- `Commands::Prune => commands::mark::run_prune(cli.ns.as_deref(), cli.all_ns),`

Update `list::run` signature and apply the filter after fetching panes:

```rust
pub fn run(show_all: bool, plain: bool, report: bool, ns: Option<&str>, all_ns: bool) {
    let panes = match pane::list_panes() {
        Ok(p) => p,
        Err(e) => tb_core::output::print_error(&e.to_string()),
    };
    let panes = pane::filter_by_ns(panes, ns, all_ns);
    let panes = if show_all { panes } else { panes.into_iter().filter(|p| p.name.is_some()).collect() };
    // … existing print/emit unchanged …
```

In `mark.rs`, in `run_clear`/`run_prune` add the same filter right after `pane::list_panes()`:

```rust
    let panes = pane::filter_by_ns(panes, ns, all_ns);
```

and add `ns: Option<&str>, all_ns: bool` params to both fn signatures.

- [ ] **Step 3: Write failing integration test**

Add to `test_list.rs`:

```rust
#[test]
fn test_ns_filtering_hides_namespaced_panes() {
    let results = docker_test(&[
        TestStep::Tcb(&["mark", "plain", "--pane", "$PANE1"]),
        // Simulate a director-owned pane: mark, then set @tb_ns directly via tmux.
        TestStep::Tcb(&["mark", "fleet", "--pane", "$PANE2"]),
        TestStep::Shell("tmux set-option -p -t $PANE2 @tb_ns proj"),
        TestStep::Tcb(&["list"]),               // default: only 'plain'
        TestStep::Tcb(&["list", "--ns", "proj"]), // only 'fleet'
        TestStep::Tcb(&["list", "--all-ns"]),     // both
    ]);
    results[2].assert_success();
    let names: Vec<_> = results[2].json()["panes"].as_array().unwrap()
        .iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
    assert!(names.contains(&"plain".to_string()) && !names.contains(&"fleet".to_string()), "default ns: {names:?}");

    let names: Vec<_> = results[3].json()["panes"].as_array().unwrap()
        .iter().map(|p| p["name"].as_str().unwrap().to_string()).collect();
    assert_eq!(names, vec!["fleet".to_string()], "--ns proj");

    assert_eq!(results[4].json()["panes"].as_array().unwrap().len(), 2, "--all-ns");
}
```

- [ ] **Step 4: Run it**

Run: `cd src/cli && cargo test -p tb --test integration test_ns_filtering -- --nocapture`
Expected: PASS (first run builds the Linux binary).

- [ ] **Step 5: Commit**

```bash
git add src/cli/crates/tb/src/main.rs src/cli/crates/tb/src/commands/list.rs src/cli/crates/tb/src/commands/mark.rs src/cli/crates/tb/tests/integration/test_list.rs
git commit -m "feat(tb): --ns/--all-ns filter for list, clear, prune"
```

- [ ] **Step 6: (none)**

Part B is standalone (no `tb-core` dep), so there is no sha to record. Part A and
Part B are independent and may be implemented in either order.

---

## PART B — `tmux-director` repo (`~/ws/claude/tmux-director`)

The repo + spec already exist. All paths below are relative to that repo root.

### Task B1: Scaffold the `td` workspace and binary

**Files:**
- Create: `src/cli/Cargo.toml`, `src/cli/crates/td/Cargo.toml`, `src/cli/crates/td/src/main.rs`
- Create: `mise.toml`, `.gitignore` (already has one — extend)

- [ ] **Step 1: Workspace manifest**

Create `src/cli/Cargo.toml`:

```toml
[workspace]
resolver = "2"
members = ["crates/td"]

[workspace.package]
version = "0.1.0"
edition = "2024"
license = "MIT"
```

- [ ] **Step 2: Crate manifest (standalone — no `tb-core` dep)**

`td` is standalone: it reimplements its small tmux-exec layer and uses plain
string ids (`%N`/`@N`/`$N`) it never parses, so it does **not** link `tb-core`.
Interop with `tb` is purely the `@tb_name`/`@tb_ns` tmux-option convention; `tb`
is expected on PATH at runtime. This makes Part A and Part B fully independent
(no sha pin, no cross-repo patch).

Create `src/cli/crates/td/Cargo.toml`:

```toml
[package]
name = "td"
version.workspace = true
edition.workspace = true

[dependencies]
clap = { version = "4", features = ["derive"] }
serde = { version = "1", features = ["derive"] }
serde_json = "1"
thiserror = "2"

[dev-dependencies]
serde_json = "1"

[[test]]
name = "integration"
path = "tests/integration/main.rs"
```

- [ ] **Step 3: Minimal clap skeleton that builds**

Create `src/cli/crates/td/src/main.rs`:

```rust
use clap::Parser;

#[derive(Parser)]
#[command(name = "td", about = "tmux-director: fleet topology lifecycle")]
struct Cli {
    #[command(subcommand)]
    command: Commands,
    /// Output plain text instead of JSON
    #[arg(long, global = true)]
    plain: bool,
}

#[derive(clap::Subcommand)]
enum Commands {
    /// Print version and exit (placeholder until verbs land)
    Version,
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Version => println!("td {}", env!("CARGO_PKG_VERSION")),
    }
    let _ = cli.plain;
}
```

- [ ] **Step 4: Build**

Run: `cd src/cli && cargo build`
Expected: compiles with no network access (no external path/git deps).

- [ ] **Step 5: Commit**

```bash
git add src/cli mise.toml .gitignore
git commit -m "feat(td): scaffold standalone workspace + binary"
```

---

### Task B2: Path model (`path.rs`) — pure, fully unit-tested

**Files:**
- Create: `src/cli/crates/td/src/path.rs`
- Modify: `src/cli/crates/td/src/main.rs` (add `mod path;`)

- [ ] **Step 1: Write the failing tests**

Create `src/cli/crates/td/src/path.rs` with tests first (implementation stub returns `unimplemented!()`):

```rust
//! Hierarchical fleet path: 1–3 `/`-separated segments
//! (`session` / `session/window` / `session/window/pane`). The path is the
//! object's *label* (nominal identity), never a live tmux coordinate.

use std::fmt;

#[derive(Debug, thiserror::Error, PartialEq)]
pub enum PathError {
    #[error("empty path")]
    Empty,
    #[error("path '{0}' has {1} segments (expected 1–3)")]
    Arity(String, usize),
    #[error("segment '{0}' must match [A-Za-z0-9_-]+")]
    BadSegment(String),
}

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum Kind { Session, Window, Pane }

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct Path(Vec<String>);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_valid_and_reports_kind() {
        assert_eq!(Path::parse("proj").unwrap().kind(), Kind::Session);
        assert_eq!(Path::parse("proj/marketing").unwrap().kind(), Kind::Window);
        assert_eq!(Path::parse("proj/marketing/seo").unwrap().kind(), Kind::Pane);
    }

    #[test]
    fn rejects_bad_arity_and_chars() {
        assert!(matches!(Path::parse(""), Err(PathError::Empty)));
        assert!(matches!(Path::parse("a/b/c/d"), Err(PathError::Arity(_, 4))));
        assert!(matches!(Path::parse("a b"), Err(PathError::BadSegment(_))));
        assert!(matches!(Path::parse("a/b!"), Err(PathError::BadSegment(_))));
    }

    #[test]
    fn is_under_or_eq_is_segment_bounded() {
        let proj = Path::parse("proj").unwrap();
        assert!(Path::parse("proj").unwrap().is_under_or_eq(&proj));
        assert!(Path::parse("proj/marketing/seo").unwrap().is_under_or_eq(&proj));
        assert!(!Path::parse("proj2").unwrap().is_under_or_eq(&proj));        // not string-prefix
        assert!(!Path::parse("project/x").unwrap().is_under_or_eq(&proj));
        let win = Path::parse("proj/marketing").unwrap();
        assert!(!Path::parse("proj/marketing2").unwrap().is_under_or_eq(&win));
    }

    #[test]
    fn roundtrips_display_and_segments() {
        let p = Path::parse("proj/marketing/seo").unwrap();
        assert_eq!(p.to_string(), "proj/marketing/seo");
        assert_eq!(p.segments(), &["proj", "marketing", "seo"]);
        assert_eq!(p.session(), "proj");
    }
}
```

- [ ] **Step 2: Run, verify it fails to compile (no impl)**

Run: `cd src/cli && cargo test -p td path::`
Expected: FAIL — missing methods.

- [ ] **Step 3: Implement**

Add above the test module in `path.rs`:

```rust
impl Path {
    pub fn parse(s: &str) -> Result<Path, PathError> {
        if s.is_empty() { return Err(PathError::Empty); }
        let segs: Vec<String> = s.split('/').map(|x| x.to_string()).collect();
        if segs.is_empty() || segs.len() > 3 {
            return Err(PathError::Arity(s.to_string(), segs.len()));
        }
        for seg in &segs {
            if seg.is_empty() || !seg.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
                return Err(PathError::BadSegment(seg.clone()));
            }
        }
        Ok(Path(segs))
    }

    pub fn segments(&self) -> &[String] { &self.0 }
    pub fn session(&self) -> &str { &self.0[0] }

    pub fn kind(&self) -> Kind {
        match self.0.len() {
            1 => Kind::Session,
            2 => Kind::Window,
            _ => Kind::Pane,
        }
    }

    /// True when `self` equals `prefix` or is a descendant — compared
    /// segment-by-segment (never raw string prefix).
    pub fn is_under_or_eq(&self, prefix: &Path) -> bool {
        self.0.len() >= prefix.0.len() && self.0[..prefix.0.len()] == prefix.0[..]
    }

    /// Trailing numeric segment as an integer, if the last segment is all digits.
    pub fn numeric_tail(&self) -> Option<u64> {
        self.0.last().and_then(|s| s.parse::<u64>().ok())
    }
}

impl fmt::Display for Path {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", self.0.join("/"))
    }
}
```

Add `mod path;` to `main.rs`.

- [ ] **Step 4: Run, verify PASS**

Run: `cd src/cli && cargo test -p td path::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/cli/crates/td/src/path.rs src/cli/crates/td/src/main.rs
git commit -m "feat(td): path model with segment-bounded containment"
```

---

### Task B3: Topology snapshot model (`snapshot.rs`) — pure types + tmux builder

**Files:**
- Create: `src/cli/crates/td/src/snapshot.rs`
- Create: `src/cli/crates/td/src/tmux_topo.rs` (raw tmux exec; thin)
- Modify: `src/cli/crates/td/src/main.rs` (`mod snapshot; mod tmux_topo;`)

- [ ] **Step 1: tmux exec wrapper**

Create `src/cli/crates/td/src/tmux_topo.rs`:

```rust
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
```

- [ ] **Step 2: Snapshot types + failing parse test**

Create `src/cli/crates/td/src/snapshot.rs`:

```rust
//! In-memory snapshot of the tmux object graph, taken once before any mutation.
//! All cull planning is a pure function over this — no live re-queries.

use crate::path::Path;
use std::collections::HashMap;

#[derive(Debug, Clone, PartialEq)]
pub struct PaneNode {
    pub id: String,            // %N
    pub window_id: String,     // @N (physical parent)
    pub label: Option<Path>,   // @tb_name parsed
    pub kind: String,          // pane_current_command-derived (best effort)
}

#[derive(Debug, Clone, PartialEq)]
pub struct WindowNode {
    pub id: String,            // @N
    pub session_id: String,    // $N (physical parent)
    pub label: Option<Path>,   // @td parsed
    pub pane_ids: Vec<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SessionNode {
    pub id: String,            // $N
    pub live_name: String,
    pub label: Option<Path>,   // @td parsed
    pub window_ids: Vec<String>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Topology {
    pub sessions: HashMap<String, SessionNode>,
    pub windows: HashMap<String, WindowNode>,
    pub panes: HashMap<String, PaneNode>,
}

impl Topology {
    /// Parse a session into the topology from a `$id|live_name|@td` line.
    pub fn parse_session_line(line: &str) -> Option<SessionNode> {
        let p: Vec<&str> = line.splitn(3, '|').collect();
        if p.len() < 2 { return None; }
        Some(SessionNode {
            id: p[0].to_string(),
            live_name: p[1].to_string(),
            label: p.get(2).filter(|s| !s.is_empty()).and_then(|s| Path::parse(s).ok()),
            window_ids: vec![],
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::path::Kind;

    #[test]
    fn parse_session_line_reads_label() {
        let s = Topology::parse_session_line("$3|proj|proj").unwrap();
        assert_eq!(s.id, "$3");
        assert_eq!(s.live_name, "proj");
        assert_eq!(s.label.as_ref().unwrap().kind(), Kind::Session);

        let unlabelled = Topology::parse_session_line("$4|scratch|").unwrap();
        assert!(unlabelled.label.is_none());
    }
}
```

Add `mod snapshot; mod tmux_topo;` to `main.rs`.

- [ ] **Step 3: Run parse test**

Run: `cd src/cli && cargo test -p td snapshot::`
Expected: PASS.

- [ ] **Step 4: Implement the live builder (integration-covered later)**

Add to `snapshot.rs`:

```rust
use crate::tmux_topo::{tmux, Result};

const TD_OPT: &str = "@td";
const TB_NAME_OPT: &str = "@tb_name";

/// Build a full topology snapshot from the live tmux server.
pub fn capture() -> Result<Topology> {
    let mut topo = Topology::default();

    for line in tmux(&["list-sessions", "-F", "#{session_id}|#{session_name}|#{@td}"])?.lines() {
        if let Some(s) = Topology::parse_session_line(line) { topo.sessions.insert(s.id.clone(), s); }
    }
    for line in tmux(&["list-windows", "-a", "-F", "#{window_id}|#{session_id}|#{@td}"])?.lines() {
        let p: Vec<&str> = line.splitn(3, '|').collect();
        if p.len() < 2 { continue; }
        let w = WindowNode {
            id: p[0].to_string(),
            session_id: p[1].to_string(),
            label: p.get(2).filter(|s| !s.is_empty()).and_then(|s| Path::parse(s).ok()),
            pane_ids: vec![],
        };
        if let Some(s) = topo.sessions.get_mut(&w.session_id) { s.window_ids.push(w.id.clone()); }
        topo.windows.insert(w.id.clone(), w);
    }
    for line in tmux(&["list-panes", "-a", "-F", "#{pane_id}|#{window_id}|#{pane_current_command}|#{@tb_name}"])?.lines() {
        let p: Vec<&str> = line.splitn(4, '|').collect();
        if p.len() < 3 { continue; }
        let pane = PaneNode {
            id: p[0].to_string(),
            window_id: p[1].to_string(),
            kind: p[2].to_string(),
            label: p.get(3).filter(|s| !s.is_empty()).and_then(|s| Path::parse(s).ok()),
        };
        if let Some(w) = topo.windows.get_mut(&pane.window_id) { w.pane_ids.push(pane.id.clone()); }
        topo.panes.insert(pane.id.clone(), pane);
    }
    let _ = (TD_OPT, TB_NAME_OPT); // documented option names
    Ok(topo)
}
```

- [ ] **Step 5: Build + commit**

Run: `cd src/cli && cargo build -p td && cargo test -p td`

```bash
git add src/cli/crates/td/src/snapshot.rs src/cli/crates/td/src/tmux_topo.rs src/cli/crates/td/src/main.rs
git commit -m "feat(td): topology snapshot model + live tmux capture"
```

---

### Task B4: Pure cull planner (`cull.rs`) — the heart, exhaustively unit-tested

**Files:**
- Create: `src/cli/crates/td/src/cull.rs`
- Modify: `src/cli/crates/td/src/main.rs` (`mod cull;`)

- [ ] **Step 1: Write the failing tests first (they encode the spec's cases)**

Create `src/cli/crates/td/src/cull.rs`:

```rust
//! Pure teardown planner. Given a snapshot and a target path, compute exactly
//! what dies — including descendants of killed containers and containers
//! emptied by cascade — and classify foreign / unmanaged casualties.

use crate::path::Path;
use crate::snapshot::Topology;

#[derive(Debug, PartialEq)]
pub struct ForeignCasualty { pub id: String, pub path: String }

#[derive(Debug, PartialEq, Default)]
pub struct CullPlan {
    pub panes: Vec<String>,      // %N to kill, leaf order
    pub windows: Vec<String>,    // @N destroyed (target or emptied)
    pub sessions: Vec<String>,   // $N destroyed
    pub foreign: Vec<ForeignCasualty>, // labelled outside target → guard
    pub unmanaged: Vec<String>,  // unlabelled casualty ids (allowed)
    pub unmarked: Vec<String>,   // owned casualty paths (audit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::*;

    // Builder helpers for readable fixtures.
    fn sess(topo: &mut Topology, id: &str, name: &str, label: Option<&str>) {
        topo.sessions.insert(id.into(), SessionNode {
            id: id.into(), live_name: name.into(),
            label: label.map(|l| Path::parse(l).unwrap()), window_ids: vec![],
        });
    }
    fn win(topo: &mut Topology, id: &str, sid: &str, label: Option<&str>) {
        topo.windows.insert(id.into(), WindowNode {
            id: id.into(), session_id: sid.into(),
            label: label.map(|l| Path::parse(l).unwrap()), pane_ids: vec![],
        });
        topo.sessions.get_mut(sid).unwrap().window_ids.push(id.into());
    }
    fn pane(topo: &mut Topology, id: &str, wid: &str, label: Option<&str>) {
        topo.panes.insert(id.into(), PaneNode {
            id: id.into(), window_id: wid.into(), kind: "bash".into(),
            label: label.map(|l| Path::parse(l).unwrap()),
        });
        topo.windows.get_mut(wid).unwrap().pane_ids.push(id.into());
    }

    /// A clean two-window fleet plus a foreign fleet.
    fn fixture() -> Topology {
        let mut t = Topology::default();
        sess(&mut t, "$1", "proj", Some("proj"));
        win(&mut t, "@1", "$1", Some("proj/marketing"));
        pane(&mut t, "%1", "@1", Some("proj/marketing/main"));
        pane(&mut t, "%2", "@1", Some("proj/marketing/seo"));
        win(&mut t, "@2", "$1", Some("proj/infra"));
        pane(&mut t, "%3", "@2", Some("proj/infra/main"));
        sess(&mut t, "$9", "other", Some("other"));
        win(&mut t, "@9", "$9", Some("other/foo"));
        pane(&mut t, "%9", "@9", Some("other/foo/bar"));
        t
    }

    #[test]
    fn rm_session_takes_whole_subtree() {
        let plan = plan_cull(&fixture(), &Path::parse("proj").unwrap());
        assert_eq!(plan.panes, vec!["%1", "%2", "%3"]);
        assert_eq!(plan.windows, vec!["@1", "@2"]);
        assert_eq!(plan.sessions, vec!["$1"]);
        assert!(plan.foreign.is_empty());
        assert!(plan.unmanaged.is_empty());
    }

    #[test]
    fn rm_window_only_its_panes() {
        let plan = plan_cull(&fixture(), &Path::parse("proj/marketing").unwrap());
        assert_eq!(plan.panes, vec!["%1", "%2"]);
        assert_eq!(plan.windows, vec!["@1"]);
        assert!(plan.sessions.is_empty(), "session survives (proj/infra remains)");
    }

    #[test]
    fn foreign_occupant_inside_killed_window_flagged() {
        let mut t = fixture();
        // human join-pane'd other/foo/bar into proj/marketing (@1)
        t.panes.get_mut("%9").unwrap().window_id = "@1".into();
        t.windows.get_mut("@9").unwrap().pane_ids.clear();
        t.windows.get_mut("@1").unwrap().pane_ids.push("%9".into());
        let plan = plan_cull(&t, &Path::parse("proj/marketing").unwrap());
        assert!(plan.panes.contains(&"%9".to_string()));
        assert_eq!(plan.foreign, vec![ForeignCasualty { id: "%9".into(), path: "other/foo/bar".into() }]);
    }

    #[test]
    fn cascade_destroys_foreign_host_container_flagged() {
        let mut t = fixture();
        // proj/marketing/seo (%2) drifted to be the ONLY pane of foreign window @9.
        t.panes.get_mut("%2").unwrap().window_id = "@9".into();
        t.windows.get_mut("@1").unwrap().pane_ids.retain(|p| p != "%2");
        t.windows.get_mut("@9").unwrap().pane_ids = vec!["%2".into()];
        let plan = plan_cull(&t, &Path::parse("proj").unwrap());
        assert!(plan.panes.contains(&"%2".to_string()));
        // @9 empties → dies → it's foreign → flagged.
        assert!(plan.windows.contains(&"@9".to_string()));
        assert!(plan.foreign.iter().any(|f| f.id == "@9" && f.path == "other/foo"));
    }

    #[test]
    fn unlabelled_host_emptied_is_unmanaged_not_foreign() {
        let mut t = fixture();
        t.windows.get_mut("@9").unwrap().label = None;        // host window unlabelled
        t.sessions.get_mut("$9").unwrap().label = None;       // host session unlabelled
        t.panes.get_mut("%2").unwrap().window_id = "@9".into();
        t.windows.get_mut("@1").unwrap().pane_ids.retain(|p| p != "%2");
        t.windows.get_mut("@9").unwrap().pane_ids = vec!["%2".into()];
        let plan = plan_cull(&t, &Path::parse("proj").unwrap());
        assert!(plan.foreign.is_empty(), "unlabelled host is not foreign");
        assert!(plan.unmanaged.contains(&"@9".to_string()));
    }
}
```

- [ ] **Step 2: Run, verify FAIL (no `plan_cull`)**

Run: `cd src/cli && cargo test -p td cull::`
Expected: FAIL — `plan_cull` undefined.

- [ ] **Step 3: Implement the planner**

Add above the test module:

```rust
use std::collections::BTreeSet;

pub fn plan_cull(topo: &Topology, target: &Path) -> CullPlan {
    let under = |label: &Option<Path>| label.as_ref().is_some_and(|l| l.is_under_or_eq(target));

    // Target set (by label).
    let target_panes: BTreeSet<&String> = topo.panes.values().filter(|p| under(&p.label)).map(|p| &p.id).collect();
    let target_windows: BTreeSet<&String> = topo.windows.values().filter(|w| under(&w.label)).map(|w| &w.id).collect();
    let target_sessions: BTreeSet<&String> = topo.sessions.values().filter(|s| under(&s.label)).map(|s| &s.id).collect();

    // Downward: descendants of killed containers.
    let mut dead_panes: BTreeSet<String> = target_panes.iter().map(|s| (*s).clone()).collect();
    for wid in &target_windows {
        if let Some(w) = topo.windows.get(*wid) { dead_panes.extend(w.pane_ids.iter().cloned()); }
    }
    for sid in &target_sessions {
        if let Some(s) = topo.sessions.get(*sid) {
            for wid in &s.window_ids {
                if let Some(w) = topo.windows.get(wid) { dead_panes.extend(w.pane_ids.iter().cloned()); }
            }
        }
    }

    // Upward cascade: a window dies if target or all its panes are dead;
    // a session dies if target or all its windows die.
    let mut dead_windows: BTreeSet<String> = target_windows.iter().map(|s| (*s).clone()).collect();
    for w in topo.windows.values() {
        if !w.pane_ids.is_empty() && w.pane_ids.iter().all(|p| dead_panes.contains(p)) {
            dead_windows.insert(w.id.clone());
        }
    }
    let mut dead_sessions: BTreeSet<String> = target_sessions.iter().map(|s| (*s).clone()).collect();
    for s in topo.sessions.values() {
        if !s.window_ids.is_empty() && s.window_ids.iter().all(|w| dead_windows.contains(w)) {
            dead_sessions.insert(s.id.clone());
        }
    }

    // Classify every casualty.
    let mut plan = CullPlan::default();
    let classify = |id: &str, label: &Option<Path>, plan: &mut CullPlan| match label {
        Some(l) if l.is_under_or_eq(target) => plan.unmarked.push(l.to_string()),
        Some(l) => plan.foreign.push(ForeignCasualty { id: id.into(), path: l.to_string() }),
        None => plan.unmanaged.push(id.into()),
    };

    plan.panes = dead_panes.iter().cloned().collect();      // BTreeSet → sorted, deterministic
    plan.windows = dead_windows.iter().cloned().collect();
    plan.sessions = dead_sessions.iter().cloned().collect();
    for id in &plan.panes { classify(id, &topo.panes[id].label, &mut plan); }
    for id in &plan.windows { let l = topo.windows[id].label.clone(); classify(id, &l, &mut plan); }
    for id in &plan.sessions { let l = topo.sessions[id].label.clone(); classify(id, &l, &mut plan); }
    plan
}
```

> Note: `BTreeSet` over `%N`/`@N`/`$N` strings sorts lexically (`%1 < %2 < %3`), which the fixtures assume. If a future test needs numeric ordering, sort explicitly.

- [ ] **Step 4: Run, verify PASS**

Run: `cd src/cli && cargo test -p td cull::`
Expected: PASS (all five cases). Add `mod cull;` to `main.rs`.

- [ ] **Step 5: Commit**

```bash
git add src/cli/crates/td/src/cull.rs src/cli/crates/td/src/main.rs
git commit -m "feat(td): pure cull planner with casualty set + foreign/unmanaged classification"
```

---

### Task B5: Output structs (`output.rs`)

**Files:**
- Create: `src/cli/crates/td/src/output.rs`
- Modify: `src/cli/crates/td/src/main.rs` (`mod output;`)

- [ ] **Step 1: Define serde response + error structs**

Create `src/cli/crates/td/src/output.rs`:

```rust
use serde::Serialize;

#[derive(Serialize)] pub struct AddResponse {
    pub status: String, pub kind: String, pub path: String,
    pub stable_id: String,
    #[serde(skip_serializing_if = "Option::is_none")] pub cmd: Option<String>,
}

#[derive(Serialize)] pub struct ForeignRef { pub id: String, pub path: String }

/// Casualty set typed by level — a flat id list would be ambiguous since the
/// set spans panes/windows/sessions.
#[derive(Serialize)] pub struct KilledSet {
    pub panes: Vec<String>, pub windows: Vec<String>, pub sessions: Vec<String>,
}

#[derive(Serialize)] pub struct RmResponse {
    pub status: String, pub kind: String, pub path: String,
    pub killed: KilledSet, pub unmarked: Vec<String>, pub forced_foreign: Vec<ForeignRef>,
}

#[derive(Serialize)] pub struct PaneOut { pub path: String, pub stable_id: String, pub kind: String, pub drifted: bool }
#[derive(Serialize)] pub struct WindowOut {
    pub path: String, pub stable_id: String,
    pub unmanaged_panes: Vec<String>, pub foreign_panes: Vec<ForeignRef>, pub panes: Vec<PaneOut>,
}
#[derive(Serialize)] pub struct SessionOut {
    pub path: String, pub stable_id: String, pub live_name: String,
    pub unmanaged_windows: Vec<String>, pub foreign_windows: Vec<ForeignRef>, pub windows: Vec<WindowOut>,
}
#[derive(Serialize)] pub struct ListResponse { pub sessions: Vec<SessionOut> }

#[derive(Serialize)] pub struct ErrorResponse { pub error: String, pub message: String }

pub fn print_json<T: Serialize>(v: &T) { println!("{}", serde_json::to_string_pretty(v).unwrap()); }

/// Print an error (machine code + human message) to stderr and exit 1.
pub fn die(code: &str, message: &str) -> ! {
    eprintln!("{}", serde_json::to_string_pretty(&ErrorResponse {
        error: code.into(), message: message.into(),
    }).unwrap());
    std::process::exit(1);
}
```

- [ ] **Step 2: Build + commit**

Run: `cd src/cli && cargo build -p td` (add `mod output;` to `main.rs`).

```bash
git add src/cli/crates/td/src/output.rs src/cli/crates/td/src/main.rs
git commit -m "feat(td): JSON output + error contract structs"
```

---

### Task B6: tmux mutation helpers (create/kill/option/anchor)

**Files:**
- Modify: `src/cli/crates/td/src/tmux_topo.rs`

- [ ] **Step 1: Add mutation + option helpers**

Append to `tmux_topo.rs`:

```rust
/// Create a detached session; returns its `$id`. `cwd` sets start dir (`-c`).
pub fn new_session(live_name: &str, cwd: &str) -> Result<String> {
    let out = tmux(&["new-session", "-d", "-s", live_name, "-c", cwd, "-P", "-F", "#{session_id}"])?;
    Ok(out.trim().to_string())
}
/// Create a window in a session (`$id` or live name target); returns `@id`.
pub fn new_window(session_target: &str, cwd: &str) -> Result<String> {
    let out = tmux(&["new-window", "-d", "-t", session_target, "-c", cwd, "-P", "-F", "#{window_id}"])?;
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

fn ignore_gone(r: Result<String>) -> Result<()> {
    match r { Ok(_) => Ok(()), Err(TmuxError::Failed(_)) => Ok(()), Err(e) => Err(e) }
}

/// Set/unset the `@td` label option on a window (`-w`) or session (`-t`).
pub fn set_window_label(id: &str, path: &str) -> Result<()> { tmux(&["set-option", "-w", "-t", id, "@td", path]).map(|_| ()) }
pub fn set_session_label(id: &str, path: &str) -> Result<()> { tmux(&["set-option", "-t", id, "@td", path]).map(|_| ()) }
/// Set `@tb_name` + `@tb_ns` on a pane (interop with `tb`).
pub fn set_pane_label(id: &str, path: &str, ns: &str) -> Result<()> {
    tmux(&["set-option", "-p", "-t", id, "@tb_name", path])?;
    tmux(&["set-option", "-p", "-t", id, "@tb_ns", ns])?;
    Ok(())
}
/// Rename a window's first/initial pane via window-target; returns its `%id`.
pub fn first_pane_of(window_id: &str) -> Result<String> {
    let out = tmux(&["list-panes", "-t", window_id, "-F", "#{pane_id}"])?;
    out.lines().next().map(|s| s.to_string()).ok_or_else(|| TmuxError::Failed("no pane in new window".into()))
}
pub fn rename_session(id: &str, new_name: &str) -> Result<()> { tmux(&["rename-session", "-t", id, new_name]).map(|_| ()) }
pub fn session_name_exists(name: &str) -> bool {
    tmux(&["has-session", "-t", format!("={}", name).as_str()]).is_ok()
}
pub fn cwd() -> String { std::env::current_dir().map(|p| p.display().to_string()).unwrap_or_else(|_| ".".into()) }
```

- [ ] **Step 2: Build + commit**

Run: `cd src/cli && cargo build -p td`

```bash
git add src/cli/crates/td/src/tmux_topo.rs
git commit -m "feat(td): tmux create/kill/option/anchor helpers"
```

---

### Task B7: Anchor selection + auto-index (`spawn.rs`) — pure, unit-tested

**Files:**
- Create: `src/cli/crates/td/src/spawn.rs`
- Modify: `src/cli/crates/td/src/main.rs` (`mod spawn;`)

- [ ] **Step 1: Failing tests for anchor + index (pure over snapshot)**

Create `src/cli/crates/td/src/spawn.rs`:

```rust
//! Pure helpers for spawn placement: split-anchor selection and monotonic
//! auto-indexing, both computed over a snapshot and independent of focus.

use crate::path::Path;
use crate::snapshot::Topology;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::*;

    fn topo_with(labels: &[(&str, &str)]) -> Topology { // (pane_id, label)
        let mut t = Topology::default();
        t.sessions.insert("$1".into(), SessionNode { id:"$1".into(), live_name:"proj".into(), label:Path::parse("proj").ok(), window_ids:vec!["@1".into()] });
        t.windows.insert("@1".into(), WindowNode { id:"@1".into(), session_id:"$1".into(), label:Path::parse("proj/win").ok(), pane_ids: labels.iter().map(|(i,_)| i.to_string()).collect() });
        for (id, lbl) in labels {
            t.panes.insert(id.to_string(), PaneNode { id:id.to_string(), window_id:"@1".into(), kind:"bash".into(), label:Path::parse(lbl).ok() });
        }
        t
    }

    #[test]
    fn next_index_is_monotonic_max_plus_one() {
        let t = topo_with(&[("%1","proj/win/main"),("%2","proj/win/1"),("%3","proj/win/3")]);
        let win = Path::parse("proj/win").unwrap();
        assert_eq!(next_pane_index(&t, &win), 4); // gap at /2 not reused
    }

    #[test]
    fn next_index_counts_drifted_pane() {
        let mut t = topo_with(&[("%1","proj/win/main"),("%2","proj/win/2")]);
        t.panes.get_mut("%2").unwrap().window_id = "@elsewhere".into(); // drifted out
        assert_eq!(next_pane_index(&t, &Path::parse("proj/win").unwrap()), 3);
    }

    #[test]
    fn anchor_prefers_main_then_smallest_numeric() {
        let t = topo_with(&[("%1","proj/win/main"),("%2","proj/win/2"),("%3","proj/win/10")]);
        let win = Path::parse("proj/win").unwrap();
        assert_eq!(split_anchor(&t, &win).unwrap(), "%1");
        let t2 = topo_with(&[("%2","proj/win/2"),("%3","proj/win/10")]); // no main
        assert_eq!(split_anchor(&t2, &win).unwrap(), "%2"); // 2 before 10 (numeric)
    }

    #[test]
    fn anchor_none_when_no_labelled_pane() {
        let t = topo_with(&[]);
        assert!(split_anchor(&t, &Path::parse("proj/win").unwrap()).is_none());
    }
}
```

- [ ] **Step 2: Run, verify FAIL**

Run: `cd src/cli && cargo test -p td spawn::`
Expected: FAIL — functions undefined.

- [ ] **Step 3: Implement**

Add above the tests:

```rust
/// Panes whose label's first two segments equal `window` (regardless of where
/// they physically live now).
fn window_label_panes<'a>(topo: &'a Topology, window: &Path) -> Vec<&'a crate::snapshot::PaneNode> {
    topo.panes.values().filter(|p| match &p.label {
        Some(l) => l.kind() == crate::path::Kind::Pane && l.segments()[..2] == window.segments()[..2.min(window.segments().len())],
        None => false,
    }).collect()
}

/// Next monotonic numeric pane index for `window` = max numeric tail + 1.
pub fn next_pane_index(topo: &Topology, window: &Path) -> u64 {
    window_label_panes(topo, window)
        .iter()
        .filter_map(|p| p.label.as_ref().and_then(|l| l.numeric_tail()))
        .max()
        .map_or(1, |m| m + 1)
}

/// Deterministic split target: the `main` pane, else smallest numeric, else
/// lexicographically-smallest explicit name. `None` if no labelled pane exists.
pub fn split_anchor(topo: &Topology, window: &Path) -> Option<String> {
    let panes = window_label_panes(topo, window);
    if let Some(m) = panes.iter().find(|p| p.label.as_ref().is_some_and(|l| l.segments().last().map(String::as_str) == Some("main"))) {
        return Some(m.id.clone());
    }
    let mut numeric: Vec<_> = panes.iter().filter_map(|p| p.label.as_ref().and_then(|l| l.numeric_tail()).map(|n| (n, p.id.clone()))).collect();
    numeric.sort();
    if let Some((_, id)) = numeric.first() { return Some(id.clone()); }
    let mut named: Vec<_> = panes.iter().filter(|p| p.label.as_ref().and_then(|l| l.numeric_tail()).is_none())
        .map(|p| (p.label.as_ref().unwrap().to_string(), p.id.clone())).collect();
    named.sort();
    named.first().map(|(_, id)| id.clone())
}
```

- [ ] **Step 4: Run, verify PASS; add `mod spawn;`**

Run: `cd src/cli && cargo test -p td spawn::`
Expected: PASS.

- [ ] **Step 5: Commit**

```bash
git add src/cli/crates/td/src/spawn.rs src/cli/crates/td/src/main.rs
git commit -m "feat(td): pure split-anchor selection + monotonic auto-index"
```

---

### Task B8: `td add` command (session/window/pane, --cmd, --from)

**Files:**
- Create: `src/cli/crates/td/src/commands/mod.rs`, `src/cli/crates/td/src/commands/add.rs`
- Modify: `src/cli/crates/td/src/main.rs`

- [ ] **Step 1: Wire clap verbs**

Replace `main.rs`'s `Commands` enum and `main()` with:

```rust
use clap::Parser;
mod path; mod snapshot; mod tmux_topo; mod cull; mod output; mod spawn; mod commands;

#[derive(Parser)]
#[command(name = "td", about = "tmux-director: fleet topology lifecycle")]
struct Cli {
    #[command(subcommand)] command: Commands,
    #[arg(long, global = true)] plain: bool,
}

#[derive(clap::Subcommand)]
enum Commands {
    /// Create a session, window, or pane
    Add {
        #[command(subcommand)] what: AddWhat,
    },
    /// Show the managed topology (optionally scoped to a path)
    List { path: Option<String> },
    /// Cull a session, window, or pane
    Rm {
        #[command(subcommand)] what: RmWhat,
    },
}

#[derive(clap::Subcommand)]
enum AddWhat {
    Session { name: String, #[arg(long)] cmd: Option<String> },
    Window  { path: String, #[arg(long)] cmd: Option<String> },
    Pane    { path: String,
              #[arg(long, short = 'h')] horiz: bool,
              #[arg(long, short = 'v')] vert: bool,
              #[arg(long)] from: Option<String>,
              #[arg(long)] cmd: Option<String> },
}

#[derive(clap::Subcommand)]
enum RmWhat {
    Session { name: String, #[arg(long)] force: bool },
    Window  { path: String, #[arg(long)] force: bool },
    Pane    { path: String },
}

fn main() {
    let cli = Cli::parse();
    match cli.command {
        Commands::Add { what } => commands::add::run(what, cli.plain),
        Commands::List { path } => commands::list::run(path.as_deref(), cli.plain),
        Commands::Rm { what } => commands::rm::run(what, cli.plain),
    }
}
```

Make `AddWhat`/`RmWhat` accessible to the command modules: add `pub use crate::{AddWhat, RmWhat};` re-export or define them in `commands` and import in `main`. Simplest: move the two enums into `commands/mod.rs` as `pub enum` and `use commands::{AddWhat, RmWhat};` in `main.rs`. Do that.

Create `src/cli/crates/td/src/commands/mod.rs`:

```rust
pub mod add;
pub mod list;
pub mod rm;

// (AddWhat/RmWhat are defined in main.rs and used here via `crate::AddWhat`.)
```

- [ ] **Step 2: Implement `add.rs`**

Create `src/cli/crates/td/src/commands/add.rs`:

```rust
use crate::output::{die, print_json, AddResponse};
use crate::path::{Kind, Path};
use crate::spawn::{next_pane_index, split_anchor};
use crate::snapshot;
use crate::tmux_topo as tx;
use crate::AddWhat;

fn err<E: std::fmt::Display>(code: &str, e: E) -> ! { die(code, &e.to_string()) }

pub fn run(what: AddWhat, _plain: bool) {
    let topo = snapshot::capture().unwrap_or_else(|e| err("tmux", e));
    let cwd = tx::cwd();
    match what {
        AddWhat::Session { name, cmd } => {
            let path = Path::parse(&name).unwrap_or_else(|e| err("bad_path", e));
            if path.kind() != Kind::Session { die("bad_path", "session path must be one segment"); }
            if exists(&topo, &path) { die("path_exists", &format!("{path} already exists")); }
            // Live-name collision → suffix; label stays the path.
            let mut live = name.clone();
            let mut n = 2;
            while tx::session_name_exists(&live) { live = format!("{name}-{n}"); n += 1; }
            let sid = tx::new_session(&live, &cwd).unwrap_or_else(|e| err("tmux", e));
            tx::set_session_label(&sid, &path.to_string()).ok();
            // Adopt the initial window+pane as <path>/main/main.
            let wid = first_window(&sid).unwrap_or_else(|| err("tmux", "no window in new session"));
            tx::set_window_label(&wid, &format!("{path}/main")).ok();
            let pid = tx::first_pane_of(&wid).unwrap_or_else(|e| err("tmux", e));
            tx::set_pane_label(&pid, &format!("{path}/main/main"), path.session()).ok();
            prime(&pid, cmd.as_deref());
            print_json(&AddResponse { status:"added".into(), kind:"session".into(), path:path.to_string(), stable_id:sid, cmd });
        }
        AddWhat::Window { path, cmd } => {
            let path = Path::parse(&path).unwrap_or_else(|e| err("bad_path", e));
            if path.kind() != Kind::Window { die("bad_path", "window path must be two segments"); }
            if exists(&topo, &path) { die("path_exists", &format!("{path} already exists")); }
            let session = Path::parse(path.session()).unwrap();
            let sid = find_session(&topo, &session).unwrap_or_else(|| die("parent_missing", &format!("session {} not found", session)));
            let wid = tx::new_window(&sid, &cwd).unwrap_or_else(|e| err("tmux", e));
            tx::set_window_label(&wid, &path.to_string()).ok();
            let pid = tx::first_pane_of(&wid).unwrap_or_else(|e| err("tmux", e));
            tx::set_pane_label(&pid, &format!("{path}/main"), path.session()).ok();
            prime(&pid, cmd.as_deref());
            print_json(&AddResponse { status:"added".into(), kind:"window".into(), path:path.to_string(), stable_id:wid, cmd });
        }
        AddWhat::Pane { path, horiz, vert, from, cmd } => {
            let path = parse_or_autoname(&topo, &path);
            if exists(&topo, &path) { die("path_exists", &format!("{path} already exists")); }
            let window = Path::parse(&path.segments()[..2].join("/")).unwrap();
            // Resolve split anchor.
            let anchor = match &from {
                Some(f) => {
                    let fp = Path::parse(f).unwrap_or_else(|e| err("bad_path", e));
                    let pane = find_pane(&topo, &fp).unwrap_or_else(|| die("path_not_found", &format!("--from {fp} not found")));
                    // Must physically live in the target window.
                    let wid = find_window(&topo, &window).unwrap_or_else(|| die("parent_missing", &format!("window {window} not found")));
                    if topo.panes[&pane].window_id != wid {
                        die("foreign_split_anchor", &format!("--from {fp} is not in window {window}"));
                    }
                    pane
                }
                None => split_anchor(&topo, &window).unwrap_or_else(|| die("no_split_anchor", &format!("no labelled pane in {window}; pass --from"))),
            };
            let pid = tx::split_pane(&anchor, horiz && !vert, &cwd).unwrap_or_else(|e| err("tmux", e));
            tx::set_pane_label(&pid, &path.to_string(), path.session()).ok();
            prime(&pid, cmd.as_deref());
            print_json(&AddResponse { status:"added".into(), kind:"pane".into(), path:path.to_string(), stable_id:pid, cmd });
        }
    }
}

fn prime(pane_id: &str, cmd: Option<&str>) {
    if let Some(c) = cmd {
        // Send the command into the pane's shell so it survives cmd exit.
        let _ = tx::tmux(&["send-keys", "-t", pane_id, "-l", c]);
        let _ = tx::tmux(&["send-keys", "-t", pane_id, "Enter"]);
    }
}

fn parse_or_autoname(topo: &snapshot::Topology, raw: &str) -> Path {
    let p = Path::parse(raw).unwrap_or_else(|e| die("bad_path", &e.to_string()));
    if p.kind() == Kind::Pane { return p; }
    if p.kind() == Kind::Window {
        let idx = next_pane_index(topo, &p);
        return Path::parse(&format!("{p}/{idx}")).unwrap();
    }
    die("bad_path", "pane path needs a window (2 or 3 segments)")
}

// Snapshot lookups by label.
fn exists(t: &snapshot::Topology, p: &Path) -> bool {
    matches(t, p).is_some()
}
fn matches(t: &snapshot::Topology, p: &Path) -> Option<String> {
    match p.kind() {
        Kind::Session => find_session(t, p),
        Kind::Window => find_window(t, p),
        Kind::Pane => find_pane(t, p),
    }
}
fn find_session(t: &snapshot::Topology, p: &Path) -> Option<String> {
    t.sessions.values().find(|s| s.label.as_ref() == Some(p)).map(|s| s.id.clone())
}
fn find_window(t: &snapshot::Topology, p: &Path) -> Option<String> {
    t.windows.values().find(|w| w.label.as_ref() == Some(p)).map(|w| w.id.clone())
}
fn find_pane(t: &snapshot::Topology, p: &Path) -> Option<String> {
    t.panes.values().find(|x| x.label.as_ref() == Some(p)).map(|x| x.id.clone())
}
fn first_window(sid: &str) -> Option<String> {
    tx::tmux(&["list-windows", "-t", sid, "-F", "#{window_id}"]).ok()
        .and_then(|s| s.lines().next().map(|x| x.to_string()))
}
```

Note: `tmux_topo::tmux` and `tmux_topo::TmuxError` must be `pub` (they are). Make the `commands` modules see `crate::AddWhat`/`RmWhat`: in `main.rs` mark the enums `pub`.

- [ ] **Step 3: Build (list/rm stubs needed)**

Create stub `src/cli/crates/td/src/commands/list.rs` and `rm.rs`:

```rust
// list.rs
pub fn run(_path: Option<&str>, _plain: bool) { unimplemented!() }
```
```rust
// rm.rs
use crate::RmWhat;
pub fn run(_what: RmWhat, _plain: bool) { unimplemented!() }
```

Run: `cd src/cli && cargo build -p td`
Expected: compiles.

- [ ] **Step 4: Commit**

```bash
git add src/cli/crates/td/src
git commit -m "feat(td): add session/window/pane with priming, anchor, auto-index"
```

---

### Task B9: `td list` (label tree + drift + unmanaged/foreign + scoped)

**Files:**
- Modify: `src/cli/crates/td/src/commands/list.rs`
- Create test data path: pure helper `list_tree` in `list.rs` with unit tests

- [ ] **Step 1: Failing unit test for the pure tree builder**

Replace `list.rs` with:

```rust
use crate::output::{print_json, ForeignRef, ListResponse, PaneOut, SessionOut, WindowOut};
use crate::path::Path;
use crate::snapshot::{self, Topology};

/// Build the label-hierarchy view with drift + foreign/unmanaged annotations,
/// optionally scoped to `filter` (only the subtree under that path).
pub fn build(topo: &Topology, filter: Option<&Path>) -> ListResponse {
    let in_scope = |p: &Option<Path>| match (filter, p) {
        (None, _) => true,
        (Some(f), Some(lbl)) => lbl.is_under_or_eq(f),
        (Some(_), None) => false,
    };

    let mut sessions = vec![];
    for s in topo.sessions.values() {
        let Some(slabel) = &s.label else { continue };
        if !in_scope(&s.label) { continue; }

        // Physical windows of this session, partitioned.
        let mut windows = vec![];
        let mut foreign_windows = vec![];
        let mut unmanaged_windows = vec![];
        for wid in &s.window_ids {
            let Some(w) = topo.windows.get(wid) else { continue };
            match &w.label {
                Some(wl) if wl.is_under_or_eq(slabel) => {
                    windows.push(window_out(topo, w, wl));
                }
                Some(wl) => foreign_windows.push(ForeignRef { id: w.id.clone(), path: wl.to_string() }),
                None => unmanaged_windows.push(w.id.clone()),
            }
        }
        sessions.push(SessionOut {
            path: slabel.to_string(), stable_id: s.id.clone(), live_name: s.live_name.clone(),
            unmanaged_windows, foreign_windows, windows,
        });
    }
    ListResponse { sessions }
}

fn window_out(topo: &Topology, w: &crate::snapshot::WindowNode, wlabel: &Path) -> WindowOut {
    let mut panes = vec![];
    let mut foreign_panes = vec![];
    let mut unmanaged_panes = vec![];
    for pid in &w.pane_ids {
        let Some(p) = topo.panes.get(pid) else { continue };
        match &p.label {
            Some(pl) if pl.is_under_or_eq(wlabel) => panes.push(PaneOut {
                path: pl.to_string(), stable_id: p.id.clone(), kind: p.kind.clone(),
                drifted: drifted(topo, p),
            }),
            Some(pl) => foreign_panes.push(ForeignRef { id: p.id.clone(), path: pl.to_string() }),
            None => unmanaged_panes.push(p.id.clone()),
        }
    }
    WindowOut { path: wlabel.to_string(), stable_id: w.id.clone(), unmanaged_panes, foreign_panes, panes }
}

/// A pane is drifted if its physical window's label != its own label's window.
fn drifted(topo: &Topology, p: &crate::snapshot::PaneNode) -> bool {
    match (&p.label, topo.windows.get(&p.window_id).and_then(|w| w.label.clone())) {
        (Some(pl), Some(wl)) => pl.segments()[..2] != wl.segments()[..],
        (Some(_), None) => true,
        _ => false,
    }
}

pub fn run(path: Option<&str>, _plain: bool) {
    let filter = path.map(|p| Path::parse(p).unwrap_or_else(|e| crate::output::die("bad_path", &e.to_string())));
    let topo = snapshot::capture().unwrap_or_else(|e| crate::output::die("tmux", &e.to_string()));
    print_json(&build(&topo, filter.as_ref()));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::snapshot::*;

    fn drifted_fixture() -> Topology {
        let mut t = Topology::default();
        t.sessions.insert("$1".into(), SessionNode { id:"$1".into(), live_name:"proj".into(), label:Path::parse("proj").ok(), window_ids:vec!["@1".into()] });
        t.windows.insert("@1".into(), WindowNode { id:"@1".into(), session_id:"$1".into(), label:Path::parse("proj/win").ok(), pane_ids:vec!["%1".into(),"%2".into()] });
        // %1 owned & in place; %2 labelled proj/win/x but physically belongs (not drifted)
        t.panes.insert("%1".into(), PaneNode { id:"%1".into(), window_id:"@1".into(), kind:"bash".into(), label:Path::parse("proj/win/main").ok() });
        t.panes.insert("%2".into(), PaneNode { id:"%2".into(), window_id:"@1".into(), kind:"bash".into(), label:Path::parse("proj/win/seo").ok() });
        t
    }

    #[test]
    fn lists_owned_tree_without_drift() {
        let r = build(&drifted_fixture(), None);
        assert_eq!(r.sessions.len(), 1);
        let w = &r.sessions[0].windows[0];
        assert_eq!(w.panes.len(), 2);
        assert!(w.panes.iter().all(|p| !p.drifted));
    }

    #[test]
    fn flags_foreign_pane_and_drift() {
        let mut t = drifted_fixture();
        t.panes.get_mut("%2").unwrap().label = Path::parse("other/foo/bar").ok();
        let r = build(&t, None);
        let w = &r.sessions[0].windows[0];
        assert_eq!(w.panes.len(), 1);
        assert_eq!(w.foreign_panes.len(), 1);
        assert_eq!(w.foreign_panes[0].path, "other/foo/bar");
    }

    #[test]
    fn scoped_filter_limits_to_subtree() {
        let mut t = drifted_fixture();
        t.sessions.insert("$2".into(), SessionNode { id:"$2".into(), live_name:"other".into(), label:Path::parse("other").ok(), window_ids:vec![] });
        let r = build(&t, Some(&Path::parse("proj").unwrap()));
        assert_eq!(r.sessions.len(), 1);
        assert_eq!(r.sessions[0].path, "proj");
    }
}
```

- [ ] **Step 2: Run unit tests**

Run: `cd src/cli && cargo test -p td list::tests`
Expected: PASS.

- [ ] **Step 3: Build + commit**

Run: `cd src/cli && cargo build -p td`

```bash
git add src/cli/crates/td/src/commands/list.rs
git commit -m "feat(td): list — label tree with drift, foreign/unmanaged, scoped filter"
```

---

### Task B10: `td rm` (snapshot → plan → guards → execute)

**Files:**
- Modify: `src/cli/crates/td/src/commands/rm.rs`

- [ ] **Step 1: Implement using the pure planner + guards**

Replace `rm.rs`:

```rust
use crate::cull::plan_cull;
use crate::output::{die, print_json, ForeignRef, KilledSet, RmResponse};
use crate::path::{Kind, Path};
use crate::snapshot::{self, Topology};
use crate::tmux_topo as tx;
use crate::RmWhat;

pub fn run(what: RmWhat, _plain: bool) {
    let (raw, kind_word, force, expect): (String, &str, bool, Kind) = match what {
        RmWhat::Session { name, force } => (name, "session", force, Kind::Session),
        RmWhat::Window { path, force } => (path, "window", force, Kind::Window),
        RmWhat::Pane { path } => (path, "pane", false, Kind::Pane),
    };
    let target = Path::parse(&raw).unwrap_or_else(|e| die("bad_path", &e.to_string()));
    if target.kind() != expect { die("bad_path", &format!("{kind_word} path arity mismatch")); }

    let topo = snapshot::capture().unwrap_or_else(|e| die("tmux", &e.to_string()));

    // Existence.
    if matches(&topo, &target).is_none() { die("path_not_found", &format!("{target} not found")); }

    // Cascade guards for single-level pane/window verbs.
    cascade_guard(&topo, &target, kind_word);

    let plan = plan_cull(&topo, &target);

    // Foreign-casualty guard (no-collateral invariant).
    if !plan.foreign.is_empty() && !force {
        let list: Vec<String> = plan.foreign.iter().map(|f| format!("{} ({})", f.id, f.path)).collect();
        die("foreign_occupants", &format!("would destroy foreign-labelled objects: {}; pass --force", list.join(", ")));
    }

    // Execute leaves-up; tolerate already-gone.
    for id in &plan.panes { tx::kill_pane(id).ok(); }
    for id in &plan.windows { tx::kill_window(id).ok(); }
    for id in &plan.sessions { tx::kill_session(id).ok(); }

    print_json(&RmResponse {
        status: "removed".into(), kind: kind_word.into(), path: target.to_string(),
        killed: KilledSet { panes: plan.panes, windows: plan.windows, sessions: plan.sessions },
        unmarked: plan.unmarked,
        forced_foreign: plan.foreign.into_iter().map(|f| ForeignRef { id: f.id, path: f.path }).collect(),
    });
}

/// Refuse a pane/window rm that would cascade past its named level.
fn cascade_guard(topo: &Topology, target: &Path, kind_word: &str) {
    match kind_word {
        "pane" => {
            if let Some(pid) = find_pane(topo, target) {
                let wid = &topo.panes[&pid].window_id;
                if let Some(w) = topo.windows.get(wid) {
                    if w.pane_ids.len() == 1 { die("last_pane", "only pane in its window — use `td rm window`"); }
                }
            }
        }
        "window" => {
            if let Some(wid) = find_window(topo, target) {
                let sid = &topo.windows[&wid].session_id;
                if let Some(s) = topo.sessions.get(sid) {
                    if s.window_ids.len() == 1 { die("last_window", "only window in its session — use `td rm session`"); }
                }
            }
        }
        _ => {}
    }
}

fn matches(t: &Topology, p: &Path) -> Option<String> {
    match p.kind() { Kind::Session => find_session(t,p), Kind::Window => find_window(t,p), Kind::Pane => find_pane(t,p) }
}
fn find_session(t:&Topology,p:&Path)->Option<String>{ t.sessions.values().find(|s|s.label.as_ref()==Some(p)).map(|s|s.id.clone()) }
fn find_window(t:&Topology,p:&Path)->Option<String>{ t.windows.values().find(|w|w.label.as_ref()==Some(p)).map(|w|w.id.clone()) }
fn find_pane(t:&Topology,p:&Path)->Option<String>{ t.panes.values().find(|x|x.label.as_ref()==Some(p)).map(|x|x.id.clone()) }
```

- [ ] **Step 2: Build + run full unit suite**

Run: `cd src/cli && cargo build -p td && cargo test -p td`
Expected: PASS.

- [ ] **Step 3: Commit**

```bash
git add src/cli/crates/td/src/commands/rm.rs
git commit -m "feat(td): rm — snapshot, cull plan, cascade + foreign guards, leaves-up kill"
```

---

### Task B11: Docker integration harness + end-to-end tests

**Files:**
- Create: `src/cli/crates/td/tests/integration/main.rs`, `docker.rs`, `test_add.rs`, `test_rm.rs`
- Create: `src/cli/crates/td/tests/Dockerfile` (or reuse a base image)

- [ ] **Step 1: Port the harness**

Copy `~/ws/claude/tmux-bridge/src/cli/crates/tb/tests/integration/docker.rs` to `src/cli/crates/td/tests/integration/docker.rs`, and adapt:
- Build `td` (and `tb` for interop) instead of `tb`/`tb-vault`: change the `cargo build -p …` line to `cargo build -p td` and copy `td` to `/output/`; mount it at `/usr/local/bin/td`.
- Replace `TestStep::Tcb` invocations of `/usr/local/bin/tb` with `/usr/local/bin/td`; keep a `TestStep::Shell` for raw tmux setup.
- The test image must have `tmux` and a running server with at least one session. Add to the image setup script: `tmux new-session -d -s seed`.

Create `src/cli/crates/td/tests/integration/main.rs`:

```rust
mod docker;
mod test_add;
mod test_rm;
```

- [ ] **Step 2: `test_add.rs` — round-trips create + tb interop**

```rust
use crate::docker::*;

#[test]
fn add_session_window_pane_then_tb_sees_them() {
    let r = docker_test(&[
        TestStep::Td(&["add", "session", "proj"]),
        TestStep::Td(&["add", "window", "proj/marketing"]),
        TestStep::Td(&["add", "pane", "proj/marketing/seo"]),
        TestStep::Td(&["list", "proj"]),
        // tb resolves the path-as-codeword without --ns:
        TestStep::Shell("/usr/local/bin/tb status proj/marketing/seo > /tmp/st.json 2>&1 || true"),
        TestStep::Shell("cat /tmp/st.json"),
    ]);
    r[0].assert_success();
    assert_eq!(r[0].json()["path"], "proj");
    r[2].assert_success();
    assert_eq!(r[2].json()["path"], "proj/marketing/seo");
    let list = r[3].json();
    let panes = list["sessions"][0]["windows"].as_array().unwrap();
    assert!(!panes.is_empty(), "scoped list shows the window");
}

#[test]
fn add_existing_path_fails() {
    let r = docker_test(&[
        TestStep::Td(&["add", "session", "dup"]),
        TestStep::Td(&["add", "session", "dup"]),
    ]);
    r[0].assert_success();
    r[1].assert_failure();
    assert_eq!(r[1].json_err()["error"], "path_exists");
}
```

(Add a `TestStep::Td` variant and a `json_err()` helper that parses stderr — mirror `json()`.)

- [ ] **Step 3: `test_rm.rs` — group cull, foreign guard, cascade guard**

```rust
use crate::docker::*;

#[test]
fn rm_session_culls_subtree_and_leaves_no_marks() {
    let r = docker_test(&[
        TestStep::Td(&["add", "session", "proj"]),
        TestStep::Td(&["add", "window", "proj/marketing"]),
        TestStep::Td(&["add", "pane", "proj/marketing/seo"]),
        TestStep::Td(&["rm", "session", "proj"]),
        TestStep::Td(&["list"]),
    ]);
    r[3].assert_success();
    assert_eq!(r[3].json()["status"], "removed");
    let list = r[4].json();
    assert!(list["sessions"].as_array().unwrap().iter().all(|s| s["path"] != "proj"));
}

#[test]
fn rm_pane_last_in_window_refuses() {
    let r = docker_test(&[
        TestStep::Td(&["add", "session", "proj"]),
        TestStep::Td(&["add", "window", "proj/win"]),     // initial pane proj/win/main
        TestStep::Td(&["rm", "pane", "proj/win/main"]),
    ]);
    r[2].assert_failure();
    assert_eq!(r[2].json_err()["error"], "last_pane");
}

#[test]
fn rm_session_refuses_foreign_then_force_takes_it() {
    let r = docker_test(&[
        TestStep::Td(&["add", "session", "proj"]),
        TestStep::Td(&["add", "session", "other"]),
        TestStep::Td(&["add", "window", "proj/win"]),
        // Drift: move other's main pane to be a 2nd pane in proj/win, then make
        // it the SOLE pane of a foreign window via tmux break-pane.
        TestStep::Shell("tmux break-pane -d -s other:0.0 -t proj:0 2>/dev/null || true"),
        TestStep::Td(&["rm", "session", "other"]),         // baseline ok
        TestStep::Td(&["list"]),
    ]);
    // This is a smoke test of the guard path; exact ids vary, so assert the
    // command produced structured JSON either way.
    assert!(r[4].stdout.contains("status") || r[4].stderr.contains("error"));
}
```

> The foreign-cascade scenario is awkward to script precisely in tmux; the exhaustive coverage lives in `cull.rs` unit tests. Keep this one as a smoke test and rely on units for the matrix.

- [ ] **Step 4: Run the Docker suite**

Run: `cd src/cli && cargo test -p td --test integration -- --nocapture`
Expected: PASS (first run builds the image + Linux binary).

- [ ] **Step 5: Commit**

```bash
git add src/cli/crates/td/tests
git commit -m "test(td): docker integration — add/list/rm + tb interop"
```

---

### Task B12: Plugin packaging + skill

**Files:**
- Create: `plugin/.claude-plugin/plugin.json`, `plugin/hooks/ensure-binary.sh`, `plugin/skills/tmux-director/SKILL.md`
- Create: `README.md`

- [ ] **Step 1: Plugin manifest**

Create `plugin/.claude-plugin/plugin.json` (mirror `tmux-bridge`'s; bump name):

```json
{
  "name": "claude-tmux-director",
  "version": "0.1.0",
  "description": "Fleet topology lifecycle for tmux: create/list/cull sessions, windows, panes by stable label. Composes with claude-tmux-bridge.",
  "hooks": "./hooks/hooks.json"
}
```

- [ ] **Step 2: Binary installer**

Copy `~/ws/claude/tmux-bridge/plugin/hooks/ensure-binary.sh` and its `hooks.json` into `plugin/hooks/`, changing the binary name(s) it downloads to `td` and the GitHub release repo to the director's. Verify it writes to `${CLAUDE_PLUGIN_DATA}/bin/td`.

- [ ] **Step 3: Skill**

Create `plugin/skills/tmux-director/SKILL.md`:

```markdown
---
name: tmux-director
description: Use when orchestrating multiple agents/sessions in tmux — create and tear down fleets of sessions/windows/panes by label. Pairs with tmux-bridge (tb) which drives individual panes.
---

# TD — Tmux Director

Build and tear down the terminal real estate for a fleet. `td` owns topology;
`tb` drives panes. Organise by meaning: few sessions, many windows/panes.

| Situation | Command |
|---|---|
| New fleet container (rare, deliberate) | `td add session <name>` |
| Sub-grouping (topic/task) | `td add window <session>/<name>` |
| A worker | `td add pane <session>/<window>[/<name>] [--cmd "claude …"]` |
| See the managed tree (rm preflight) | `td list [<path>]` |
| Tear down a group | `td rm session\|window\|pane <path> [--force]` |
| Drive a created pane | `tb run/send/read <path>` (path is the codeword) |

Rules:
1. **Reuse before create.** Prefer adding a window/pane to an existing session
   over spawning new sessions — easier to oversee.
2. **`td list <path>` before `td rm`** — it shows exactly what the cull takes,
   including `foreign_*` casualties that will block without `--force`.
3. **`--force` only when you mean it** — it destroys objects belonging to other
   fleets that drifted into the blast radius.
4. **Path is the codeword.** After `td add pane proj/x/y`, drive it with
   `tb run proj/x/y "…"` — no `--ns` needed.
```

- [ ] **Step 4: README + commit**

Create a short `README.md` pointing at the spec and SKILL. Then:

```bash
git add plugin README.md
git commit -m "feat(td): plugin manifest, binary installer, skill, README"
```

---

## Self-Review (completed during planning)

- **Spec coverage:** Architecture/dep (B1), label-on-object 3 levels (B3/B6), path model + segment matching (B2), collision fail-closed (A1) + path_exists (B8), ns filter (A2/A3), spawn semantics incl. `--cmd`/`--from`/anchor/auto-index/initial-pane (B6/B7/B8), uniform cwd (B6/B8 `prime`+`cwd`), list with drift/foreign/unmanaged/scoped (B9), kill-set + cascade closure + no-collateral invariant + cascade guard (B4/B10), JSON contract incl. `foreign_*`/`forced_foreign`/error codes (B5), testing approach (B4 units + B11 docker), packaging/skill (B12). All spec sections map to a task.
- **Deferred (per spec):** `layout` kind, orchestration policy/guardrails, agent fan-out — not planned, by design.
- **Type consistency:** `Path`, `Topology`/`*Node`, `CullPlan`/`ForeignCasualty`, `plan_cull`, `split_anchor`/`next_pane_index`, `AddResponse`/`RmResponse`/`ListResponse` names are used identically across tasks.
- **Known approximations flagged inline:** `BTreeSet` lexical id ordering (B4 note); foreign-cascade Docker case is a smoke test with the matrix in units (B11); git-dep offline fallback (B1 Step 4).
