# tmux-director Landscape Report — Full Field (45 tools)
*Prepared 2026-07-13. Extends the prior 8-tool depth survey (Claude Code Agent Teams, tmux-agent-sidebar, agent-deck, Herdr, workmux, dmux, maw, claude-tmux-orchestration) to the full breadth of profiled tools.*

---

## 1. Full Landscape Table

Grouped by category. All entries are `primary-source-verified` **except claude-swarm, marked WEAK below** (successor repo could not be confirmed; original repo 404s). One additional entry, AgentsRoom, carries a softer caveat noted inline (no confirmed canonical GitHub repo for the core app) despite its confidence field reading verified.

### tmux-native (16)

| Tool | Spawn | Status mechanism | Observability | Maturity |
|---|---|---|---|---|
| **dmux** | `n` key → git worktree/branch + new tmux pane, multi-agent fan-out | Human pane-polling; macOS notifications on settle; lifecycle hooks | Direct pane attach, file browser, merge/PR pane menu | ~1.7k★, v5.10.0, MIT, active |
| **workmux** | `workmux add <task> -a <agent>` → worktree + tmux window/session per `.workmux.yaml` layout | Hooks update tmux **window-name icons**; state files under `~/.local/state/workmux/agents/` | Full TUI dashboard + always-on sidebar; `list` snapshot | ~1.9k★, MIT, active |
| **herdr** | `herdr workspace create` / `pane run`; agents can self-spawn via socket API | Built-in agent-state classifier (blocked/working/done/idle) from PTY output; JSON socket API; blocking `herdr wait agent-status` | Mouse-first TUI, clickable panes, SSH/phone reattach | ~15.8k★, v0.7.3, dual AGPL/commercial, JetBrains/Docker/Vercel adoption claimed |
| **agent-deck** | TUI/CLI/web `add`, dedicated tmux socket, worktree/Docker isolation | "Smart polling" infers Running/Waiting/Idle/Error; status-bar injection | TUI + cost dashboard; **Conductor** meta-sessions escalate via Telegram/Slack | ~484★, MIT, v1.9.73, active, Discord community |
| **tmux-agent-sidebar** | Sidebar keybind → worktree + agent pane; one-keystroke teardown | Per-agent **hooks** (Claude Code plugin, Codex snippet, OpenCode JS plugin) — not polling | Toggleable sidebar (prompts/tools/wait reasons/subagent tree), desktop notifications | ~325★/45 forks, v0.13.0, MIT, active |
| **maw** | `maw install` reads YAML → worktree+branch per agent; `maw start profileN` | None structured — pure visual (tmux panes) + git diff via `maw sync` | 6 preset pane layouts, `zoom`/`warp`/`hey`/`send` | 11★, PoC, v0.5.1 |
| **claude-tmux-orchestration** | `spawn-worker.sh` → new tmux window, paste-buffer prompt injection | Pure JSON file polling (`w1.json`), `escalation.json` inbox, `heartbeat.sh` adaptive 30/120/300s + ANSI-stripped pane-idle detection | Attach to shared session, tail logs, `.stop` file shutdown | ~36★, 9 commits, "not for production" warning |
| **Claude Code Agent Teams** | Natural-language lead request; tmux/iTerm2 panes optional backend, or in-process agent panel | Shared task list (file-locked), mailbox/idle push notices, team config JSON (session+pane IDs), optional hooks | Agent panel (arrow-key select, Enter transcript), split panes if tmux/iTerm2 | Experimental, env-flag gated, built into commercial Claude Code |
| **claude-squad** | `n`/`N` in TUI → worktree/branch + new tmux **session** | tmux session state read for running/paused/needs-attention + git diff | Menu TUI, direct session attach, diff/commit/push in-app | ~8.1k★, v1.0.19, AGPL-3.0, active |
| **Tmux-Orchestrator** | Manual/scripted new tmux window per role (Orchestrator/PM/Engineer) | None structured — raw pane reads + `send-claude-message.sh`; cron-like self re-prompt | Attach and read panes directly | ~1.8k★, MIT, ~10 commits, lightly maintained, forked |
| **claude_code_agent_farm** | Python driver creates one tmux session, N panes, one `claude` per pane | Hybrid: pane-title/dashboard scraping + JSON state file (`.claude_agent_farm_state.json`) | Direct attach, `view_agents.sh`, broadcast keystrokes to all panes | ~853★, MIT+usage rider, 48 commits, single-maintainer |
| **Agent of Empires (aoe)** | TUI/web dashboard → dedicated tmux session, optional worktree + Docker/Podman/Apple Containers | "Agent-aware status detection" (mechanism unspecified), ACP plan panels | TUI or PWA web dashboard, Tailscale/Cloudflare remote+mobile access | ~2.8k★, v1.12.1, MIT, Mozilla.ai acknowledgment, very active |
| **amux** | TUI → dedicated tmux **session** per workspace (usually a worktree) | tmux PTY passthrough + JSON metadata sidecar (`workspace.json`); PTY byte-trace debug mode | TUI list, diff view, direct terminal attach | ~136★, v0.0.19, MIT, tmux ≥3.2 required |
| **cc-fleet** | JS workflow graphs / tmux-pane "teammate" Agent Teams / one-shot subagents (`ccf run`) | Mixed: pane presence for teammates, internal inbox/messaging, event-driven `ccf workflow wait` | TUI board (workflow trees, inbox, spend), attachable tmux panes, pause/resume | 189★, v0.3.2 (released **today**), Go, Apache-2.0, active |
| **Gas Town** | `gt sling <bead>` → Polecat worker agents from git-backed Beads ledger/Hooks (category tag says tmux-native but description shows no tmux mechanism — **treat as non-tmux**, flagging the label inconsistency) | Three-tier watchdog: Witness (per-rig) → Deacon (cross-rig patrol) → escalate to Mayor/Overseer; Bors-style Refinery merge queue | `gt feed` terminal dashboard, web dashboard, `gt convoy` CLI | ~17k★, MIT, Go, v1.2.1 (unverified), very active (Steve Yegge) |
| **Multiclaude** | `multiclaude worker create` → tmux pane/window + worktree; custom agent-class Markdown prompts | Supervisor daemon polls agent/workspace health; merge-queue/PR-shepherd/reviewer agents gate via CI/PR state | Direct attach to shared `mc-repo` tmux session; on-query supervisor status | ~557★, MIT, Go, active, 20 open issues |

