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

Two repos, two standalone binaries, distributed as prebuilt binaries.

- **`tmux-bridge`** (existing): owns `tb`, `tb-vault`, `tb-core`.
- **`tmux-director`** (new): owns `td` + its skill.
  - **Standalone (RESOLVED — supersedes earlier "pinned git dep").** `td` does
    **not** link `tb-core`. It reimplements its small tmux-exec layer and uses
    plain string ids (`%N`/`@N`/`$N`) it never parses, so there's nothing to
    share at the source level. This removes the cross-repo build coupling
    entirely; Part A (`tb`) and Part B (`td`) are independent. (The user offered
    this explicitly as "just expect `tb` on PATH.")
  - **Runtime independence.** `td` and `tb` are independent binaries, both
    expected on PATH. `td` does **not** shell out to `tb`; interop is purely the
    `@td`/`@tb_name`/`@tb_ns` tmux-option **convention**, which `tb` already
    reads. The skill tells the agent: `td` for topology, `tb` for driving a pane.
  - End users get `td` as a prebuilt binary via GitHub Releases (the existing
    `ensure-binary.sh` SessionStart pattern).

### Division of labour

| Concern | Owner |
|---|---|
| Create/destroy sessions, windows, panes; group teardown; topology listing | `td` (calls tmux directly) |
| Per-pane interaction (run/send/read/status/signal) | `tb` (unchanged) |

`td` and `tb` share no code; they cooperate only through the `@tb_name`/`@tb_ns`
tmux-option convention (a `td`-created pane's path *is* its `tb` codeword).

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
  **monotonically**: next = (max numeric trailing segment among **all live pane
  labels whose first two segments equal the target window path**) + 1 —
  **regardless of where those panes physically live now**. A drifted
  `proj/marketing/3` still counts, so allocation never collides with it. Gaps
  from killed panes are **not reused** while any numeric pane survives (kill `/2`
  with `/1,/3` present → next is `/4`). `main` is not numbered; numeric panes
  start at `1`.

Allowed path characters: each segment matches `[A-Za-z0-9_-]+`. `/` is the only
separator; whitespace and shell metacharacters are rejected at `td add` time.

### Identity & renames — label on the object, not the live name

This inherits `tb`'s existing invariant (the `session:window.pane` coordinate is
display-only; identity is the stable id). `td` extends the label-on-object
pattern across all three tmux levels:

| Level | Stable tmux id | Stored label option |
|---|---|---|
| session | `$N` | session option `@td` |
| window | `@N` | window option `@td_w` |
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
                                                 #   each with codeword + kind (pane_current_command)
td rm session <session> [--force]                # cull session's label-subtree (see Lifecycle)
td rm window  <session>/<window> [--force]       # cull window's label-subtree
                                                 #   --force (session/window): take foreign-labelled casualties too
td rm pane    <session>/<window>/<pane>          # kill one pane + unmark it (no --force)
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
- **cwd/env (uniform across all three `add` verbs)**: every spawned object —
  `add session`, `add window`, and `add pane` — sets its start directory
  **explicitly to `td`'s own invocation cwd** (tmux `-c <td-cwd>`), not tmux's
  ambient default and not the (focus-dependent) active pane. One deterministic
  rule, no inheritance guessing. The orchestrator places work by `cd`-ing before
  it calls `td`, or by prefixing `cd` inside `--cmd`. Environment is whatever
  tmux propagates for a new pane (server/`update-environment`). No `--cwd`/`--env`
  flags in v1 (YAGNI).
