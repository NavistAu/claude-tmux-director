# Multi-Agent Coding Fleet Orchestration: Landscape Survey (mid-2026)

## Overview

As of July 2026 the tooling for spawning, monitoring, and tearing down fleets of CLI coding agents (Claude Code, Codex, Gemini CLI, OpenCode, Aider, etc.) clusters into four families: **(A) platform-native orchestration** built into Claude Code itself, **(B) tmux-native fleet observers** that sit alongside agents without owning their lifecycle, **(C) git-worktree + tmux pairing tools** that couple workspace isolation to session spawning, and **(D) orchestration frameworks** that drive CLI agents as scripted/supervised workers. All eight projects surveyed below solve the same underlying problem tmux-director targets — give a human one place to see and steer N agent panes — but differ sharply in how status flows from worker back to a supervising process, which is the crux of any "orchestrator" design.

Every mechanism below is graded by corroboration strength (0/3 refutes = strongest, 1/3 = single-source or partially contradicted) and by how directly it maps onto a tmux-native, pane-addressed fleet controller like tmux-director.

---

## A. Platform-native: Claude Code Agent Teams

**What it is.** Claude Code's own experimental multi-agent mode, gated behind `CLAUDE_CODE_EXPERIMENTAL_AGENT_TEAMS`. A "lead" session spawns teammate sessions; display mode defaults to a single in-process terminal, with an `"auto"` setting that promotes to real split panes when already running inside tmux, or in iTerm2 via the `it2` CLI [1].

**Messaging/coordination mechanism.** Two distinct channels, both file-backed under `~/.claude/`:
- A **Mailbox** + `SendMessage` tool for direct teammate-to-teammate messages, delivered automatically to the recipient's context (no polling by the lead) [1].
- A separate shared **task list** at `~/.claude/tasks/{team-name}/`, claimed via file locking to prevent two teammates grabbing the same task (single-source only — docs-only corroboration, 1/3 refute) [1].

**Persistence/teardown.** Runtime state (session IDs, tmux pane IDs) lives in `~/.claude/teams/{team-name}/config.json`, named from `session-` + first 8 chars of the session ID. The team config directory is deleted when the session ends; the task list directory persists so resumed sessions keep their tasks (docs-only corroboration, 1/3 refute) [1].

**Human observation/intervention.** Split-pane tmux display is the built-in human-observation surface when `"auto"`/tmux mode is active — panes are real tmux panes the human can attach to and type into directly, not a read-only dashboard.

**Maturity/adoption.** Experimental and off by default; adoption signal is limited to the docs and one third-party bug report. Notable that Claude Code chose tmux (and iTerm2) as its own multi-pane substrate rather than building a custom multiplexer — validates the tmux-native approach at the platform level.

**Fit for tmux-director.** The pane-ID-in-JSON-config pattern is directly reusable: tmux-director could persist `session_name → pane_id → status` in a similar per-fleet JSON file, and adopt the "config dies with the session, task/status log persists" split for its own teardown semantics. The Mailbox's "automatic delivery, no lead polling" design is the target UX for worker→orchestrator status push, but Claude Code achieves it by writing into the *lead's own context window*, not into an external CLI — an orchestrator like tmux-director instead needs a filesystem or socket channel it can poll or subscribe to (see Herdr, below, for a closer analogue).

---

## B. tmux-native fleet observers

### tmux-agent-sidebar [2]
**What it is.** A single tmux sidebar pane that tracks every Claude Code, Codex, and OpenCode pane across *every* tmux session and window (not just the current one), toggled via `prefix+e` / `prefix+E` [2].

