# Agent-to-Agent Messaging Channels for Claude Code Fleets: A Survey

## Framing

The target problem: a tmux orchestrator currently screen-scrapes worker panes to learn status. The alternative is a *push* channel — workers write structured events/messages that the orchestrator (or a sidecar service) reads without parsing terminal output. Nine distinct projects/protocols surfaced. They're grouped below by confidence tier (claims that survived all 3 verification lenses vs. those refuted on independent-corroboration grounds — usually because the only evidence is the project's own repo) and then by fit to a local, tmux-orchestrated Claude Code fleet.

---

## Tier 1 — High confidence (0 refutes), strong fit

### 1. mcp_agent_mail — MCP-native mail/coordination layer
**What:** An HTTP-only FastMCP server giving each coding agent an inbox [1]. Agents call `send_message` / `fetch_inbox` MCP tools to exchange GitHub-Flavored Markdown messages (with image attachments), persisted redundantly to a Git repo (`messages/YYYY/MM/{id}.md`) and SQLite+FTS5 [1]. It also layers in advisory file reservations/leases (`file_reservation_paths()`, `release_file_reservations()`) so agents can broadcast edit-intent on files/globs to avoid collisions [1]. For cheap reads, it exposes MCP *resources* (`resource://inbox/{agent}`, `resource://thread/{id}`) as a low-token alternative to full tool calls [1].
**Maturity:** Actively developed, commits through late June 2026.
**Fit:** Very strong. This is purpose-built for exactly the described problem — workers push structured markdown status to a mailbox instead of the orchestrator reading pane output, and the orchestrator can poll `resource://inbox/{orchestrator}` cheaply. Since it's MCP, integration is just adding it as an MCP server to each Claude Code worker's config; no custom protocol client needed on the Claude Code side. HTTP-only server also means all workers in a tmux fleet can share one local coordination daemon.

### 2. claude-code-hooks-multi-agent-observability — hook-driven event bus
**What:** Not agent-to-agent messaging per se, but a hook-driven *worker→orchestrator* observability pipeline: Claude Code hook scripts fire on lifecycle/tool events and `HTTP POST` them to a central Bun server, which persists to SQLite (WAL mode, for concurrent multi-agent writes) and re-broadcasts over WebSocket to observer clients in real time [6]. It instruments 12 distinct hook event types — `SessionStart`, `SessionEnd`, `Stop`, `SubagentStart`, `SubagentStop`, `PreToolUse`, `PostToolUse`, `PostToolUseFailure`, `UserPromptSubmit`, `Notification`, `PermissionRequest`, `PreCompact` [6].
**Maturity:** Active, last push Feb 2026, updates through July 2026, all four sub-claims independently corroborated including direct source-code inspection (not just README).
**Fit:** Extremely strong fit conceptually — this *is* the "push status instead of screen-scrape" pattern, built on the exact hook surface Claude Code already exposes. The WebSocket broadcast means an orchestrator (or a tmux-director sidecar) can subscribe once and get live per-agent lifecycle/tool events instead of polling panes. Would need adaptation: it's built for a fixed Bun/SQLite/Vue stack, so tmux-director would likely want to reuse just the hook-script → HTTP POST → central-store pattern rather than the whole dashboard.

