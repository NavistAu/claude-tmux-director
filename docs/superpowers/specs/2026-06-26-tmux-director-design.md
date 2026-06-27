# tmux-director (`td`) — Design

**Status:** Design / approved for planning
**Date:** 2026-06-26
**Related:** `tmux-bridge` (`tb`) — the per-pane interaction tool this builds on.

## Motivation

We want a controller (orchestrator) agent to run a *fleet* of worker agents in
tmux, where a human can attach, oversee, and intervene at any time. tmux is the
substrate because it gives free, native oversight: attach to a session, tab
through windows, watch split panes live.

`tb` deliberately does **one thing**: it is the link to a *single* pane at a
time (run/send/read/status/signal). It has no notion of topology and creates or
destroys nothing — that absence was intentional. Fleet orchestration needs the
opposite: create/destroy sessions, windows, and panes; address them as a
hierarchy; tear down a whole group at once.

Rather than bloat `tb`, `td` is a **parallel, dumb lifecycle tool**: it builds
and tears down the terminal real estate. The *policy* for how/when to spawn
(guardrails against overeager spawning, reuse-before-create, organisation by
topic/type) is **not** in the engine — it lives in the `td` skill/prompt, and in
a future orchestration spec.

## Scope of this spec

In scope:
- A new `td` binary + skill in a new `~/ws/claude/tmux-director/` repo.
- A minor namespace extension to `tb` (in the `tmux-bridge` repo).

Explicitly **out** of scope (future orchestration spec):
- Spawn guardrails / caps / reuse-before-create / "standard patterns".
- Launching, prompting, fan-out/fan-in of agents (the agent does that via `tb`).
- `layout` presets (deferred — see Deferred).

## Architecture

Two repos, one shared library, distributed as prebuilt binaries.

- **`tmux-bridge`** (existing): owns `tb`, `tb-vault`, and the `tb-core` crate.
- **`tmux-director`** (new): owns `td` + its skill. It depends on the
  `tb-core` crate from the sibling `tmux-bridge` repo (never crates.io).
  - End users never see the source dep: `td` ships as a prebuilt binary via
    GitHub Releases (the existing `ensure-binary.sh` SessionStart pattern).
  - **Source-graph determinism (OPEN — needs decision).** A raw relative
    `path = "../tmux-bridge/..."` dep is fine for local dev but makes a release
    build depend on whatever happens to be checked out at that sibling path. To
    keep release builds deterministic **without** publishing to crates.io, pick
    one:
    - **(a) pinned git dep** — `tb-core = { git = "…tmux-bridge", rev = "…" }`,
      with a local `[patch]` to the sibling path for dev. Recommended: explicit
      pin, dev override stays ergonomic.
    - **(b) git submodule** of `tmux-bridge` at a pinned commit.
    - **(c) documented release checkout matrix** — release CI checks out a
      named `tmux-bridge` ref before building. Simplest, least robust.
    Either way the `--ns` change to `tb` and the `td` build that consumes it must
    advance together; the pin is what couples them.

### Division of labour

| Concern | Owner |
|---|---|
| Create/destroy sessions, windows, panes; group teardown; topology listing | `td` (calls tmux directly) |
| Per-pane interaction (run/send/read/status/signal) | `tb` (unchanged) |
| Pane identity (`PaneId`/`%N`), tmux wrappers, mark store | `tb-core` (shared) |

`td` does **not** wrap the `tb` binary as a subprocess. It links `tb-core` and
calls its functions directly (marking, pane-id resolution, tmux helpers). The
skill instructs the agent: `td` for topology, `tb` for driving a pane.

## Addressing model

Topology mirrors tmux's native hierarchy and biases toward **few sessions, many
windows/panes** — easier to oversee in one attached session.

- A **session** is a rare, deliberate, semantically-meaningful container
  (a project, a milestone, a fleet).
- A **window** is a sub-grouping (a topic / task-type).
- A **pane** is an individual worker, created by **splitting** a window.

The **path is the codeword**:

| Node | Path / codeword | Example |
|---|---|---|
| session | `<session>` | `proj` |
| window | `<session>/<window>` | `proj/marketing` |
| pane | `<session>/<window>/<pane>` | `proj/marketing/seo` |

Paths are globally unique across fleets (`proj/marketing/seo` vs
`infra/net/seo`), so `tb` can target any pane by its path with no extra
ceremony: `tb run proj/marketing/seo "..."`.

**Pane naming (3rd segment).** Resolved (was OQ1):

- A window's auto-adopted initial pane is always named **`main`**
  (`proj/marketing/main`) — reserved, readable, distinct from explicit splits.
- An omitted name on `td add pane` is **auto-indexed `1, 2, …`**, allocated
  **monotonically**: next = (max numeric pane segment currently in that window)
  + 1, scanning labels. Gaps from killed panes are **not reused** while any
  numeric pane survives — so a freshly spawned worker never silently inherits a
  path a stale handle/log referenced (kill `/2` with `/1,/3` present → next is
  `/4`). `main` is not numbered; numeric panes start at `1`.

Allowed path characters: each segment matches `[A-Za-z0-9_-]+`. `/` is the only
separator; whitespace and shell metacharacters are rejected at `td add` time.

### Identity & renames — label on the object, not the live name

This inherits `tb`'s existing invariant (the `session:window.pane` coordinate is
display-only; identity is the stable id). `td` extends the label-on-object
pattern across all three tmux levels:

| Level | Stable tmux id | Stored label option |
|---|---|---|
| session | `$N` | session option `@td` |
| window | `@N` | window option `@td` |
| pane | `%N` | pane option `@tb_name` (+ `@tb_ns`) |

`td` **always addresses by the stored label**, never by the live tmux
session/window name. It sets the label at create time and scans for it on every
`add`/`rm`/`list`. Consequences:

- A human renaming a tmux window or session does **not** break `td` or `tb`:
  the label rides the object's stable id. The live name and the path may diverge
  cosmetically; `td list` shows the path (label) as the source of truth and the
  live tmux name only as annotation.
- `td add window proj/marketing` finds session `proj` by the session whose `@td`
  label is `proj` — not by tmux's current name for it.

**Topology drift — the label is authority, the path is nominal.** tmux lets a
human `move-window` between sessions or `join-pane` between windows. After that, a
pane labelled `proj/marketing/seo` may *physically* live under some other window,
while the path still *reads* as containment. `td` resolves this by never
inferring containment from the path:

- **Addressing is per-object, by label, location-independent.** `td rm pane
  proj/marketing/seo` finds the one pane carrying that label and kills it
  wherever it now sits. `td rm window proj/marketing` finds the window labelled
  `proj/marketing` (its `@td`) and kills it even if it's been moved to another
  session.
- **Culling is a by-label sweep, not a physical-tree walk.** `td rm session
  proj` kills the session object labelled `proj` *and* sweeps every object whose
  **label** is segment-under `proj/…`, by label lookup — so a worker the human
  dragged elsewhere is still torn down. (This is why cull can't rely on tmux
  containment.)
- **`td list` reports the label hierarchy** (reconstructed from labels), with
  each node's physical `stable_id` shown. When a node's *physical* parent ≠ its
  *label* parent, it's annotated `drifted: true` — oversight without pretending
  the tree is physically intact.

**Create-time live-name collisions.** The live tmux session/window name is
cosmetic (a status-bar convenience); identity is the `@td` label. `td` sets the
live name to the path segment *for readability* but does **not** require it: if
an unrelated unlabelled tmux session already holds that live name, `td` creates
its session anyway and disambiguates the live name (suffix, e.g. `proj-2`) while
the label stays `proj`. Path uniqueness is checked against **labels**, not live
names — a pre-existing unlabelled `proj` session never blocks `td add session
proj`.

### Collision contract

`tb-core` today resolves a codeword by **first match** and does not enforce
uniqueness at mark time (verified in `resolve_codeword`/`resolve_target` and
`mark`). The "globally unique path" claim must be enforced, not assumed:

