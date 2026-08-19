# tmux-director

`td` is a fleet-topology CLI for [tmux](https://github.com/tmux/tmux): it creates, lists, and tears down sessions, windows, and panes by a stable, human-readable label instead of tmux's ephemeral `session:window.pane` coordinates. It owns the structural layer — building and demolishing the terminal real estate for a fleet of workers — so that [`claude-tmux-bridge`](https://github.com/navistau/claude-tmux-bridge) (`tb`) can stay focused on the one thing it does well: driving a single pane. Together they cover the full lifecycle. `td` builds the fleet; `tb` runs it.

`td` was built for orchestrating multiple Claude Code agents in tmux, where a human wants to attach, oversee, and intervene at any time — but it doesn't know anything about Claude, and works the same way for any fleet of long-lived terminal workers.

## Why it's worth having

tmux's native addressing is positional and volatile: `%3` (a pane) or `session:1.2` both change meaning the moment something is killed, renamed, or moved. That's fine for one human driving one terminal by hand. It breaks down the moment a second process — an orchestrator agent — needs to reliably say "the SEO worker in the marketing project" hours after creating it, possibly after a human has renamed windows or dragged panes around.

`td` fixes this by storing the label *on the tmux object itself* (as a tmux user option), not deriving it from position. A pane keeps its path even if its window is renamed or the pane is moved to another window — `td list` will call that out (`drifted: true`) rather than silently losing track of it. The path is also the same string `tb` uses to address the pane, so there's no separate registry to keep in sync between the two tools.

## Terms

| Term | Meaning |
| --- | --- |
| **Path** | The stable label of an object, e.g. `proj/marketing/seo`. Doubles as the `tb` codeword for a pane. |
| **Label** | The path stored as a tmux option on the object (`@td` on sessions, `@td_w` on windows, `@tb_name` on panes) — the source of truth for identity. |
| **Live name** | tmux's own current name for the object. Cosmetic only; `td` never uses it for identity. |
| **Drift** | A labelled object whose live tmux position no longer matches what its path implies (moved window, joined pane). `td list` flags it; `td` still finds and operates on it by label. |
| **Foreign object** | A tmux object in the blast radius of a teardown that `td` did not create (no matching label). Blocked by default; `--force` includes it. |
| **Unmanaged object** | A tmux object that was never labelled at all, found alongside managed ones during a scan. Reported, never touched. |
| **Cull** | The full set of objects a `td rm` will destroy, computed as a snapshot-then-plan before anything is killed. |

## How it works

```mermaid
flowchart TD
    subgraph tmux server
        S1["session $1\n@td = proj"]
        W1["window @1\n@td_w = proj/marketing"]
        P1["pane %1\n@tb_name = proj/marketing/main"]
        P2["pane %2\n@tb_name = proj/marketing/seo"]
        S1 --> W1 --> P1
        W1 --> P2
    end
    A["td add pane proj/marketing/seo --cmd 'claude ...'"] -->|"split + label + launch"| P2
    B["td list proj"] -->|"scan labels, reconstruct tree"| S1
    C["tb run proj/marketing/seo '...'"] -->|"resolve label to %2, send keys"| P2
    D["td rm window proj/marketing"] -->|"snapshot, plan cull, kill leaves-up"| W1
```

`td add` splits or creates the target, writes the label, and (for `--cmd`) launches the command inside a shell wrapper so the pane survives the command exiting. `td list` reconstructs the label tree straight from tmux options — it never trusts cached state. `td rm` snapshots the whole server, computes the full casualty set (everything label-under the target path, plus any foreign objects only if `--force` is given), then kills leaves-up so a partial failure never orphans a parent.

## When to use it, and when not to

Use `td` when an orchestrator process needs to create and tear down tmux structure programmatically and reliably find things again later by name, even after a human has been poking around in the same session.

Don't reach for `td` if:
- You only ever drive panes you created by hand — `tb`'s `tb mark` is enough, and `td`'s label bookkeeping is pure overhead.
- You want exit-code capture on every spawned pane automatically. `td add pane --cmd "..."` panes are never `tb init`-sourced (by design — a command/agent pane is driven with `tb send`/`tb read`, not `tb run`). A **bare** `td add pane` (no `--cmd`) is meant to source `tb init` for this but does not yet — source it yourself before relying on `tb run`'s invisible exit-code capture on such a pane.
- You need a single binary that also drives panes. `td` and `tb` are separate, independent binaries by design (see [Design constraints](#design-constraints)); install both.

## Requirements

- tmux, on `PATH`.
- `claude-tmux-bridge` (`tb`), on `PATH`, if you intend to drive the panes `td` creates. `td` does not require `tb` to build or run its own commands, but the two are meant to be used together.
- macOS arm64 or Linux x64/arm64. No Windows or Intel-mac binaries.

## Installation

**Claude Code plugin (recommended):**

```sh
claude plugin marketplace add navistau/claude-marketplace
claude plugin install claude-tmux-director
```

The plugin's `SessionStart` hook (`plugin/hooks/ensure-binary.sh`) downloads a checksum-verified `td` binary from this repo's GitHub Releases the first time it's needed, and re-checks for a newer patch at most once a day.

**From source:**

```sh
git clone https://github.com/navistau/claude-tmux-director.git
cd claude-tmux-director
mise install               # pins rust 1.95, see mise.toml
cd src/cli
cargo build --release
# binary at target/release/td
```

## Quickstart: the path/codeword model

Everything in `td` and `tb` keys off one idea: a path is both the object's stable label and, for a pane, the exact string `tb` uses to drive it. There is no separate ID to look up.

```sh
# 1. Create a fleet container — rare, deliberate; prefer reusing an existing one.
td add session proj

# 2. Sub-group by topic. A window is the unit of "task type," not "worker."
td add window proj/marketing

# 3. Spawn a worker pane, launching an agent directly into it.
td add pane proj/marketing/seo --cmd "claude"

# 4. See the managed tree before you touch anything — always do this before `rm`.
td list proj

# 5. Drive the pane you just created — the path from step 3 *is* the tb codeword.
tb run proj/marketing/seo "what's the plan?"

# 6. Tear the group down. Previews via `td list` first; --force only if you mean
#    to take out objects td doesn't own that drifted into the blast radius.
td rm window proj/marketing
```

An unnamed pane auto-indexes (`proj/marketing/1`, `.../2`, …) instead of requiring an explicit third segment; a window's first, auto-adopted pane is always named `main`.

## Command reference

```
td add session <name>                                   [--cmd "..."]
td add window  <session>/<name>                          [--cmd "..."]
td add pane    <session>/<window>[/<name>] [-h|-v] [--from <pane-path>] [--cmd "..."]
td list        [<path>]
td rm session  <session>                                  [--force]
td rm window   <session>/<window>                          [--force]
td rm pane     <session>/<window>/<pane>
```

| Flag | Applies to | Effect |
| --- | --- | --- |
| `--cmd <shell-command>` | `add` | Runs inside the new pane's shell after creation. The pane survives the command exiting or crashing — it drops back to a live, drivable shell. |
| `-h` / `-v` | `add pane` | Split horizontally / vertically. Default target is the window's `main` pane, resolved to a stable pane id, never the tmux-focused pane. |
| `--from <pane-path>` | `add pane` | Split from a specific pane instead of the default anchor. Must be in the target window. |
| `--force` | `rm session`, `rm window` | Also destroy foreign (non-`td`-labelled) objects caught in the cull. Refused by default. Not available on `rm pane` — a single pane never has cascading casualties. |
| `--plain` | all commands | Reserved for a future human-readable output mode. **Currently accepted but has no effect — every command always emits JSON.** |

Output is JSON on stdout for a success, and a JSON `{"error": "<code>", "message": "..."}` object on stderr with a non-zero exit for a failure.

## Errors

| Code | Meaning |
| --- | --- |
| `bad_path` | The given path failed to parse (wrong segment count for the kind, or disallowed characters — segments are `[A-Za-z0-9_-]+`). |
| `path_exists` | `td add` target path already labels a live object. `td` never silently reuses or duplicates a path. |
| `path_not_found` | The target of `rm`, or a `--from` pane, doesn't label any live object. |
| `parent_missing` | `add window`/`add pane` named a session or window that doesn't exist (by label). |
| `ambiguous_path` | More than one live object carries the same label — a hand-created `tb mark` collided with a `td` path, or state has drifted into a duplicate. Resolve the collision (`tb unmark`/rename) before retrying. |
| `last_pane` | `rm pane` targeted a window's only pane. Use `rm window` to take the whole window instead. |
| `tmux` | The underlying `tmux` command failed; the message is tmux's own stderr. |

## Design constraints

- **`td` and `tb` share no code and know nothing about each other's internals.** Cooperation is entirely through a tmux-option convention (`@tb_name`/`@tb_ns`) that `tb` already reads — a `td`-created pane's path *is* its `tb` codeword. This keeps the two binaries independently buildable, versionable, and releasable.
- **Identity is the label, never the live tmux name or position.** Every `add`/`list`/`rm` scans for the stored option; nothing is inferred from tmux's current coordinate system. This is what lets a human freely rename windows or drag panes around without breaking either tool.
- **`rm` always snapshots before it mutates.** The full cull/casualty set — including which foreign objects would be caught — is computed from one point-in-time scan before any `kill` call, and killed leaves-up, so a mid-teardown failure can't orphan a parent object.
- **No spawn policy lives in the binary.** Reuse-before-create, "don't over-spawn," organizing by topic vs. worker — all of that is left to the caller (or the `plugin/skills/tmux-director/SKILL.md` prompt guidance), not enforced by `td` itself. `td` is deliberately a dumb, reliable lifecycle primitive.

## Tests

```sh
cd src/cli
cargo test
```

35 tests: 27 unit tests over the pure logic — the cull planner, the path model, split-anchor selection, auto-indexing — run with no tmux required, plus 8 integration tests that build the real `td` binary and drive it as a subprocess against a private tmux server on an isolated socket (`TD_TMUX_SOCKET`, test-only; has no effect outside the test harness). The integration suite needs `tmux` on `PATH` and takes under a minute.

## Docs

- **Design spec:** [`docs/superpowers/specs/2026-06-26-tmux-director-design.md`](docs/superpowers/specs/2026-06-26-tmux-director-design.md)
- **Implementation plan:** [`docs/superpowers/plans/2026-06-27-tmux-director-implementation.md`](docs/superpowers/plans/2026-06-27-tmux-director-implementation.md)
- **Claude skill:** [`plugin/skills/tmux-director/SKILL.md`](plugin/skills/tmux-director/SKILL.md)

## Contributing, Security, License

- [CONTRIBUTING.md](CONTRIBUTING.md) — branch model, build/test, documentation style.
- [SECURITY.md](SECURITY.md) — report vulnerabilities via GitHub Security Advisories, not a public issue.
- [LICENSE](LICENSE) — [AGPL-3.0-only](https://www.gnu.org/licenses/agpl-3.0.html).