### desktop-app (12)

| Tool | Spawn | Status mechanism | Observability | Maturity |
|---|---|---|---|---|
| **Crystal (Stravu)** | Electron → `git worktree add` + Claude Code SDK via node-pty | SQLite-persisted session state, streamed via Electron IPC | XTerm.js panes (50k scrollback), per-session diff view | ~3.1k★, deprecated Feb 2026, superseded by paid **Nimbalyst** |
| **Conductor** | "New Workspace" → worktree + agent CLI in embedded terminal | Per-workspace terminal + diff view, no separate protocol | Native Mac GUI, terminal + diff per workspace | v0.74.0, free core, enterprise tier exists |
| **Vibe Kanban** | Kanban card move → worktree/branch + agent child process + dev server | Rust backend, SQLite + WebSockets, per-task diff | Web dashboard, live diff w/ inline comments, built-in browser preview | ~27.3k★, Apache-2.0, parent co. Bloop shut down 2026-04-10, now community OSS |
| **Claude Command Center (CCC)** | Headless CLI invocation (`claude -p`, engine-specific headless modes) | Ingests `~/.claude/projects/*.jsonl` + hook system (`post-tool-use.py`/`stop.py`) → sidecar JSON | Kanban board, split-view transcripts, jump-to-TTY, Claude Desktop deep links | v5.6.0, 93★, MIT, single maintainer, active |
| **parallel-code** | Electron → branch+worktree+symlinked node_modules, agent CLI as per-task terminal | `.claude/steps.json` progress file, PR CI watcher (poll vs. hooks unspecified) | Tiled dashboard, diff viewer, notes/Q&A panel, CI notifications | 836★, MIT, TypeScript, active |
| **ChatML** | Tauri/Rust+Next.js → worktree/branch + Claude Agent SDK Node process | WebSocket push, SQLite persistence, live CI/merge-conflict polling | GUI streaming text/tool calls, diff review, git-stash checkpoints | 46★, GPL-3.0, macOS-only, early-stage |
| **Sculptor (Imbue)** | Desktop UI → container (Docker/remote) + worktree per agent | App-managed session state; GitHub PR integration | GUI chat/session view, integrated terminal, "Pairing Mode" live local sync | 197★, MIT, v0.42.0, "research preview", Imbue-backed ($232M raise) |
| **Mux (Coder)** | Desktop/browser → workspace (local/worktree/SSH), custom agent loop (not 3rd-party CLIs) | Unspecified — sidebar status + central git-divergence view | Sidebar status list, git-divergence view, cost/token tab, mobile/server mode | ~1.9k★, v0.28.0, AGPL-3.0, Coder Technologies (commercial) |
| **JetBrains Air** | Desktop app task creation → Docker container or worktree per backend agent | App-level task list, mechanism undisclosed | Task list UI, mid-run injection, language-aware diff review | Commercial, preview stage, bundled w/ JetBrains AI Pro/Ultimate |
| **Augment Intent** | Coordinator drafts spec → human approval → parallel worktree-isolated implementor agents | Shared "living spec" document as coordination artifact | Unified workspace UI (chat, terminals, diffs, browser, git) | Public beta, macOS-only, commercial (Augment Code credits) |
| **AgentsRoom** | Manual "New Agent" → real PTY per role, git worktree default | Direct PTY/output parsing in Electron app, E2EE relay to mobile | Grid of live-terminal agent cards, mobile monitoring/intervention | *No confirmed canonical repo — treat maturity claims cautiously* |
| **Claude Code by Agents (Agentrooms)** | `agent-connector` npm daemon registers agent w/ workspace backplane; app discovers, routes via @mention | HTTP polling (adaptive: 1.5–3s active, 5–15s idle) against workspace event stream | Single threaded iMessage-style room, @mention addressing | ~888★, MIT, Swift, v0.2.6 |