- **`td add` fails closed** if the target codeword (path) already labels a live
  object — no silent reuse, no second object with the same path.
- **Resolution fails closed on ambiguity**: if a scan finds >1 object with the
  same label, `tb-core` returns an error rather than picking the first. This
  tightens a latent `tb-core` bug and lands as part of the `tmux-bridge` change.
- A hand-created `tb mark` colliding with a `td` path surfaces as the same
  ambiguity error on next resolve — caller must `unmark`/rename to proceed.

## Command surface

```
td <verb> <kind> <path> [args]
```

Verbs: `list` | `add` | `rm`. Kinds: `session` | `window` | `pane`.

```
td add session <name> [--cmd "..."]              # new detached session (heavyweight, deliberate)
td add window  <session>/<name> [--cmd "..."]    # new window in an existing session
td add pane    <session>/<window>[/<name>] [-h|-v] [--from <pane-path>] [--cmd "..."]
                                                 #   split a pane in the window into a new pane
td list [<path>]                                 # topology tree: session > window > pane,
                                                 #   each with codeword + kind (from tb-core)
td rm session <session>                          # kill session + unmark all marks under it
td rm window  <session>/<window>                 # kill window + unmark its panes
td rm pane    <session>/<window>/<pane>          # kill one pane + unmark it
```

Output is JSON by default (consistent with `tb`), `--plain` for humans.

### Spawn / init semantics

A spawned pane is **always marked** (so `tb` can target it). "Init" beyond
marking is conditional on what runs in the pane:

- **Bare shell pane** (`td add pane proj/win/x`): mark + source `tb init`
  (the shell integration enabling invisible exit-code capture). This is the
  pane you later drive with `tb run`.
- **Command/agent pane** (`td add pane proj/win/x --cmd "claude …"`): mark +
  launch the command. **No** shell init — an agent pane is a REPL/TUI driven
  with `tb send`/`tb read`, where exit-code capture is meaningless.

`--cmd` is the primary fleet path: it makes spawn+launch atomic instead of
spawn-then-`tb send`.

#### `--cmd` execution contract

- **The pane always runs a shell; `--cmd` is run *inside* it**, not exec-ed as
  the pane's root process. So the pane **survives the command exiting or
  crashing** — it drops back to a live, drivable shell, and `tb read` shows the
  command's output/error. (Mechanism — wrapper `sh -c '<cmd>; exec $SHELL'` vs
  `remain-on-exit on` vs send-after-ready — is an implementation choice for
  planning; the *contract* is "pane persists and stays drivable.")
- **Shell-interpreted**: `--cmd` is a shell command string (quoting is shell
  quoting), not an argv vector.
- **cwd/env**: inherits the split-source pane's cwd and the tmux session
  environment. No `--cwd`/`--env` flags in v1 (YAGNI; the orchestrator can `cd`
  inside `--cmd`).
