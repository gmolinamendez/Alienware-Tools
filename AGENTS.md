# Alienware Tools: guide for coding agents

This fork replaces the old Win32 interface of Alien Tools with a native Rust + GPUI Kit app. The
original C++ tools stay in place, and the Rust app talks to the hardware through them.

`CLAUDE.md` and `GEMINI.md` only point here. Change this file, not those.

## Branches

- New work happens on **`dev`**. Branch from `origin/dev` and open pull requests with base `dev`.
- **`master`** holds the original C++ project and is the fork's main branch. Do not commit to it or
  target it unless the owner asks. If you are reading this on `master`, the Rust code and `docs/`
  are on `dev`.
- This is a fork, so `gh` may pick the upstream repository. Always pass
  `--repo gmolinamendez/Alienware-Tools`. Never open pull requests or issues upstream.
- Use the `gh` CLI for GitHub.

## Hardware safety (read this first)

This software can change fan speeds, CPU temperature limits, memory profiles and stored light
settings on a real computer.

- **Never run the vendor tools** (`alienfan-cli`, `alienrgb-cli`, `alienfan-gui`, `alienrgb-gui`) or
  `CliBackend` against real hardware without the owner's approval for that exact test. This
  includes commands that look read-only: some of them write. Read the C++ source instead.
- Tests, startup and CI use `MockBackend` or a scripted runner only.
- `--hardware` makes the app use `CliBackend`, so it needs the same approval. Do not run it, and do
  not add it to CI. Its options are tested through the parser only.
- The app starts read-only. Control is enabled per session by an explicit user action.
- TCC (CPU temperature limit), XMP and power-button lights need their own confirmation of the exact
  value. No automatic path may write them.
- Never leave the machine in manual fan mode with low fans. If returning to a normal power mode
  fails, set every fan to 100 and report it.
- A success message or exit code 0 from the vendor tools proves nothing. Read the value back, and
  say "unknown" when it cannot be read.
- The owner may have other fan or light tools running. Do not stop them.
- The settings file can be edited by a normal program while the app runs as administrator. Never
  change Windows or the hardware because of a saved value alone; it needs a click in the app
  during that session.

## Layout

| Path | Content |
|---|---|
| `crates/alien-core` | Pure types and rules: units, telemetry, fan curves, lighting. No I/O |
| `crates/alien-backend` | `ReadBackend`, `MockBackend`, `CliBackend`, and all guarded writes in `control/` |
| `crates/alien-store` | The settings and profiles file, and the protection of its folder |
| `src-gpui` | The app (`alien-gpui`): window, theme, `components/`, one file or folder per page in `pages/` |
| `src-gpui/src/service` | What pages share: readings, configuration, requests, the single running copy. Pages read it and send requests; they do not read hardware or files themselves |
| `docs/architecture/backend-contract.md` | What the C++ tools do, with source references |
| `docs/architecture/ui-design-system.md` | Look, layouts, user-facing text and safety behaviour of the app |
| `docs/architecture/power-modes.md` | BIOS power modes, G-Mode, the "Max" plan, and the power-mode test plan |
| `docs/architecture/ai-control.md` | Design for letting an AI agent change fans and power modes. Not built yet |
| `.github/workflows/ci.yml` | Checks for pull requests to `dev` |
| `alienfan-tools`, `alienrgb-cli`, `alienrgb-gui`, `AlienRGB-SDK`, `alien-LFX`, `alien-mon`, `Common`, `LightFX`, `RegHelperLib` | Original C++ code. **Read only**: CI fails if a pull request changes it |

Read the two architecture documents before changing the backend or the interface. If a document and
the C++ source disagree, the source wins; fix the document.

## Commands

`rust-toolchain.toml` pins the Rust version, because GPUI Kit does not build with older ones. Run
these before every pull request:

```
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
```

Run the app with test data, always with your own data folder:

```
cargo run -p alien-gpui -- --data-folder "$PWD/target/app-data"
```

**Agents always start the app with their own `--data-folder`, never without.** Without it the app
uses the owner's real settings, and only one copy can run on them. The path must be absolute and
have no `..` or link in it; the line above works in PowerShell and Git Bash from the top of your
worktree. Each folder has its own settings and its own single running copy. Run scripts with a
debug build: a release build that refuses its options waits in a message window.

`--hardware` uses the real computer through `alienfan-cli.exe` and `alienrgb-cli.exe` from the
app's own folder, or from `--tools <absolute path>`. It runs on the owner's real settings only.

Component gallery: `cargo run -p alien-gpui --example gallery`.

A build folder can reach about 13 GB per worktree. Remove worktrees after their branch is merged.

## Code rules

- No `unwrap()`, `expect()` or `unsafe`; the workspace lints deny them. Use typed errors
  (`thiserror`).
- Backend calls block. In the app, call them from `cx.background_spawn`, never on the UI thread.
- All hardware writes go through `CoolingControl` and the other guarded types. Do not add a second
  way to write, and do not start a vendor process anywhere else.
- Colours, sizes and text styles come from `theme.rs`. No literal values in pages or components.
  A size used by one page only may be a named constant in that page.
- Show a missing value as "--", never as 0. Write "°C" and "old → new" in the interface.
- Keep files under about 300 lines and functions under about 40. Match the code around you.
- Ask before adding a dependency. State its license and why it is needed.
- Argus (`Ray-lea/Argus`) is a visual reference only. It is AGPL-3.0 and this project is MIT: do not
  copy its code or assets.

## Tests

- One clear test per rule. For a safety rule, remove the rule for a moment and check that a test
  fails.
- Interface changes need screenshots at 1280x720 and 1920x1080 with test data, and must cover
  loading, empty, error, no-device and not-administrator states.
- Performance targets: under 80 MB private working set and under 1 % CPU when idle.

## Working on a task

1. Use one branch and one worktree per task, for example `feat/...`, `ui/...`, `docs/...`. Do not
   work in another agent's worktree or touch files outside your task.
2. Keep the change small. Merge `origin/dev` in when it moves; no force-push.
3. Commit with Conventional Commits (`feat(backend): ...`).
4. In the pull request, state the goal, decisions, files, commands with results, hardware safety,
   and what you did **not** verify.
5. Someone other than the author reviews every pull request. Do not merge your own.

## Useful skills, if you have them

- `ui-ux-pro-max` for any interface work.
- `codebase-memory` for finding code and callers. Some C++ files are only partly indexed, so confirm
  in the source.
