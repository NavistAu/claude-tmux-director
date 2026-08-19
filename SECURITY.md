# Security Policy

## Reporting a vulnerability

Report privately via GitHub Security Advisories:
`https://github.com/navistau/claude-tmux-director/security/advisories/new`

Do not open a public issue for a suspected vulnerability.

## Supported versions

Only the latest release is supported. Please upgrade before reporting, if possible.

## In scope

- The `td` binary (session/window/pane creation, listing, and removal —
  including the cull planner that decides what a teardown destroys).
- The plugin hooks, in particular `plugin/hooks/ensure-binary.sh`'s
  binary-download path (checksum/version verification, where it fetches
  from, how it writes into `${CLAUDE_PLUGIN_DATA}`).
- Anything that could make `td rm` destroy tmux objects it should not —
  a foreign-occupant guard bypass, a cascade that reaches outside its
  scoped subtree, or a label-collision that misroutes a command.

## Out of scope

- Claude Code itself — report those to Anthropic, not here.
- `tmux` itself — report upstream to the tmux project.
- Vulnerabilities in dependencies — report upstream to the dependency's
  maintainers. A heads-up here is still welcome so this project can track
  and update, but the fix belongs upstream.
