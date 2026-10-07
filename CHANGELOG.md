# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

Any change to what `td rm` will destroy (the cull planner, the foreign/unmanaged
classification, the cascade guard) is called out here regardless of size — those
are the changes most likely to silently change what a teardown takes with it.

## [Unreleased]

## [0.1.2] - 2026-10-07

### Fixed

- The plugin is now named `tmux-director` (it was `claude-tmux-director`). Claude Code reserves the
  `claude-` prefix for its own plugins and refuses it in a third party's
  manifest. Existing installs: uninstall `claude-tmux-director@navistau`, then install
  `tmux-director@navistau`.

## [0.1.1] - 2026-08-26

### Fixed

- `ensure-binary.sh` now symlinks the installed `td` into `~/.local/bin` so the
  bare `td` the skill invokes actually resolves. The installer runs with
  `NO_MODIFY_PATH`, so the binary lands in `$CLAUDE_PLUGIN_DATA/bin` — off PATH
  — and was reachable only by full path. Best-effort and assumes `~/.local/bin`
  is on PATH; a failure never fails session start.

## [0.1.0] - 2026-08-19

First public release.

### Added

- `td add session|window|pane <path>`: create tmux objects addressed by a
  stable, hierarchical label (`session/window/pane`), with priming, split
  anchoring, and monotonic auto-indexing for unnamed panes.
- `td list [<path>]`: label-tree view showing drift, foreign/unmanaged tmux
  objects, and a scoped filter to preview a subtree.
- `td rm session|window|pane <path> [--force]`: snapshot-then-plan teardown —
  computes the full cull/casualty set before killing anything, guards against
  destroying foreign (non-`td`-managed) objects unless `--force` is given, and
  kills leaves-up so partially-torn-down state never orphans a parent.
- Label-hierarchy addressing (`@td`/`@tb_name`/`@tb_ns` tmux options) that
  composes with `claude-tmux-bridge` (`tb`): a `td`-created pane's path is
  directly usable as its `tb` codeword, no `--ns` needed.
- JSON output mode and a typed error contract across all three subcommands.
- `ensure-binary.sh`: installs `td` from each release's own checksum-verified
  installer script, floating to the highest available patch of `plugin.json`'s
  major.minor (`git ls-remote --tags`, checked at most once/day) rather than
  pinning the exact version, with an optional `gh attestation verify` tier.
- Integration suite that drives a real `td` binary against a private tmux
  server on an isolated socket (`TD_TMUX_SOCKET`), alongside a unit suite
  covering the cull planner, path model, and split-anchor selection as pure
  functions.