- **Startup race**: if the mechanism sends the command after spawn rather than
  passing it to `split-window`, `td` must wait for the shell to be ready before
  sending (don't fire into a pty before the line editor is up). Planning picks
  the mechanism that avoids this.

#### Split target (determinism)

`tmux split-window` splits a *pane*; given only a window it splits that window's
**active** pane — which a human changes just by focusing elsewhere. `td` must not
depend on focus:

- `td` **always resolves the split target to a stable `%N` and passes `-t %N`**
  explicitly — never the implicit active pane.
- Default target = the window's **`main`** pane (the labelled initial pane). So
  repeated `td add pane proj/marketing/<x>` deterministically fan out from
  `main` regardless of where the human is looking.
- **If `main` is gone** (a human killed it), fall back deterministically to the
  labelled pane in that window with the **lexicographically smallest path**
  (focus-independent). If the window has *no* labelled pane left, fail with
  `no_split_anchor` — the caller passes `--from` or recreates the window.
- `--from <pane-path>` overrides the target (e.g. split a specific worker).
- `-h`/`-v` set split direction as before.

**Initial pane of a new session/window.** `tmux new-session` and `new-window`
each create one window+pane unavoidably. `td` adopts that pane rather than
leaving it unlabelled:

- `td add session proj [--cmd …]` → creates session `proj`, renames its default
  window to a stable initial name, and auto-marks its sole pane as
  `proj/main/main`. `--cmd`, if given, runs in that pane (else a shell + init).
- `td add window proj/marketing [--cmd …]` → creates the window and auto-marks
  its initial pane `proj/marketing/main`. `--cmd` runs there.
- So after either command exactly one drivable, labelled pane exists — no orphan
  shells. (Initial-pane name is `main` — see Pane naming.)

## Namespace (the `tb` change)

Problem: `td` marks many panes; without separation they flood `tb list`,
annoying hand-driven `tb` work in the same tmux server.

Fix — namespace the **listing**, not the **resolution**:

- New `@tb_ns` tmux pane option, default `"default"`.
- `td` marks its panes with `@tb_ns = <session name>` (the path's top segment).
- `tb list` / `tb clear` / `tb prune` gain `--ns <name>` and `--all-ns`; they
  show/operate on `default` only unless told otherwise.
  - `tb list` → your hand-driven panes only.
  - `tb list --ns proj` → just the `proj` fleet.
- **Codeword resolution stays namespace-blind**: `tb run proj/marketing/seo`
  works with no `--ns` flag, because codewords (paths) are globally unique.
  Namespace affects only enumerate-style commands.

The `tmux-bridge` changes are two, both small: (1) this `--ns` listing filter in
the `tb` binary + `tb-core` mark store, and (2) the fail-closed-on-ambiguity
resolution tightening from the Collision contract above.

## Lifecycle / cull

Group teardown is the headline feature:

- `td rm session proj` kills the tmux session **and** removes every `tb` mark
  under `proj` (so no stale marks linger — analogous to `tb prune` but scoped
  and proactive).
- `td rm window proj/marketing` / `td rm pane proj/marketing/seo` do the same at
  their level.
- **Matching is path-segment-bounded, never string-prefix.** "under `proj`"
  means the segment sequence `["proj", …]` — it matches `proj/marketing/seo` but
  **not** `proj2/…` or a session literally named `project`. Same for window
  culls (`proj/marketing` must not catch `proj/marketing2`). Implementation:
  split the stored label on `/` and compare segment vectors, don't
  `starts_with` on the raw string.
- `td list` is the situational-awareness command: the current tree, each node
  annotated with its codeword and (for panes) `kind` via `tb-core`.

**Cascade guard — each verb destroys only its named level.** In tmux,
`kill-pane` on a window's *last* pane destroys the window, and `kill-window` on a
session's *last* window destroys the session. Letting `td rm pane` silently take
a window (and maybe a session) with it would break the blast-radius contract and
under-report the kill. So:

- **`td rm pane` refuses** if the pane is the only one in its **current physical
  window** (checked post-move, not by label) — error `last_pane`, message: use
  `td rm window`. 
- **`td rm window` refuses** if it's the only window in its current physical
  session — error `last_window`: use `td rm session`.
- `td rm session` has no guard — the session is the outermost blast radius and is
  *meant* to take everything under it (managed or not).

This keeps each verb honest: `rm pane` kills exactly a pane, never a cascade.

**Unmanaged children (human intervention).** Humans may split panes or open
windows directly inside a labelled session. The model:

- **A `td rm` at level X is `tmux kill-<X>` — it kills the whole tmux object at
  that level, labelled descendants or not.** The session/window is the declared
  *blast radius*; that's the point of group teardown. So `td rm session proj`
  can take unmanaged children with it.
- To make that non-surprising, **`td list` surfaces unmanaged children**: it
  shows the labelled tree as the managed structure but annotates each window/
  session with a count (and ids) of unlabelled panes/windows present. Nothing td
  would destroy is invisible beforehand.
- `td rm`'s JSON `killed` lists every pane id actually killed (managed or not),
  so the teardown is auditable after the fact.

## Out of scope / deferred

- **Orchestration policy** (guardrails, caps, reuse-before-create, organisation
  patterns) → future spec + skill prompt. The engine stays a sharp dumb tool.
- **Agent launching / fan-out / fan-in** → the agent does this with `tb`.
- **`layout` kind** (wrapping tmux `select-layout` presets) → deferred to v2;
  YAGNI until the basics are in use.

## Output contract (JSON)

JSON is the default (mirror `tb`'s `output.rs` style — typed structs, `--plain`
fallback). **Status: provisional sketch — these shapes are finalized as the first
step of planning, before any code or test depends on them.** The shapes below
fix the *intent and field set*; exact names are settled then.

- `add` → `{ "status": "added", "kind": "pane|window|session", "path": "proj/marketing/seo", "stable_id": "%23", "kind_detail": "shell|repl|…", "cmd": "…|null" }`
- `list` → `{ "sessions": [ { "path": "proj", "stable_id": "$3", "live_name": "proj", "unmanaged_windows": [ "@9" ], "windows": [ { "path": "proj/marketing", "stable_id": "@7", "unmanaged_panes": [ "%30" ], "panes": [ { "path": "proj/marketing/seo", "stable_id": "%23", "kind": "repl", "drifted": false } ] } ] } ] }` — typed `unmanaged_windows`/`unmanaged_panes` (no mixed-id field); `drifted` flags physical-parent ≠ label-parent.
- `rm` → `{ "status": "removed", "kind": "session", "path": "proj", "killed": [ "%23", "%24" ], "unmarked": [ "proj/marketing/seo", … ] }` — `killed` includes unmanaged panes taken by the teardown.
- error → `{ "error": "<machine_code>", "message": "<human>" }` with codes at
  least: `path_exists`, `ambiguous_path`, `path_not_found`, `bad_path`,
  `parent_missing`, `last_pane`, `last_window`, `no_split_anchor`.

## Testing approach

Mirror `tmux-bridge`: cargo integration tests that spin a real tmux server
(headless), exercise create → mark → drive (via `tb-core`) → group-cull, and
assert:

- paths resolve after a tmux **rename** of the window/session (label-on-object);
- `td add` on an existing path fails with `path_exists`; a duplicate label makes
  resolution fail with `ambiguous_path` (collision contract);
- `td rm session proj` leaves zero stale marks and does **not** touch `proj2`
  (segment-bounded matching);
- repeated `td add pane` fan out from `main` regardless of which pane is active
  (split-target determinism); `--from` redirects the split;
- `td add session proj` succeeds when an unlabelled tmux session named `proj`
  already exists (live-name collision → label is source of truth);
- a `--cmd` pane survives the command exiting (pane drops to a drivable shell);
- `td list` reports a human-added unmanaged pane under its window;
- after `move-window`/`join-pane`, addressing still works by label, cull sweeps
  the relocated object by label, and `td list` marks it `drifted` (topology
  drift / label authority);
- `td rm pane` on a window's last pane fails `last_pane`; `td rm window` on a
  session's last window fails `last_window` (cascade guard);
- with `main` killed, `td add pane` splits the lex-smallest labelled pane; with
  no labelled pane, fails `no_split_anchor`;
- auto-index allocation is monotonic: kill `/2` (with `/1,/3`) → next omitted
  name is `/4`, not `/2`;
- `@tb_ns` filtering works in `tb list`.

Reuse the existing docker/tmux test harness pattern where practical.

## Open questions for review

1. ~~Pane auto-naming~~ — **Resolved:** initial pane `main`; omitted names
   auto-index `1,2,…` monotonically (no gap reuse). See Pane naming.
2. Should `td add window` / `td add session` accept an optional `--cmd` for
   their initial pane too, or is `--cmd` pane-only? (Spec currently says yes.)
3. Source-graph determinism for the `tb-core` dep — pinned git rev (a),
   submodule (b), or release checkout matrix (c). See Architecture.