### framework (5)

| Tool | Spawn | Status mechanism | Observability | Maturity |
|---|---|---|---|---|
| **claude-swarm** *(WEAK confidence — successor repo unresolved)* | YAML-declared instances → separate `claude` CLI processes per node, MCP-delegated tree | MCP tool calls + file state (`~/.claude-swarm/sessions/.../state/*.json`) + JSONL logs | `claude-swarm ps`/`show`/`watch` CLI, resumable via session ID | RubyGem v1.0.11, MIT, origin repo 404s |
| **ccswarm** | Provider CLI subprocess per pipeline stage (plan→review→implement→PR), YAML flows | NDJSON event recorder, per-run audit trail (replayable/diffable) | `ccswarm tail`, `run view/diff`, `cost`, y/n gates only — no TUI | 146★, MIT, Rust, active |
| **myclaude** | `codeagent-wrapper` synchronously calls backend CLI (Codex/Gemini/OpenCode/Claude) from within Claude Code | File/artifact state under `.claude/specs/`, config JSON | Single Claude Code transcript, phase approval checkpoints | ~2.7k★, AGPL-3.0, v6.8.2, active |
| **claude-code-workflow-orchestration** | Plan-mode wave decomposition → isolated subagents (default) or experimental tmux "Agent Teams" (`TeamCreate`) | Tasks API + SubagentStop/PostToolUse hooks | Dependency-graph images, optional statusline, tmux attach in team mode | 75★, MIT, active |
| **K-LEAN** | In-process smolagents specialist calls via slash commands | Statusline polls local LiteLLM proxy + knowledge DB | Statusline + `/kln:status`, no dashboard | 34★, Apache-2.0, v1.0.0b11 beta |

