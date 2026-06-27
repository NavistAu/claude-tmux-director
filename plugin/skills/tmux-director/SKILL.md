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

## Rules
1. **Reuse before create.** Prefer adding a window/pane to an existing session over spawning new sessions — easier to oversee.
2. **`td list <path>` before `td rm`** — it previews what the cull takes, including `foreign_*` casualties that will block without `--force`.
3. **`--force` only when you mean it** — it destroys objects belonging to other fleets that drifted into the blast radius.
4. **Path is the codeword.** After `td add pane proj/x/y`, drive it with `tb run proj/x/y "…"` — no `--ns` needed.

## How it composes with tb
A `td`-created pane is marked with `@tb_name` = its path and `@tb_ns` = the session segment, so `tb` resolves it by path directly. `td list`/`tb list --ns <session>` show one fleet; bare `tb list` stays clean for hand-driven work.
