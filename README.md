# tmux-director

`td` is a fleet-topology CLI for tmux: create, list, and tear down sessions, windows, and panes by stable human labels. It owns the structural layer so that `claude-tmux-bridge` (`tb`) can focus on driving individual panes. Together they cover the full lifecycle — `td` builds the terminal real estate; `tb` sends commands into it.

## Docs

- **Design spec:** [`docs/superpowers/specs/2026-06-26-tmux-director-design.md`](docs/superpowers/specs/2026-06-26-tmux-director-design.md)
- **Implementation plan:** [`docs/superpowers/plans/2026-06-27-tmux-director-implementation.md`](docs/superpowers/plans/2026-06-27-tmux-director-implementation.md)
- **Claude skill:** [`plugin/skills/tmux-director/SKILL.md`](plugin/skills/tmux-director/SKILL.md)