- **Startup race**: if the mechanism sends the command after spawn rather than
  passing it to `split-window`, `td` must wait for the shell to be ready before
  sending (don't fire into a pty before the line editor is up). Planning picks
  the mechanism that avoids this.
- **A command pane stays a send/read pane for its whole life** — including after
  the command exits and it drops to a shell. It is **never** auto-`tb init`-ed,
  so `tb run`'s invisible exit-code capture is *intentionally absent* there
  (the pane's purpose is interactive driving, and detecting exit+shell-readiness
  to retro-init isn't worth it). Need exit-code capture? Spawn a bare shell pane
  (no `--cmd`), or source `tb init` in it yourself.

#### Split target (determinism)

`tmux split-window` splits a *pane*; given only a window it splits that window's
**active** pane — which a human changes just by focusing elsewhere. `td` must not
depend on focus:

- `td` **always resolves the split target to a stable `%N` and passes `-t %N`**
  explicitly — never the implicit active pane.
- Default target = the window's **`main`** pane (the labelled initial pane). So
  repeated `td add pane proj/marketing/<x>` deterministically fan out from
  `main` regardless of where the human is looking.
- **If `main` is gone** (a human killed it), fall back deterministically:
  smallest **numeric** labelled pane by *integer* value (so `/2` before `/10`),
  else the lexicographically-smallest *explicit* (non-numeric) name. If the
  window has *no* labelled pane left, fail with `no_split_anchor` — the caller
  passes `--from` or recreates the window.
- `--from <pane-path>` overrides the target (e.g. split a specific worker). It
  **must physically reside in the target window** — splitting always lands the
  new pane in the source pane's window, so an out-of-window `--from` would birth
  the new pane drifted from its own label. `td` rejects that with
  `foreign_split_anchor` rather than silently creating drift.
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
- `td` marks its panes with `@tb_ns =` the **session label** (the path's top
  segment), *not* the tmux live session name — so a live-name disambiguation
  suffix never leaks into the namespace.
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

The blast radius must be **explicit, deterministic, and visible** even after a
human has moved or mixed labelled objects. So cull is defined as a kill-*set*
computed from labels, not as a physical `kill-session`/`kill-window` hammer.

**Kill-set computation (deterministic, snapshot-before-mutate).** `td rm <kind>
<path>` computes everything from a single up-front snapshot — **no tmux state is
mutated until the whole plan is built**:

1. **Match by label.** Find every object whose **label** is `<path>` itself or
   segment-under it (the *target set*). Matching is **path-segment-bounded, never
   string-prefix** — "under `proj`" is the segment sequence `["proj", …]`,
   matching `proj/marketing/seo` but **not** `proj2/…` or a session named
   `project`. Split the label on `/` and compare segment vectors.
2. **Snapshot physical structure** of every object touched: for each matched
   container (session/window) record *all* its current physical occupants
   (labelled, foreign-labelled, or unlabelled); for each matched leaf record its
   physical container chain. This snapshot — not a live re-query — is what makes
   `killed`, `unmanaged_*`, and `foreign_*` reliable.
3. **Build the casualty set** — everything that actually dies, in three parts:
   - **(a) the target set** (the label-matched objects);
   - **(b) physical descendants of every killed container** — killing a target
     window kills *all* panes physically in it, and a target session kills all
     its windows' panes, **including unlabelled and foreign-labelled occupants**
     that were never in the target set;
   - **(c) cascade closure** — any *other* container left empty as a consequence:
     a window drained to zero panes is destroyed by tmux, a session drained to
     zero windows likewise. (This is the case where a target leaf had drifted
     into an out-of-subtree host container and was its last occupant.)
   The casualty set = a ∪ b ∪ c.
4. **Detect foreign casualties** (see invariant below) over the **whole casualty
   set**, not just the target set.
5. **Collect stable ids, dedupe** (a drifted pane is reachable both by label and
   by sitting in a matched container — count once).
6. **Kill leaves-up** by id (`%N` panes, then `@N` windows, then `$N` session);
   tmux auto-collapses emptied containers, so later kills may be no-ops —
   tolerate already-gone.

Because the target set is *by label*, a worker the human
`move-window`/`join-pane`'d elsewhere is still found and killed; because we kill
by id leaf-up over a snapshot, nothing un-enumerated is silently taken.

**The no-collateral invariant — fail closed on any foreign-labelled casualty.**
A single rule covers both directions of human mixing:

- A foreign-labelled object (label **outside** `<path>`) that sits *inside* a
  container we kill, **and**
- a foreign-labelled *container* destroyed by the cascade because the target's
  drifted object was its last occupant (e.g. `proj/marketing/seo` was
  `join-pane`d as the only pane of foreign window `other/foo` — killing `seo`
  destroys `other/foo`),

are **the same kind of cross-fleet collateral**. If the **casualty set** (step 3)
contains **any** object labelled outside `<path>`, `td rm` **refuses** with
`foreign_occupants`, listing every foreign casualty — unless `--force`, which
takes them and records them in `forced_foreign`.

- **Unlabelled** casualties are *not* protected — scratch with no fleet identity;
  taken and reported in `killed`. Only foreign **labels** trip the guard, whether
  occupant or cascaded container.
- **Unlabelled out-of-subtree *host* containers are acceptable collateral
  (decided).** When a target leaf drifted into an *unlabelled* host window/
  session and was its last occupant, killing the leaf destroys that host. This is
  allowed without `--force`: the host is only destroyed *because* it was emptied,
  so nothing but an empty husk is lost — consistent with "unlabelled = fair
  game." Had the host held anything else, it wouldn't have emptied, so the
  cascade never reaches it. Only **labelled** host containers are protected.

**Cascade guard — each verb destroys only its named level.** `kill-pane` on a
window's last pane destroys the window (and a last window destroys the session).
So:

- **`td rm pane` refuses** if the pane is the only one in its **current physical
  window** (checked post-move) — `last_pane`, message: use `td rm window`.
- **`td rm window` refuses** if it's the only window in its current physical
  session — `last_window`: use `td rm session`.
- `td rm session` has no last-level guard — the session is the outermost radius.

**Visibility — `td list` surfaces everything that would die.** Beyond the
labelled tree (each node annotated with codeword, `kind`, and `drifted`), each
physical container reports its non-owned occupants split by type:
`unmanaged_*` (unlabelled) and `foreign_*` (labelled under another path). Nothing
a teardown could destroy is invisible beforehand, and `td rm`'s JSON `killed`
lists every id actually killed for after-the-fact audit.

**Scoped `td list <path>` is the rm preflight.** No `kind` word — the **path
arity selects the scope** (1 segment = session, 2 = window, 3 = pane), the same
arity→kind rule the `Path` type enforces; `td list` with no path is the whole
managed forest. It shows the label subtree under `<path>` (drifted members
included, flagged `drifted`) **and** the `unmanaged_*`/`foreign_*` occupants of
every physical container that subtree currently touches. This previews the great
majority of what `td rm <path>` would take.

It is a *preview*, not the authoritative gate: a target leaf that drifted into a
foreign container in **another, out-of-scope session** can be a cascade casualty
that a subtree-rooted listing won't render. `td rm` is the authority — it
computes the full casualty set and **fails closed listing every foreign casualty
before destroying anything** (§ Lifecycle), so nothing foreign is ever destroyed
unseen even if the preflight didn't surface it.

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
- `list` → `{ "sessions": [ { "path": "proj", "stable_id": "$3", "live_name": "proj", "unmanaged_windows": [ "@9" ], "foreign_windows": [ {"id":"@8","path":"other/x"} ], "windows": [ { "path": "proj/marketing", "stable_id": "@7", "unmanaged_panes": [ "%30" ], "foreign_panes": [ {"id":"%31","path":"other/foo/bar"} ], "panes": [ { "path": "proj/marketing/seo", "stable_id": "%23", "kind": "repl", "drifted": false } ] } ] } ] }` — `unmanaged_*` are unlabelled occupants; `foreign_*` are occupants labelled under another path; `drifted` flags physical-parent ≠ label-parent.
- `rm` → `{ "status": "removed", "kind": "session", "path": "proj", "killed": { "panes": ["%23","%24"], "windows": ["@7"], "sessions": ["$3"] }, "unmarked": [ "proj/marketing/seo", … ], "forced_foreign": [ {"id":"@8","path":"other/x"} ] }` — `killed` is **typed by level** (the casualty set spans panes/windows/sessions, so a flat id list would be ambiguous); each `killed.*` array includes unlabelled occupants taken. `forced_foreign` lists the foreign-labelled casualties (any level) taken under `--force`, as `{id, path}` objects.
- error → `{ "error": "<machine_code>", "message": "<human>" }` with codes at
  least: `path_exists`, `ambiguous_path`, `path_not_found`, `bad_path`,
  `parent_missing`, `last_pane`, `last_window`, `no_split_anchor`,
  `foreign_split_anchor`, `foreign_occupants`.

## Testing approach

Mirror `tmux-bridge`: cargo integration tests that spin a real tmux server
(headless), exercise create → mark → drive (via `tb` for interop) → group-cull,
and assert:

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
- with `main` killed, `td add pane` splits the smallest *numeric* labelled pane
  (`/2` before `/10`); with no labelled pane, fails `no_split_anchor`;
- `--from` outside the target window fails `foreign_split_anchor`;
- auto-index allocation is monotonic: kill `/2` (with `/1,/3`) → next omitted
  name is `/4`, not `/2`;
- joining a foreign-labelled pane (`other/foo/bar`) into `proj/marketing`, then
  `td rm window proj/marketing`: refuses `foreign_occupants` listing it; `--force`
  takes it and records it in `forced_foreign`; an *unlabelled* occupant is taken
  without `--force`;
- **cascade into a foreign container (the symmetric case):** `join-pane`
  `proj/marketing/seo` as the *sole* pane of foreign window `other/foo`, then
  `td rm session proj`: refuses `foreign_occupants` because killing `seo` would
  destroy `other/foo`; `--force` kills it and lists `other/foo` in
  `forced_foreign`; if instead `seo`'s drifted host is *unlabelled*, the host is
  taken without `--force`;
- a drifted descendant living in another session is killed by `td rm session`
  (label kill-set) and counted once, not double-killed (dedupe / leaves-up);
- `@tb_ns` filtering works in `tb list`.

Reuse the existing docker/tmux test harness pattern where practical.

## Open questions for review

All resolved — spec is implementation-ready:

1. ~~Pane auto-naming~~ — **Resolved:** initial pane `main`; omitted names
   auto-index `1,2,…` monotonically (no gap reuse). See Pane naming.
2. ~~`--cmd` on `add window`/`add session`~~ — **Resolved:** yes, priming the
   initial pane is supported on all three `add` verbs.
3. ~~`tb-core` dep mechanism~~ — **Resolved:** none — `td` is standalone (no
   `tb-core` link); `td`/`tb` cooperate only via the tmux-option convention,
   `tb` expected on PATH. See Architecture.

## As-built deviations (implementation)

Discovered during implementation; the design above is updated to match except where noted:

1. **`td` is standalone** — no `tb-core` dependency (see Architecture). Interop is the `@tb_name`/`@tb_ns` option convention only.
2. **Window label key is `@td_w`, sessions `@td`.** tmux user-option *inheritance* makes a window with no `@td` resolve its session's `@td` when read via `#{@td}` — so every window appeared to carry its session's label. Windows therefore use a distinct `@td_w` key (panes use `@tb_name`). Write/read keys are consistent in `tmux_topo.rs`/`snapshot.rs`.
3. **`add pane` clap surface**: `-h` (horizontal) collides with clap's auto `--help` short; the `pane` subcommand disables the auto help short and keeps a long `--help`, freeing `-h` for horizontal (mirrors tmux).
4. **Integration tests use an isolated live-tmux socket, not Docker.** The `tmux-bridge` Docker image (`tb-test-integration`) has no in-repo build recipe, so `td`'s e2e tests start a private server via a test-only `TD_TMUX_SOCKET` override (opt-in; no effect in production) and tear it down per test. This also caught deviation #2.

### Known follow-ups (not blocking; surfaced by final review)
- **Bare-shell panes are not `tb init`-sourced** (only `--cmd` priming is implemented). Spec §Spawn says a bare pane should source `tb init` for invisible exit-code capture; currently a user must source it manually before `tb run` works on such a pane.
- **`--plain` is accepted but unimplemented** (always emits JSON).
- `set_*_label` failures are swallowed (`.ok()`) — a tmux error between create and label would orphan the object; consider making fatal.
- Cosmetic: 3 `collapsible_if` clippy warnings (`rm.rs`, `tmux_topo.rs`); stale `// @td parsed` comment on `WindowNode.label`; unused `rename_session`.
- **A3's `tb` Docker integration test is unrun** (missing `tb-test-integration` image, a pre-existing `tmux-bridge` infra gap). `tb`'s `filter_by_ns` logic is unit-tested; the flag wiring is code-reviewed. Migrating `tb`'s harness to the same socket approach would close this.