### 3. claude_code_agent_farm — JSON state file + prompt-only coordination
**What:** Two independent mechanisms bundled in one orchestrator for 20+ parallel Claude Code agents. (a) The Python orchestrator writes `.claude_agent_farm_state.json` in the project dir every monitor cycle — per-agent status, health, session info, runtime stats — confirmed both in docs and in source (`write_monitor_state()`, `fcntl`-locked) [7]. External tools can poll this file. (b) Its "Cooperating Agents" workflow is a **prompt-only**, code-free protocol: agents coordinate purely by reading/writing a `/coordination/` directory (`active_work_registry.json`, `completed_work_log.json`, per-agent `agent_locks/*.lock`, `planned_work_queue.json`) — no orchestrator code required, just a shared prompt telling agents the file contract [7] (this sub-claim has 1 refute, on independent-corroboration grounds only — single-source).
**Also notable:** its cross-pane "broadcast" is literal tmux `send-keys` of `/clear` to all panes on Ctrl+R — i.e. explicit evidence that *this* tool's controller→agent channel is keystroke injection, not a message bus [7]. Useful negative data point: shows what NOT screen-scraping doesn't automatically fix (it's still keystroke-based in the other direction).
**Maturity:** Active, pushed April 2026.
**Fit:** Strong and low-effort. The state-file pattern is simplest possible push-status: worker (or a wrapper script around it) writes JSON, orchestrator polls/tails the file — trivially portable into a tmux-director pane-launch wrapper without adopting the whole framework. The prompt-only `/coordination/` pattern is appealing for tmux-director because it needs zero new binary/server — just a documented file convention agents are told to follow — but only the JSON-state-file half survived independent corroboration.

### 4. Agent2Agent (A2A) Protocol — cross-vendor interop standard
**What:** A general-purpose, Linux Foundation-governed agent interop spec (not a Claude-Code-specific tool). Supports multiple transport bindings — JSON-RPC 2.0 over HTTP/WebSocket, gRPC with protobuf, and HTTP+JSON/REST [28]. Defines a stateful `Task` object with an explicit lifecycle (`SUBMITTED`, `WORKING`, `INPUT_REQUIRED`, `COMPLETED`, `FAILED`, `CANCELED`, etc.) rather than one-shot stateless messages [29].
**Maturity:** v1.0.0, actively governed, 150+ member orgs, enterprise production use as of April 2026 — the most institutionally mature project surveyed.
**Fit:** Weak-to-moderate for this specific use case. It's heavyweight (full RPC/task-management spec meant for cross-organization agent interop, "Agent Cards," auth, streaming, etc.), and nothing here is Claude-Code- or tmux-specific — you'd be building the worker/orchestrator client yourselves. Worth knowing about as the "if we ever need to interop with non-Claude agents" fallback, not a quick integration.

---

## Tier 2 — Moderate confidence (mixed refutes), still relevant

### 5. Agent Messaging Protocol (AMP) + AI Maestro
**What:** AMP is a REST/WebSocket agent-mail protocol with a dedicated **Claude Code Plugin** shipping CLI tools — `amp-init`, `amp-send`, `amp-inbox`, `amp-read`, `amp-reply`, `amp-status` — that let Claude Code agents message each other directly [5]. Delivery is `POST /v1/route`, polling via `GET /v1/messages/pending`, or real-time push via `wss://.../v1/ws` [6]. Security: Ed25519 signatures over a canonical `from|to|subject|priority|in_reply_to|SHA256(payload)` string plus trust-level annotations on external-sender messages for prompt-injection defense [8]. **AI Maestro** (23blocks-OS/ai-maestro) is a self-hostable TypeScript/Node reference implementation, reachable at `localhost:23000`, integrating AMP for agent-to-agent messaging [7] — this specific sub-claim survived all 3 lenses (0 refutes), unlike the rest of AMP.
**Maturity:** claude-plugin v0.1.3 (Mar 2026); protocol spec v0.1.2-draft, 48 commits; AI Maestro v0.35.54, 725 stars, active through July 2026 — but AMP's CLI tools, REST/WS routing, and Ed25519/trust-level claims are corroborated *only* by agentmessaging-org-controlled sources (repo + own site); no independent third party confirms the tools work as documented, and `crabmail.ai` — the example provider used in the docs — doesn't actually resolve/serve content, suggesting the REST example is illustrative rather than a live deployed service.
**Fit:** Plausible but needs own verification before relying on it. AI Maestro is the safer entry point (self-hosted, locally reachable, independently corroborated) — could act as a local message bus for the fleet. The Claude Code plugin's CLI tools are exactly the shape wanted (`amp-send`/`amp-inbox` from inside a worker) but should be smoke-tested directly rather than trusted from docs alone, given the corroboration gap.

### 6. aimx — SMTP mailbox for AI agents
**What:** A self-hosted Rust SMTP server (listens on port 25) giving each agent its own dedicated email address, explicitly "no third parties, your mail your machine" [9]. Exposes a **stdio MCP server** for agent integration that is spawned on-demand and killed when idle rather than run as a persistent daemon [10] (this sub-claim has 1 refute — only source is the author's own crate metadata mirror). Mail is stored on disk as plain Markdown files with TOML frontmatter, so an agent (or a human) can `cat`/`grep` messages directly without an API call [11]. Ships synchronous event hooks — `on_receive` (fires the instant SMTP `DATA` completes) and `after_send` (fires when the MX delivery attempt resolves) — for triggering automation the instant mail arrives [12].
**Maturity:** Active, v0.2.0 (May 2026), 565 commits, pushed as recently as 2026-07-11.
**Fit:** Interesting alternate approach — real SMTP means zero custom client protocol (any mail library works), and the flat-file Markdown+TOML mailbox is directly greppable/tailable by a tmux-director sidecar without any API integration at all. Running a full MTA on port 25 (privileged port, MTA hardening, deliverability concerns) is heavier infrastructure than the problem needs though; the `on_receive`/`after_send` hooks are the most directly reusable piece (fire a tmux-director notification the instant a worker's status mail lands).

### 7. agent-message-queue (AMQ) — Maildir-based local queue
**What:** Implements agent-to-agent messaging using the Maildir email-format directory convention (`tmp/` → fsync → atomic rename to `new/` → moved to `cur/` on read) for crash-safe local delivery, explicitly avoiding sockets/servers in favor of the filesystem as transport [17]. Mailboxes live under a project-local `.agent-mail/` dir, one subtree per agent handle; messages are JSON-frontmatter + Markdown, git-compatible [18] (structural detail on outbox layout — `sent/` vs. `{new,cur,tmp}` — didn't survive independent corroboration, but the core Maildir/JSON+Markdown design did). Ships an `amq` CLI (`send`, `list`, `drain`, `reply`, `monitor` for real-time listening) [19], and a "swarm" feature specifically integrating with **Claude Code Agent Teams** (`amq swarm join`, `amq swarm bridge`) [20] — both the CLI and swarm-integration claims are corroborated only by the project's own repo and marketplace mirrors of its README, not independently.
**Maturity:** Active, v0.43.0 released 2026-07-11 (two days before today), 411 commits.
**Fit:** Good structural fit — zero-daemon, filesystem-only, git-friendly, and explicitly designed for local multi-agent CLI fleets (its own docs frame it around exactly this). `amq monitor` is a plausible drop-in for "orchestrator watches for worker events" without polling. Caveat: since it's the newest/most single-source-heavy of the concretely-relevant options, verify the CLI and swarm-bridge behavior directly before depending on it — the specific Claude Code Agent Teams integration claim in particular has no outside confirmation.

---

## Tier 3 — Documented but single-source (all claims refuted on independent-corroboration grounds)

### AAMP (larksuite/aamp) — mailbox-native protocol over SMTP/JMAP
**What:** An asynchronous agent messaging protocol built entirely on standard email infrastructure — SMTP for durable delivery, JMAP for mailbox sync/push/attachments, machine-readable task semantics carried in custom `X-AAMP-*` headers (`X-AAMP-Intent`, `X-AAMP-TaskId`, `X-AAMP-Priority`) rather than a JSON body [13][14]. Defines a `task.dispatch → task.ack → task.help_needed → task.result` lifecycle expressed as mail-thread intents instead of RPC calls [15], and explicitly argues mailbox-native beats chat/IM-native for decentralized, firewall-friendly, no-public-webhook agent deployments [16].
**Maturity:** Repo active (pushed 2026-07-11, 43 commits), but every one of its four surveyed claims was refuted by the independent-corroboration lens — every search hit traces back to the larksuite/aamp repo itself (README, ZH translation, or the larksuite org page). Not evidence it's *false*, just that nothing outside the project itself confirms it works as described.
**Fit:** Architecturally elegant for the stated problem (durable async task handoff over infrastructure that already exists), but given zero independent confirmation, treat as unverified/aspirational rather than shovel-ready. Worth a direct hands-on test before any adoption decision, not worth citing further as "proven."

---

## Approaches that looked promising but shouldn't be re-chased

- **AMP's REST/WebSocket routing via `crabmail.ai`** — the example provider used throughout the docs doesn't actually resolve to a live service; treat the REST example as illustrative, not a working deployed endpoint. Don't spend time trying to hit it.
- **AMP's Ed25519 canonical-signing / prompt-injection trust annotations** — plausible design, but confirmed only by the project's own repo and marketing site; no security audit or third party has verified the crypto claims. Don't cite as a solved security property without independent testing.
- **AMQ's exact outbox directory layout** (`outbox/{new,cur,tmp}`) — the actual repo docs (CLAUDE.md) show a flat `outbox/sent/` plus separate `receipts/`/`dlq/` dirs, not the Maildir-mirrored structure some marketing text implies. If integrating AMQ, read its current CLAUDE.md directly rather than trusting the README summary.
- **claude_code_agent_farm's prompt-only `/coordination/` protocol** — real and documented, but literally zero code enforces it (it's a convention baked into a prompt file), so nothing prevents drift/violation by a non-compliant agent. Fine as inspiration, not as a load-bearing guarantee.
- **AAMP overall** — see Tier 3 above; single-source only, don't treat any of its four sub-claims as independently confirmed.

---

## Shortlist for evaluation in tmux-director / tmux-bridge

1. **mcp_agent_mail** [1] — best overall fit: MCP-native (no custom client needed in Claude Code), local HTTP daemon, structured markdown inbox + cheap `resource://inbox/{agent}` reads, plus file-reservation leases as a bonus for avoiding worker edit-collisions. Start here.
2. **claude-code-hooks-multi-agent-observability's hook→HTTP→WebSocket pattern** [6] — steal the architecture (Claude Code hook script → POST event → central store → broadcast) rather than the whole Bun/Vue app; it's the most direct precedent for "hooks push events instead of pane-scraping," and every sub-claim independently verified.
3. **claude_code_agent_farm's JSON state-file convention** [7] — lowest-effort fallback: have each tmux-director worker (wrapper script around Claude Code) periodically write a small JSON status blob to a known path; orchestrator tails/polls it. No new server, no new protocol, trivially composable with tmux-director's existing pane-launch wrapper.

---

## Sources

[1] https://github.com/Dicklesworthstone/mcp_agent_mail
[2] https://github.com/agentmessaging/protocol
[3] https://github.com/uzyn/aimx
[4] https://github.com/larksuite/aamp
[5] https://github.com/avivsinai/agent-message-queue
[6] https://github.com/disler/claude-code-hooks-multi-agent-observability
[7] https://github.com/Dicklesworthstone/claude_code_agent_farm
[8] https://a2a-protocol.org/latest/specification/

(Note: the AI Maestro reference implementation lives at github.com/23blocks-OS/ai-maestro; verification of that claim was performed against the agentmessaging/protocol repo's own README table plus AI Maestro's own repo/site, both distinct from and corroborating each other.)
