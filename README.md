# babygame

**Play it: https://eduardorittner.github.io/babygame/**

A small 3D game for the phone: a little character on a tiny round planet.
Walk all the way around it in about a minute, and jump. Written in
Rust with [macroquad](https://github.com/not-fl3/macroquad), compiled to
WebAssembly, and hosted on GitHub Pages. Add it to the iPhone home screen and
it runs full screen, like an app. It costs nothing to host and needs no App
Store account.

## Layout

```
crates/core/   babygame-core: the game. Deterministic, no dependencies, no floats.
  src/world.rs     state + World::tick, the only state transition
  src/fixed.rs     fixed-point 3D vectors (positions on the planet are unit vectors)
  src/driver.rs    real frames -> fixed 60 Hz ticks, boot/load, autosave
  src/ports.rs     Clock, Entropy, InputSource, Storage: the only doors in
  src/save.rs      fixed-size, versioned, checksummed save format
  tests/           golden-hash determinism tests + seeded fault simulation
crates/game/   babygame: the platform shell. macroquad, touch, localStorage, drawing.
web/           index.html, storage plugin, PWA manifest, service worker, icons
scripts/       check.sh (all CI checks), build-web.sh (-> dist/), serve.sh (phone over Wi-Fi)
```

## Determinism, and why the core looks the way it does

The goal is to trust the browser build because it ran the same tests as the
laptop. So the core is a pure state machine, `(world, input) -> world`. The
same seed and inputs give the same bytes on every target. Each source of
non-determinism sits behind a trait in `ports.rs`:

| Port | Browser / desktop (`crates/game`) | Tests (`crates/core/tests/support`) |
|---|---|---|
| `Clock` | `get_time()` | `SimClock`: jitter, 120 Hz, stalls, clock going backward |
| `Entropy` | wall-clock time, once, for a new game | fixed seed |
| `InputSource` | keyboard, touch joystick | `SimInput`: seeded random player |
| `Storage` | `localStorage` (web), a file (desktop) | `SimStorage`: failed, torn and bit-rotted writes |

The tests check this in two ways:

- **Golden hashes** (`tests/determinism.rs`): fixed seeds run for 10 simulated
  minutes, and the final state hash is a constant in the source. CI runs the
  tests natively **and** as wasm under wasmtime
  (`--target wasm32-wasip1`). Both must hit the same constant.
- **Simulation** (`tests/simulation.rs`): many seeds. Each one is a full
  play-through over several app sessions, with a chaotic clock and broken
  storage. The properties checked: the invariants always hold; a load returns
  exactly the last accepted save; a damaged save is always detected and never
  loaded.

If the golden hashes change after you change game rules on purpose, update
the constants and say so in the commit. If they change by accident, you broke
determinism or the save format.

### Rules for code in `crates/core` (TigerStyle, adapted)

- **No floats.** Distances are integer milliunits (`_mu`), directions are
  fixed-point unit vectors (`ONE` = 2^24 = 1.0), time is ticks or `_us`.
  Walking on the sphere is "add a small tangent step, renormalize with an
  integer square root": no trigonometry at run time. Floats belong only in
  the renderer. `clippy::float_arithmetic` is denied.
- **No hidden inputs.** No clocks, randomness, I/O, `HashMap`, threads or
  dependencies. New non-determinism gets a new port.
- **Explicit limits.** Every limit is a named constant in `constants.rs`,
  with compile-time checks that they agree. Use fixed arrays, not growable
  collections. Every loop has a bound.
- **Assert programmer errors, return operating errors.** A broken invariant
  panics, even in release. Bad data from outside (a corrupt save) comes back
  as a `Result`. `World::check` serves both.
- **Units last in names** (`velocity_y_mu_per_tick`, `TICK_DURATION_US`).
  Functions stay short. Comments say *why*.
- **Save format changes:** bump `SAVE_VERSION`, and decide what happens to old
  saves. Right now they are rejected and she starts over.

## Commands

```sh
./scripts/check.sh                            # everything CI checks: fmt, clippy, native + wasm tests
cargo run -p babygame                         # play on the desktop (arrows/WASD + space)
cargo test                                    # quick: native tests only
BABYGAME_SEEDS=10000 cargo test --release -p babygame-core --test simulation
BABYGAME_SEED=1234 cargo test -p babygame-core --test simulation   # replay a failure
./scripts/build-web.sh && ./scripts/serve.sh  # try the web build on the phone (same Wi-Fi)
```

You need: the Rust version pinned in `rust-toolchain.toml` (rustup installs
it), `jq` and `wasmtime`, plus optionally `wasm-opt` (`brew install jq
wasmtime binaryen`).

## Deploying

`.github/workflows/ci.yml` runs on every push and pull request. It installs
the tools and then runs `./scripts/check.sh`, the same script you run locally:
format, clippy (native and wasm), the native tests, 2000 simulation seeds and
the wasm tests. On `main`, if all of that passes, it builds `dist/` with
`./scripts/build-web.sh` and deploys it to GitHub Pages.

One-time setup after creating the GitHub repository:

1. Push to `main`.
2. In the repository's **Settings -> Pages**, set **Source** to **GitHub Actions**.
3. The game is at https://eduardorittner.github.io/babygame/. On the iPhone,
   open it in Safari, then **Share -> Add to Home Screen**.

Progress is saved in `localStorage` every 5 seconds of play. A home-screen
app keeps its own storage, and Safari does not clear it after 7 days the way
it can for a site opened in a normal tab, so play from the icon.

## Controls

- **Phone:** put a thumb on the left half of the screen and drag to walk.
  Tap anywhere else to jump. The camera swings around behind you as you turn.
- **Desktop:** arrows or WASD to walk, space to jump.
