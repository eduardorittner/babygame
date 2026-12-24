# babygame

**Play it: https://eduardorittner.github.io/babygame/**

A small 3D game for the phone: a little character on a tiny round planet.
Walk all the way around it in about a minute, and jump. The game's quests
are real-world tasks (the dishes, the trash): you write them yourself, rate
them 1 to 3 stars by importance, and earn bunnies, the game's pink currency, for finishing them. Written in
Rust with [macroquad](https://github.com/not-fl3/macroquad), compiled to
WebAssembly, and hosted on GitHub Pages. Add it to the iPhone home screen and
it runs full screen, like an app. It costs nothing to host and needs no App
Store account.

The game speaks Brazilian Portuguese, and it is cute and informal on
purpose: quests are **missões**, bunnies are **coelhinhas**, and it calls
the player "baby" ("Arrasou, baby!"). Keep new text in that voice, even
where more precise wording exists.

## Layout

```
crates/core/   babygame-core: the game. Deterministic, no dependencies, no floats.
  src/world.rs     state + World::tick, the only state transition
  src/fixed.rs     fixed-point 3D vectors (positions on the planet are unit vectors)
  src/driver.rs    real frames -> fixed 60 Hz ticks, boot/load, autosave
  src/ports.rs     Clock, Entropy, InputSource, Storage: the only doors in
  src/quest.rs     quests, their limits and rewards
  src/gear.rs      items (outfits, accessories, vehicles, furniture, pets) and riding
  src/village.rs   the houses: where they stand, what they sell, decorating
  src/land.rs      the five areas, the mountain, the garden, the dirt track
  src/save.rs      fixed-size, versioned, checksummed save format
  tests/           golden-hash determinism tests + seeded fault simulation
crates/game/   babygame: the platform shell. macroquad, touch, localStorage, drawing.
assets/        3D models in glTF 2.0 (open format, see "Models" below)
web/           index.html, storage, shared UI + HUD words (babygame_ui.js, ui.css), quest-menu and inventory plugins, PWA manifest, service worker, icons
xtask/         cargo xtask assets: generates the models in assets/ from code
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
  saves. Version 7 saves (before planes) load on the ground. Version 6
  saves (before the land's areas) load with two stars
  counted for every quest they finished, and she is moved into the open
  land. Version 4 saves (before items) still load, with every item in the
  bag and nothing on; version 2 saves (before quests) load with no quests;
  version 1 saves are rejected and she starts over.

## Models

Models are **glTF 2.0**, the open standard for 3D assets. The `.gltf` file
is readable JSON (nodes, materials, part names); the `.bin` next to it holds
the geometry. The game embeds both at compile time, so there is no extra
download.

The items she wears and rides are in `assets/items.gltf`, designed in
`xtask/src/items.rs`: one root node per item, named by its key in the
core's catalog (`crates/core/src/gear.rs`). A worn item's children are
named after the character part they follow (`body`, `arm_left`, `head`...)
and move with it. A vehicle has a `frame` or `body`, `wheel_*` parts with
their origins on the axles (the renderer spins them as she rides), and an
empty `seat` node where she sits.

The village is in `assets/village.gltf`, designed in `xtask/src/village.rs`:
the five houses (named by their key: `casa`, `boutique`, `garagem`,
`pet_shop`, `acessorios`, `hangar`), `sala` (the room drawn inside every house), the furniture, the
pets and the pet accessories (named by their catalog keys). The houses
are built face by face (`xtask/src/blocks.rs`): straight walls on a stone
base that sinks into the planet's curve, a gabled roof resting on the
gables, recessed doors and windows. The rest are simple placeholders for
now. Pet accessories are in the pets' coordinates:
all three pets share the same body, neck and head spots.

The menus show each item's real model: the game renders a picture of every
item once at startup (`render::thumbnails`) and hands the pixels to the
page. Clothes and accessories are shown on her, pet accessories on the
kitten.

The player model, `assets/character.gltf`, is a black kitten with pink
markings and a flower crown. It is generated from code by
`cargo xtask assets`: the design is in `xtask/src/character.rs`, the
mesher in `xtask/src/sdf.rs`. Each body part is one
smooth surface, simple shapes melted together and meshed, so there are no
seams where an arm meets its paw; color borders are cut into the mesh as
clean curves. The colors are per-vertex (glTF `COLOR_0`), multiplied with
the material color.

It is made of named parts with their origins at the joints: `body`,
`head`, `leg_left`, `leg_right`, `arm_left`, `arm_right`, `tail`. The
renderer animates her by rotating those parts around their joints (`pose`
in `crates/game/src/render.rs`).

The generator's output is the same bytes on every machine, and
`./scripts/check.sh` fails if the committed files differ from it. That is
why `xtask/src/sdf.rs` computes its own `sin` and `cos`: the platform's can
differ in the last bit.

Inspect a model outside the game:

- Drag `assets/character.gltf` **and** `character.bin` onto
  https://gltf-viewer.donmccurdy.com
- `npx @gltf-transform/cli inspect assets/character.gltf` (sizes, parts)
- `npx @gltf-transform/cli validate assets/character.gltf` (spec check)
- Open it in Blender: File > Import > glTF 2.0

To use a model made in Blender instead, export with File > Export > glTF 2.0
(format "glTF Separate", no textures yet), keep the part names above, then
delete `xtask/src/character.rs`, the `assets` task, and its step in
`scripts/check.sh`. Models
only affect drawing: the simulation in `crates/core` never reads them.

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

## Quests

The quest log lives in the core (`crates/core/src/quest.rs`) and in the
save. Each quest has a title (up to 80 bytes of UTF-8, so accents and emoji
are fine) and 1 to 3 stars. Completing one pays bunnies: 10, 25 or 50
(`QUEST_REWARD_COINS` in `constants.rs`; the code still calls them
coins, the menu draws them as a bunny) and removes it from the list. Up to
64 quests can be open at once. Every change is saved at once, not at the
next 5-second autosave.

The menu is HTML on top of the game (`web/babygame_quests.js`,
`web/quests.css`), not drawn by macroquad: iOS only opens its keyboard for a
real text field, and the browser's fonts can draw any title. It holds no
state of its own. Rust sends it the quest list as JSON after every change,
and it sends back actions (add, edit, complete, delete), which
`crates/game/src/quests.rs` turns into core commands for `Driver::apply`.
The desktop build has no menu, but it still keeps the quests in its save.

## Items and vehicles

Everything she owns is in the core (`crates/core/src/gear.rs`) and in the
save: 6 outfits (one at a time), 6 accessories (one at a time, the
garden hoe among them), 3
vehicles and 3 planes, 8 pieces of furniture, 3 pets and 4 pet accessories. A new game
starts with nothing: quests pay the bunnies, and the village's shops sell
everything but the bunny pet, which she finds on the mountain (saves
from before the shops keep the 14 items they had). Only
one vehicle is out at a time: summoning one parks it in front of her; she gets on when she is on
the ground and close to it, and when she gets off it stays parked beside
her. Each vehicle has its own top speed, acceleration and turning (the
pink car is fastest but cannot jump; the bike and the scooter can hop).
Planes drive like the car on the ground and fly from the runway (see
the land, area 5).
Riding is part of the simulation, so it is deterministic and covered by
the golden hashes like walking.

The inventory menu (`web/babygame_inventory.js`, `web/inventory.css`) works
like the quest menu: Rust sends the items as JSON after every change, and
the menu sends back actions, which `crates/game/src/inventory.rs` turns into
core commands. It also shows the **Subir!** / **Descer** button when she can
get on or is riding (**Pousar** / **Voar de novo** in the air), and an
**Entrar** button at a house's door.

## The village

Six houses (`crates/core/src/village.rs`): her house and the boutique on
the plaza at the north pole, and one shop in each of the next four areas
of the land (below). Their walls are solid, and she goes in through the
door (which faces the north pole), on foot. Inside, the game shows a room
and the house's panel (a sheet over the bottom of the screen); **Sair**
leaves.

- **Minha Casinha** (her home, area 1): her room has a wardrobe and a
  table. Tap the wardrobe to change outfits; tap "Decorar ✨" over the
  table for the furniture menu: a 3 by 3 grid of spots to decorate
  (place, turn, put away) and the furniture shop. Outfits only change here; accessories change
  anywhere.
- **Boutique** (area 1): outfits.
- **Pet Shop** (area 2): a kitten and a puppy, 4 pet accessories, and
  treats (5 for 15 bunnies, up to 99). A pet out follows her (it catches
  up at once if left far behind). Its happiness drops by one every 2
  minutes and a treat raises it by 25.
- **Ateliê de Acessórios** (area 3): accessories, and the garden hoe.
- **Garagem** (area 4): vehicles, 6 paints (40 bunnies each) and two
  speed upgrades (+15% top speed and a little more acceleration each,
  100 then 200 bunnies).
- **Hangar** (area 5): planes (a pink propeller plane for 300 bunnies, a
  lilac biplane for 450 and a black and pink jet for 650), painted and
  upgraded like at the garage.

A tall pink column stands over her house, and a pink arrow at her feet
points to its door whenever she is more than a few steps away.

## The land

The planet is cut into five areas (`crates/core/src/land.rs`), rings
around the north pole like bands of latitude, each a fifth of the way to
the south pole. A new game starts on the plaza, looking at her house,
with only area 1 open. Every finished quest adds its stars, and every 10
stars (five medium, two-star quests) open the next area. Closed land is
drawn faded, behind a pink and white ribbon, and she can't walk or ride
past it; at the edge the game says how many stars are still missing.
The quest menu shows it too.

- **Area 1:** her house and the boutique.
- **Area 2:** the pet shop, and a mountain. At its top waits a bunny:
  getting there makes it hers, a pet like the others.
- **Area 3:** the accessory shop, and a garden of six plots. With the hoe
  in hand, she stands on a plot and plants a flower (pink, lilac, white
  and yellow in turn); it buds after a minute and blooms after two, and
  the hoe digs it up (picks it) to plant again.
- **Area 4:** the garage, and a dirt track. Riding around it times her
  laps (a lap counts when she goes all the way round one way, on the
  dirt); the game shows the lap clock and her record.
- **Area 5:** the hangar, and a runway 30 m long across the south pole.
  In a plane, she drives onto the runway and speeds up: at 9 m/s she
  takes off, and climbs to 12 m. Up there she flies over the houses and
  can't stop (the plane keeps at least 7 m/s); **Pousar** brings her down
  anywhere open, holding over a roof until she is past it, and **Voar
  de novo** goes back up. Back on the ground the plane drives like a car.

Everything here is a core rule, saved and covered by the golden hashes
(`golden_flight` flies the jet) and the simulation. Save version 7 added
the land: stars earned, the garden and the track; version 8 added the
sky: her flight, and the planes' paint and upgrades.

## Creative mode

For play testing: open the game with `?criativo` at the end of the
address (`index.html?criativo`), or run it with `cargo run -p babygame --
--criativo` on desktop. Every area is open, every item is hers (the bunny
too) and she has at least 100 000 bunnies, from `World::unlock_everything`.
It plays on its own save (`babygame.save.criativo` in the browser,
`babygame.criativo.save` on desktop), so the real game is never touched:
drop `?criativo` to go back to it. A small "modo criativo" tag shows in
the corner.

## Controls

- **Phone:** the lower half of the screen is for walking: put a thumb
  anywhere on it and drag. The top half is for the camera: drag sideways to
  turn it, drag up or down to tilt it, and pinch to zoom. Tap the top half,
  or put a second finger on the lower half, to jump. The camera also swings
  around behind you as you turn.
- **Desktop:** arrows or WASD to walk, space to jump, F to get on or off
  a vehicle, Q and E to turn the camera. Drag with the mouse to turn and tilt it, and scroll to zoom.
- **Quests:** the scroll button in the top-right corner opens the quest list
  (**Missões**), and the number on it is how many are open. Tap **+ Nova
  missão** to add one, tap the circle next to a quest and then **Feito!** to
  complete it, or tap a quest to edit or delete it. Your bunnies
  (coelhinhas) show next to the button.
- **Inventory:** the bow button next to it opens the **Inventário**, with
  tabs for outfits (**Roupinhas**), accessories (**Acessórios**),
  vehicles (**Veículos**) and pets (**Bichinhos**). Tap **Usar** /
  **Tirar** to put something on or take it off (outfits: at home), and
  **Chamar** to bring a vehicle or a pet. Then tap **Subir!** in the
  lower right corner to get on, steer with the joystick as when walking, and
  tap **Descer** to get off. In a plane, speed down the runway to take
  off, and tap **Pousar** to land.
- **Village:** walk to a house's door (the plaza is at the north pole) and
  tap **Entrar**. The pink arrow at her feet points home.
- **Garden:** with the hoe on (Acessórios tab), stand on a plot and tap
  **Plantar florzinha**; tap again to pick it (or pull it up).