**Mechanism.** Written primarily in Rust (94.7% of codebase, confirmed via GitHub's own language stats — 0/3 refutes), distributed as a pre-built binary through TPM. It does not require modifying the agent's own config for basic pane tracking. For OpenCode specifically it additionally offers a local JS plugin bridge (`.opencode/plugins/tmux-agent-sidebar.js`, symlinked into the OpenCode plugin dir) for deeper status integration — this bridge mechanism is documented only by the project itself (1/3 refute, no independent corroboration) [2].

**Human observation.** Read-only sidebar pane; the human still attaches to individual agent panes to intervene — the sidebar is index, not control surface.

**Maturity.** Active: v0.13.0 (2026-06-18), commits through 2026-07-08, 325 stars, independently corroborated by its own docs site and a third-party tool directory.

**Fit.** This is the closest architectural sibling to tmux-director's own "topology" concept — a cross-session, cross-window pane inventory rendered as one pane. Its weakness (by design) is that it's observation-only; it doesn't spawn, coordinate, or tear down. tmux-director's status-push problem isn't solved by copying this, but its *detection* approach (pattern-matching pane content / process trees for agent identity across the whole tmux server, not just the current session) is a proven, no-agent-modification technique worth replicating for the "topology discovery" layer.

### agent-deck [3]
**What it is.** A terminal session manager with both a TUI and an optional web UI (`agent-deck web`), plus a higher-level **Conductor** concept: persistent agent sessions that monitor/orchestrate other sessions, auto-responding when confident and escalating to the human otherwise, fed by **Watchers** that listen for webhooks, GitHub events, push notifications, and Slack messages and route them to a conductor [3].

**Mechanism — status detection.** "Smart polling" of tmux pane content (not a push/event hook into the agent process) at short intervals (~2s, per an independent dev.to writeup by the same author) to classify Running/Waiting/Idle/Error (0/3 refutes — corroborated independently) [3].

**Mechanism — web/API.** `agent-deck web` exposes an HTTP + (claimed) WebSocket API on `127.0.0.1:8420` by default, optionally protected with a bearer token. One independent source describes the live-update transport as SSE rather than WebSocket, so treat the exact transport as unconfirmed (1/3 refute) while the listen-address/bearer-token facts are solid [3].

**Human observation/intervention.** TUI or web dashboard, with the Conductor/Watcher layer providing an *automated* escalation path (agent-to-human) beyond passive display — the most fully realized "auto-handle-or-escalate" loop found in this survey (0/3 refutes on the Conductor description itself) [3].

**Maturity.** Very active — v1.9.73 (2026-06-21), 2,632 commits, 344 releases.

**Fit.** agent-deck's polling-based status detection validates that pane-content polling (what tmux-director already does or would do) is an accepted, production-grade approach — no agent needs to be modified. The Conductor/Watcher pattern is the most directly transferable idea for tmux-director's roadmap: a supervising pane/process that ingests external events (CI webhooks, GitHub, Slack) and both auto-acts and escalates, decoupled from the raw pane-polling layer.

### Herdr [5]
**What it is.** A terminal multiplexer purpose-built for AI agents, exposing both a CLI and a JSON socket API (Unix domain socket / Windows named pipe, newline-delimited JSON, versioned protocol) covering workspaces, panes, output, waits, and commands — explicitly not TUI-only, so external programs/agents can drive it programmatically [5].

**Mechanism — inter-agent sync.** A genuine **blocking-wait primitive**: `herdr wait agent-status <pane-id> --status <state>` lets one agent (or an orchestrator script) block until a sibling agent identified by pane address reaches a given status (e.g., `done`) — this is wait/poll semantics, not pub-sub/message-passing (0/3 refutes, independently corroborated by Herdr's own docs site separate from the citing blog) [5].

**Agent integrations.** Confirmed integrations include Pi, Claude Code, Codex, Copilot CLI, Droid, Kimi, OpenCode, Hermes, Cursor, and Qoder CLI; the "Kiro" entry in the secondary source could not be independently corroborated against Herdr's own integrations list (1/3 refute on that one name) [5].

**Maturity.** Actively maintained, ~15.7k GitHub stars, 33 contributors, releases through July 2026 (v0.7.3, 2026-07-07) — by far the largest community of the non-platform-native tools surveyed.

**Fit — highest-value comparable.** Herdr's socket API is the single closest analogue to what a tmux-director "status push" channel needs: a small JSON-over-socket protocol addressed by pane ID, supporting both imperative commands (send input, capture output) and blocking waits on state transitions. `herdr wait agent-status` in particular is a directly portable primitive: tmux-director could expose `td wait <pane-path> --status <state>` backed by the same kind of pane-tagged status file/socket, letting one worker's teardown or handoff block on another's completion without a heavier message bus. Given adoption (15.7k stars) and an already-open protocol, evaluating direct compatibility or protocol borrowing is worthwhile before designing a bespoke one.

---

## C. git-worktree + tmux pairing (parallel session managers)

### workmux [4]
**What it is.** `workmux add` creates an isolated dev environment per branch/handle: a git worktree (default path `<project>__worktrees/<handle>`) paired 1:1 with a tmux window (default name `<window_prefix><handle>`), running configured file ops and `post_create` commands first (1/3 refute — self-corroborated only by the same author's repo/blog/docs) [4].

**Status mechanism.** Renames the tmux **window name itself** with status icons (🤖 working, 💬 waiting, ✅ done). This requires installing agent-specific hooks (e.g., Claude Code hooks via `workmux setup` or a `workmux-status` plugin editing `~/.claude/settings.json`) rather than parsing agent output directly — i.e., push-based, agent-cooperative status, not passive polling (0/3 refutes, independently corroborated by workmux's own docs site) [4].

**Human observation.** A TUI dashboard aggregates agent status **across all tmux sessions**, not just the current one (default scope; narrowable with `--session`), showing worktree names, diff stats, and live previews (0/3 refutes, independently corroborated by workmux's docs site) [4].

**Maturity.** Active — recent issues, CHANGELOG, dedicated docs site, last push 2026-07-12.

**Fit.** Two importable ideas for tmux-director: (1) encoding agent status directly into the tmux window/pane *name* is a zero-infrastructure status-push channel — visible in any tmux client (including `tmux list-windows`) without a separate dashboard process, at the cost of requiring per-agent hook installation; (2) worktree-path and window-name naming conventions tied 1:1 to a "handle" are a clean, minimal topology model directly comparable to tmux-director's pane-path concept.

### dmux [8]
**What it is.** Spawns each parallel coding agent (Claude Code, Codex, Cline CLI, Gemini CLI, etc.) in its own tmux pane via a goal-mode prompt: press `n`, type a prompt, pick one or more agents (or none, for a plain terminal) (0/3 refutes, independently corroborated by GitHub README and third-party blog coverage) [8].

**Isolation.** Every pane gets its own git worktree and branch, giving agents complete filesystem isolation from each other (0/3 refutes, independently corroborated) [8].

**Maturity.** Very active — v5.10.0 released 2026-07-09, four days before this report.

**Fit.** dmux is architecturally the nearest sibling to tmux-director among all surveyed tools — tmux-pane-per-agent plus worktree-per-pane, driven from a keybinding-based launcher. It is a direct competitor for the "spawn" half of tmux-director's scope, though nothing in the corroborated record indicates it does cross-session topology views, teardown orchestration, or status-push beyond pane presence — tmux-director's differentiation is in exactly those gaps (multi-session topology, coordinated teardown, worker→orchestrator status protocol).

### multi-agent-workflow-kit / maw [6]
**What it is.** A reusable toolkit combining git worktrees and tmux for multi-agent workflows. Each agent gets its own branch and worktree under a numbered `agents/` subdirectory (`agents/1`, `agents/2`, …), all supervised from one tmux session with multiple panes (0/3 and 1/3 refutes respectively — the "central session, multiple panes" framing is self-corroborated only) [6].

**Messaging mechanism — two tiers.**
- `maw hey <agent> <message>` — targeted delivery to one agent's tmux pane via `tmux send-keys`, confirmed by direct source inspection of `hey.sh` (0/3 refutes) [6].
- `maw send "<cmd>"` — broadcasts a command to *all* panes simultaneously (1/3 refute, self-sourced only) [6].

**Integration + sync.** Ships Claude Code slash commands (`/maw.sync`, `/maw.hey`) and a `maw sync` operation described as "context-aware"/"smart" git merge across agent worktrees, to reconcile state between parallel branches (1/3 refute) [6].

**Maturity — caution.** Explicitly self-labeled "proof of concept," 11 GitHub stars, 229 commits, but **last commit 2025-10-10** — over nine months stale as of this report despite otherwise-solid claim corroboration. Treat as an idea source, not a dependency.

**Fit.** The `hey`/`send` split (targeted single-pane send-keys vs. broadcast-to-all-panes) is a clean, minimal command model tmux-director likely already needs in some form; `maw sync`'s worktree-merge concept is relevant if tmux-director ever needs to reconcile parallel branches, but given the staleness, don't adopt its implementation — only the pattern.

---

## D. Orchestration frameworks driving CLI agents as workers

### claude-tmux-orchestration [7]
**What it is.** Spawns each worker as a separate Claude Code instance in its own tmux window (`tmux new-window`), then injects the task prompt via `tmux load-buffer` + `paste-buffer` rather than typed keystrokes — explicitly to preserve multiline prompt formatting (1/3 refute — both corroborating sources are the same vendor, PrimeLine) [7].

**Coordination.** Entirely filesystem-based, under an `_orchestrator/` directory: per-worker status JSON (`workers/w1.json`), per-worker escalation JSON (`inbox/w1/escalation.json`), results directories, and a JSONL audit log (`log.jsonl`) — explicitly "no custom servers or IPC" (1/3 refute, vendor-only corroboration, though internally consistent) [7].

**Monitoring loop.** A plain bash loop (not a socket, not an MCP server) polls the worker status files at an **adaptive interval**: 30s when a worker is stuck, 120s normal, 300s when idle — the strongest-corroborated claim in this project (0/3 refutes, independently corroborated by the vendor's own separate blog post) [7].

**Teardown.** A sentinel file, `_orchestrator/.stop`, created by the human or orchestrator, is polled by both the heartbeat and a rate-limit watchdog loop to trigger graceful shutdown of all workers (1/3 refute, self-sourced but confirmed against the actual shell scripts) [7].

**Maturity.** Live, MIT-licensed, but only ~3 months of history and single-vendor authorship; no independent adoption signal found.

**Fit — the most directly analogous "orchestration framework" to tmux-director's problem.** Its architecture (tmux window per worker, filesystem-only coordination, adaptive-interval polling, sentinel-file teardown) is essentially a bash-script prototype of what tmux-director aims to be as a proper CLI. The adaptive-polling-interval idea (back off polling frequency for idle workers, tighten it when a worker looks stuck) is a concrete, cheap optimization worth adopting regardless of transport (file, socket, or pane-name). The load-buffer+paste-buffer injection technique (vs. `send-keys`) is a real, verifiable tmux mechanism worth using for any multiline prompt injection tmux-director performs, independent of trusting the rest of the project.

### agent-deck's Conductor/Watcher layer [3]
Already covered under (B) — reiterated here because it is the closest thing in the survey to a true "orchestration framework" *on top of* a fleet manager rather than just a viewer: Watchers ingest external triggers (webhooks, GitHub, Slack, push notifications) and route them to Conductor sessions that auto-act or escalate. This is the layer above pane-status tracking that most of the other tools lack entirely.

---

## Where tmux-director fits, and what it competes with

tmux-director's likely direct competitors are **dmux** (spawn agent-per-pane + worktree-per-pane, actively shipping weekly) and **workmux** (worktree+window pairing with window-name status and a cross-session TUI dashboard) — both are mature, community-adopted, and already solve "spawn N agents into isolated tmux panes with worktrees." tmux-director's differentiation has to be in the parts none of them fully own: **multi-session fleet topology** (tmux-agent-sidebar is the only other tool that claims cross-session, cross-window visibility, and it's observation-only), **coordinated teardown** (only claude-tmux-orchestration and Claude Code's own team-config lifecycle address this, both weakly corroborated / experimental), and a **first-class worker→orchestrator status-push protocol** (Herdr's socket API + blocking-wait primitive is the strongest existing model; agent-deck's Conductor/Watcher layer is the strongest model for escalation-on-event).

**Table stakes the ecosystem now assumes, mid-2026:**
1. **git-worktree isolation per agent** — universal across dmux, workmux, maw, and implied by Agent Teams' persistence model. A fleet tool without automatic worktree pairing looks dated.
2. **Cross-session, not just cross-window, visibility** — tmux-agent-sidebar and workmux's dashboard both default to all-sessions scope; single-session tools read as incomplete.
3. **Status surfaced without modifying the agent binary** — pane-content polling (agent-deck, tmux-agent-sidebar) is an accepted baseline; hook-based push (workmux, Claude Code Agent Teams) is the higher tier but requires per-agent-CLI cooperation.
4. **A programmatic API, not just a TUI** — Herdr's CLI+socket, agent-deck's web/API mode. A pure-TUI tool is now considered the minimum, not sufficient.
5. **Escalation-to-human, not just observation** — agent-deck's Conductor/Watcher is the frontier here; most other tools stop at "show status."
6. **Adaptive/backoff polling** rather than fixed-interval — claude-tmux-orchestration's 30/120/300s scheme is a small but real efficiency signal worth matching.

---

## Approaches noted but not worth re-chasing further verification effort

These survived adversarial review but only via single-source (project's-own-docs-only) corroboration, and independent search turned up no second party — treat the *specific mechanism details* as plausible-but-unconfirmed rather than re-spending research budget trying to re-verify them:
- workmux's exact default worktree/window-naming paths (`<project>__worktrees/<handle>`) [4] — the *behavior category* (worktree+window pairing) is well corroborated elsewhere; only the exact path convention is single-sourced.
- agent-deck's WebSocket claim for `agent-deck web` — one independent source says the live-update transport is actually SSE, not WebSocket; the listen-address and bearer-token facts are solid, the transport detail is not [3].
- tmux-agent-sidebar's OpenCode plugin-bridge file path — real but documented only by the same author across repo and docs site [2].
- Claude Code Agent Teams' file-locking task-claim mechanism and the exact `config.json` schema/lifecycle — docs-only, no independent test or source-code confirmation found [1].
- Almost everything about claude-tmux-orchestration beyond the adaptive-polling-interval claim — single-vendor authorship (PrimeLine) for repo and blog alike, and the project itself shows no independent adoption; useful as a design sketch, not as evidence of a proven pattern.
- multi-agent-workflow-kit's `maw send` broadcast-to-all-panes and its "central session" framing — self-sourced only, and the project has been dormant since October 2025.

None of the surveyed claims were fully refuted (2/3 or 3/3); the above are simply the weakest-evidenced mechanism *details*, not disproven tools.

---

## Shortlist for evaluation in the tmux-director / tmux-bridge context

1. **Herdr's socket API + `wait agent-status` primitive [5]** — strongest-corroborated, most widely adopted (15.7k stars), and the closest existing precedent for a pane-addressed, blocking-wait status protocol; worth a direct compatibility/interop evaluation before designing tmux-director's own worker→orchestrator channel from scratch.
2. **workmux's window-name status encoding + cross-session TUI dashboard [4]** — a near-zero-infrastructure status-push mechanism (status lives in the tmux window name itself, queryable via plain tmux commands) paired with the only other tool besides tmux-agent-sidebar that defaults to all-sessions topology view; directly relevant to tmux-director's topology/status-surface design.
3. **agent-deck's Conductor/Watcher escalation model [3]** — the only mechanism in the survey that goes beyond "show status" to "auto-act or escalate on external events," which is the natural next layer above pane-status tracking that tmux-director doesn't yet have a story for.

---

## Sources

1. [Orchestrate teams of Claude Code sessions — Claude Code Docs](https://code.claude.com/docs/en/agent-teams)
2. [tmux-agent-sidebar (GitHub)](https://github.com/hiroppy/tmux-agent-sidebar)
3. [agent-deck: Terminal session manager for AI coding agents (GitHub)](https://github.com/asheshgoplani/agent-deck)
4. [workmux: git worktrees + tmux windows for zero-friction parallel dev (GitHub)](https://github.com/raine/workmux)
5. [Herdr 2026: Terminal Multiplexer for AI Agents](https://akmatori.com/blog/herdr-agent-multiplexer)
6. multi-agent-workflow-kit (GitHub) — no longer available; the repo has been removed or made private. Formerly at `https://github.com/laris-co/multi-agent-workflow-kit`.
7. [claude-tmux-orchestration (GitHub)](https://github.com/primeline-ai/claude-tmux-orchestration)
8. [dmux - Parallel agents with tmux and worktrees](https://dmux.ai/)
