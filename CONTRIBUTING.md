# Contributing

Outside contributions are welcome. This document covers the branch model, how to build and test locally, the documentation style this repo uses, and what bar a new configuration flag needs to clear.

## Branch model

- Feature branches (`feat/…`, `fix/…`, `docs/…`) start from `develop` and target `develop` in their pull request.
- `develop` → `main` is the only path to `main`.
- Every push to `main` is a release: CI builds and publishes the `td` binary, and `plugin/.claude-plugin/plugin.json`'s version is what ships. Don't open a PR directly against `main`.

If you don't have push access, fork the repo, branch from `develop` on your fork, and open your pull request back against this repo's `develop` branch.

If the `publish` job fails after it has already pushed the release tag, every subsequent push to `main` fails the `gate` job's tag-exists check by design — that check refuses to silently re-release a version. Recover by re-running the Release workflow via `workflow_dispatch` with `force: true`, which re-tags (force) and upserts the release rather than requiring a version bump.

## Build and test

The Rust workspace lives under `src/cli/`, not the repo root.

```sh
mise install               # pins rust 1.95, see mise.toml
cd src/cli
cargo build
cargo fmt --check
cargo clippy -- -D warnings
cargo test
```

`cargo test` runs both the unit suite (pure-function tests over the cull planner, path model, and split-anchor selection — no tmux required) and the integration suite (`tests/integration/`), which drives a real `td` binary against a private tmux server on an isolated socket (`TD_TMUX_SOCKET`). The integration suite needs `tmux` on `PATH` and takes under a minute.

CI runs the same three checks (`cargo fmt --check`, `cargo clippy -- -D warnings`, `cargo test`) on every PR, so running them locally first catches failures before CI does.

## Documentation style: two registers

The README deliberately mixes two different registers, and a PR that touches docs needs to preserve the split rather than "fixing" it toward one style:

- **Controlled, terse language** in the Terms, Requirements, Installation, and Troubleshooting sections. These are reference material — a flag's default, an error string's meaning, a step in an install sequence. Precision and scannability matter more than voice here.
- **Ordinary prose** everywhere else — the opening, "When to use it," "Design constraints." These sections explain motivation and trade-offs, which reads better as normal writing than as a table.

If your PR touches README.md, match the register of the section you're editing. Don't convert prose sections into tables, and don't loosen the terse sections into narrative.

## Adding configuration surface

New flags and options are not free — every one is a thing to document, test, and support indefinitely. Before adding one, have a concrete use case the existing surface can't already express. "Might be useful" or "matches what other tools do" isn't sufficient by itself. If you're not sure whether your use case clears this bar, open an issue describing it before writing the PR.

## CHANGELOG discipline

This project follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/). Add your entry to `CHANGELOG.md` as part of the same PR that makes the change — not deferred to release time. If your change affects what `td rm` will destroy (the cull planner, the foreign/unmanaged classification, the cascade guard), call that out explicitly in the entry regardless of how small it is; those are the changes most likely to silently change what a teardown takes with it.

## Code of conduct

This project follows the [Contributor Covenant](CODE_OF_CONDUCT.md). Reports go to `foss+conduct@navist.com.au`.