### cloud-service (5)

| Tool | Spawn | Status mechanism | Observability | Maturity |
|---|---|---|---|---|
| **Omnara** | `omnara`/`omnara --agent codex`/headless/serve; wraps agent CLIs, not tmux | Custom MCP server + Python SDK + REST API | Web dashboard, iOS/Android/Apple Watch, push notifications, two-way voice | Commercial (YC S25), OSS core archived Feb 2026, migrating to voice-first platform |
| **claude-fleet** | `cfleet spawn` bootstraps VM/container worker relay, outbound WebSocket to hub | Worker→server WebSocket push, `state.json` | CLI, 3-panel TUI, web dashboard, `attach`/`ask`/`interrupt` | ~5★, MIT, no tagged release, early |
| **The Box** | Web prompt+repo submission → Docker container worker (Redis+RabbitMQ backend) | Push/queue signaling; async notification only | Browser push / Telegram on completion — no live streaming | Solo dev, free beta, not open source |
| **Terragon** | Web/terminal/phone task dispatch → isolated Docker sandbox per task | Real-time container→dashboard streaming (Node/Postgres/Redis) | Web dashboard, browser notifications, `terry` CLI local takeover | Shut down as SaaS 2026-02-09; OSS snapshot ~247★, Apache-2.0, frozen |
| **Warp Oz** | `/orchestrate` slash command, human-approved fan-out, Warp Agent-only parent | Event-driven (not polling) — lifecycle events on message bus | Orchestration pill bar, sub-agent tabs, session-share links, admin "single pane of glass" | Commercial (Warp), no public version/stars |

### worktree-parallelizer (2)

| Tool | Spawn | Status mechanism | Observability | Maturity |
|---|---|---|---|---|
| **uzi** | `uzi prompt`/`start` → worktree + dedicated tmux session + dev-server port | `uzi ls`/`ls -w` polls tmux session state + git diff size | List/watch mode, direct tmux attach, per-agent dev-server URL | ~579★, MIT, Go, v0.0.2, small |
| **Parallel Worktrees** | `spawn-parallel.sh` (interactive, human-run per worktree) or background Task-tool spawn into pre-made worktrees | Convention-based: agent writes `RESULTS.md` + `.agent-status/<task>.json` — no protocol | `sync-worktrees.sh --status/--interactive/--merge`, or N raw terminals | Niche Claude Code skill, no star/version data found |

### web-dashboard (1)

| Tool | Spawn | Status mechanism | Observability | Maturity |
|---|---|---|---|---|
| **FleetQ (agent-fleet-o)** | DAG workflow nodes invoke LLM/agent backends via platform execution engine | WebSockets (live Cytoscape.js graph), 20-state pipeline, OpenTelemetry/Jaeger, audit trail | Web dashboard, KPI/approval inbox w/ SLA escalation | v1.27.0, ~40★, AGPLv3, open-core + FleetQ Cloud |

### other (4)

| Tool | Spawn | Status mechanism | Observability | Maturity |
|---|---|---|---|---|
| **fleet (oguzhnatly)** | n/a — observer/dispatcher only, connects to independently-deployed agent gateways | Pluggable adapters (HTTP/Docker/process/OpenClaw), delta-tracked `sitrep` | CLI only: `task`/`steer`/`watch`/`log`/`kill` | 13★, MIT, small/early |
| **AgentBox** | CLI/provider SDK → one VM/container per agent (local Docker or cloud) | Per-box control daemon, `status`/`top`/`logs` polling | `attach`/`shell`/`screen` (VNC)/`code` (VS Code), fleet dashboard | 249★, MIT, TypeScript, active, single maintainer |
| **awesome-agent-orchestrators** | n/a — curated list, not a runtime | n/a | n/a — browse README | 1,000★, community-maintained index |
| **awesome-cli-coding-agents** | n/a — curated list, not a runtime | n/a | n/a — browse README | 794★, community-maintained index |

---

