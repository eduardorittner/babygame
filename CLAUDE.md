# babygame

Read README.md first, especially "Rules for code in crates/core": they are
the project's constraints, not suggestions.

- Game rules go in `crates/core`, never in `crates/game`. The shell only
  turns devices into port calls and draws `World`.
- Before saying a change works, run `./scripts/check.sh`: it is exactly what
  CI runs. Add new checks there, not in `ci.yml`.
- If a golden hash in `crates/core/tests/determinism.rs` changes, say so
  and explain why. Never update it just to make the test pass.
- Commit each change as soon as its approval gates pass (`./scripts/check.sh`,
  screenshots, manual or end-to-end verification), then push and watch CI.
  Don't let finished, verified work pile up uncommitted.