## 2. What Changes From the Prior 8-Tool Survey

**New direct competitors.** The prior survey named dmux and workmux as the only direct competitors. With the full field visible, the direct-competitor set is materially larger — every tmux-native entry that spawns one agent per tmux **session** (claude-squad, amux, uzi, Agent of Empires) or one agent per tmux **pane/window in a shared session** (Multiclaude, cc-fleet's Agent Teams lane, claude_code_agent_farm, Tmux-Orchestrator, maw) competes on the same "tmux as the fleet substrate" ground. None of them, however, implement a **label-addressed multi-level session→window→pane hierarchy** — every single one is flat at either session-per-agent or pane-per-agent granularity within one session. This is the strongest confirmation yet of td's core differentiator: it's the only tool in 45 that treats the full tmux object tree (session/window/pane) as a labeled, CRUD-able topology rather than picking one fixed granularity.

**Coordinated teardown** — still a real gap in the field. workmux and tmux-agent-sidebar remain the only tools with an explicit one-action teardown (window+worktree+branch). Nothing new in the broader field beats or matches td's label-scoped subtree teardown.

**Worker-to-orchestrator status protocol** — meaningfully advanced by two new finds. Gas Town's three-tier **Witness → Deacon → Mayor/Overseer** watchdog/escalation hierarchy is the richest escalation design in the entire field, well beyond agent-deck's Conductor. Multiclaude's supervisor + merge-queue + PR-shepherd + reviewer role split is the closest tmux-native analog to a structured status/coordination API layered on real panes. Neither replaces Herdr's socket API + `wait` primitive as the cleanest protocol-level reference, but both are now essential comparison points.

**Revised table stakes.**
- *Worktree isolation*: even more clearly universal now (~30+ of 45 tools) — confirmed as pure baseline, not differentiation.
- *Cross-session visibility*: baseline, confirmed.
- *Status without modifying agents*: **weaker than assumed** — many tools (tmux-agent-sidebar, Claude Code Agent Teams, CCC, cc-fleet) actually rely on hooks or plugin injection into the agent itself. Pane-content/session-state polling (td's presumed approach) is actually the minority-but-cleanest path, not a universal given.
- *Programmatic API*: still genuinely rare — confined to Herdr, cc-fleet, claude-fleet, fleet(oguzhnatly), Warp Oz. Remains a real differentiator opportunity, not table stakes.
- *Escalation-to-human*: raised bar — Gas Town's tiered watchdog is now the reference, not agent-deck's Conductor alone.
- *Adaptive polling*: confirmed as a recurring, expected pattern (primeline's 30/120/300s heartbeat, now joined by Agentrooms' 1.5-3s/5-15s HTTP polling) — implement it well, but it's not novel.

**New table stake the prior survey missed**: near-universal **multi-CLI-backend support** (Claude Code + Codex + Gemini + others) across almost every 2026-era tool. td is backend-agnostic by construction (drives arbitrary panes), so this isn't a gap, but it's now clearly an ecosystem expectation worth stating explicitly as a td strength rather than leaving implicit.

**Shortlist additions**: Gas Town's Witness/Deacon escalation model, Multiclaude's supervisor/merge-queue role split, and cc-fleet's tmux-pane teammate lane with inbox+`wait` (shipped a release literally today) all belong alongside the prior shortlist of Herdr's socket API, workmux's window-name status, and agent-deck's Conductor/Watcher.

---

## 3. Patterns Across the Field

**Status-mechanism distribution.** Pane/terminal-output scraping or polling remains the dominant approach even in mid-2026 (dmux, maw, claude_code_agent_farm hybrid, Tmux-Orchestrator, aoe's unspecified detector, claude-squad, uzi). File/JSON sidecar state is the second-most-common pattern (workmux, amux, Parallel Worktrees, primeline, CCC, Uzi's diff tracking). Hook-driven structured status (tmux-agent-sidebar, Claude Code Agent Teams, CCC, cc-fleet) is a smaller but growing cluster. True push/event-driven status (Herdr's socket API, claude-fleet's WebSocket, Warp Oz's event bus, ChatML's WebSocket, ccswarm's NDJSON audit stream) is still confined to a minority of funded desktop/cloud products plus a couple of OSS projects with real hook plumbing — polling-of-some-form is still the field's default, not the exception.

**tmux vs. web vs. desktop split.** 16/45 (~36%) are tmux-native; adding the 2 worktree-parallelizers that also spawn tmux sessions under the hood brings the terminal-native cluster to ~18/45 (~40%) — still the largest single cluster, and where td sits. Desktop GUI apps are now a comparably sized, distinctly better-funded second cluster at 12/45 (~27%) — JetBrains, Augment, Coder (Mux), Imbue (Sculptor), and Stravu (Crystal) all represent serious commercial investment in the GUI-first alternative to tmux/terminal-native orchestration. Frameworks (5), cloud services (5), web-dashboard (1), and miscellaneous/index tools (4) round out the rest.

**Commercial vs. OSS.** The large majority remain MIT/Apache/AGPL community or single-maintainer OSS projects. A distinct, growing commercial/funded tier exists in parallel: Herdr (dual license, enterprise adoption claims), Omnara (YC-backed), Conductor, Sculptor (Imbue, $232M raise), Mux (Coder Technologies), JetBrains Air, Augment Intent, Warp Oz, The Box, and FleetQ Cloud. Notably, **three commercial orchestrators failed or pivoted within roughly the same year**: Terragon shut down as a paid service (Feb 2026) and released a frozen OSS snapshot; Crystal was deprecated in favor of a paid successor (Nimbalyst); Vibe Kanban's parent company Bloop shut down (Apr 2026), leaving the project as community-maintained OSS. This is a real signal that hosted/cloud coding-agent-fleet orchestration is commercially difficult even as the terminal-native and desktop-native tiers keep growing.

**Escalating role hierarchies.** A recurring pattern as fleets scale past a handful of agents: Gas Town's Mayor/Witness/Deacon/Overseer, Multiclaude's supervisor/merge-queue/PR-shepherd/reviewer, agent-deck's Conductor/Watcher, and Claude Code Agent Teams' lead/teammate model. None of this needs to live inside td itself, but it's a strong signal that whatever sits *above* td (consuming its label/topology primitives) will likely want a watchdog/escalation layer.

**Worktree-per-agent isolation is fully commoditized** — confirmed present in roughly two-thirds of all 45 tools across every category. This closes the door on it ever being a td differentiator; it's pure baseline expectation industry-wide.

---

## 4. Top 5 Tools Worth Hands-On Evaluation for td

1. **Multiclaude** — the closest architectural peer in the entire field: real tmux panes/windows per agent, worktree isolation, and a supervisor/merge-queue role split running on top of raw tmux — the best available reference for what a coordination layer built *on top of* td's primitives could look like, and the sharpest real-world contrast for td's label-hierarchy vs. flat-shared-session tradeoff.
2. **Herdr** — the field's most mature status-protocol reference (JSON socket API + blocking `wait agent-status` primitive); still the best template for what a real programmatic status API for td would need to expose, even though it abandons real tmux to get there.
3. **Gas Town** — the richest escalation/watchdog design in the survey (Witness → Deacon → Mayor/Overseer); worth studying even though it's not tmux-based, because none of the tmux-native tools have anything close to this sophistication for detecting and escalating stuck agents.
4. **cc-fleet** — released a version today; its tmux-pane "teammate" lane with inbox messaging and an event-driven `wait` is the freshest and most actively evolving tmux-native prior art for exactly td's niche, useful as a bellwether for where this space is trending in real time.
5. **amux** — the cleanest example of the field's "modal" competitor design (one tmux session per agent + JSON metadata sidecar, no session/window/pane hierarchy); worth running hands-on specifically to characterize, concretely, where td's label-addressed multi-level topology wins over the simpler one-session-per-agent pattern the rest of the field converges on.
