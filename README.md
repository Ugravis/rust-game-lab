# Rust Game Lab

Experiments, tools and, eventually, a playable 3D game built with Rust and [Bevy](https://bevyengine.org).
Target genres: adventure, contemplation, simulation (including vehicles).

**Performance is rule #1:** every feature is designed for a stable 60 fps on desktop.

## Stack

Status: ✅ in use · 🗓️ planned (added when a feature needs it)

| Domain | Choice | Status |
|---|---|---|
| Language | [Rust](https://www.rust-lang.org) 1.100, edition 2024, pinned in `rust-toolchain.toml` | ✅ |
| Engine | [Bevy](https://bevyengine.org) 0.20: ECS, renderer, windowing ([winit](https://github.com/rust-windowing/winit)), GPU abstraction ([wgpu](https://wgpu.rs): Metal / Vulkan / DX12) | ✅ |
| Dev tools | [bevy-inspector-egui](https://github.com/jakobhellermann/bevy-inspector-egui) (world inspector), performance overlay (Bevy diagnostics, frame time graph, Avian physics diagnostics) | ✅ |
| Physics | [Avian 3D](https://github.com/avianphysics/avian): rigid bodies, colliders, raycast vehicle suspension. Fallback: [bevy_rapier3d](https://github.com/dimforge/bevy_rapier) | ✅ |
| Input | [bevy_enhanced_input](https://github.com/simgine/bevy_enhanced_input): actions and contexts, keyboard/mouse/gamepad | 🗓️ |
| In-game UI | `bevy_ui` (built in): flexbox/grid layout, ECS-based | 🗓️ |
| Tool UI | [bevy_egui](https://github.com/vladbat00/bevy_egui): immediate-mode panels for editor tools | 🗓️ |
| Assets | Blender → glTF, [Skein](https://github.com/rust-adventure/skein) (Bevy components in Blender), KTX2 compressed textures, [bevy_asset_loader](https://github.com/NiklasEi/bevy_asset_loader) | 🗓️ |
| Procedural | [noise](https://github.com/Razaekel/noise-rs), WGSL compute shaders | 🗓️ |
| Audio | [bevy_seedling](https://github.com/CorvusPrudens/bevy_seedling): spatial audio | 🗓️ |
| Data | [serde](https://serde.rs) + [RON](https://github.com/ron-rs/ron): configs, tuning, saves | 🗓️ |
| Profiling | [Tracy](https://github.com/wolfpld/tracy) (`bevy/trace_tracy`), Xcode Metal debugger | 🗓️ |
| CI | GitHub Actions: rustfmt, clippy, tests, Conventional PR titles | ✅ |

## Getting started

Requirements: [rustup](https://rustup.rs). The pinned toolchain installs automatically on first build.
Primary platform: macOS (Apple Silicon). Linux and Windows builds are checked in CI only.

```sh
cargo dev    # development: fast rebuilds, asset hot-reload, inspector, FPS overlay
cargo perf   # optimized build with FPS overlay: use this to measure performance
cargo lint   # same checks as CI
```

Optional: [bacon](https://dystroy.org/bacon/) relaunches the game on every save (`cargo install bacon --locked`).

```sh
bacon        # job dev: kill and restart `cargo dev` on change
bacon lint   # job lint: `cargo lint` on change
```

The first build compiles Bevy and takes several minutes; later builds take seconds.

### Controls

| Input | Action |
|---|---|
| Mouse | Look around (cursor captured at startup) |
| `ZQSD` (AZERTY) / `WASD` (QWERTY) / arrows | Move horizontally (the view's pitch is ignored) |
| `Space` / `C` | Up / down |
| `Shift` | Speed boost (×5) |
| Mouse wheel | Base speed (default 6 m/s) |
| `Esc` | Release the cursor |
| Left click on the scene | Capture the cursor again |
| `F1` | Show / hide the debug windows (inspector, debug panel) (`dev` only) |
| `G` | Toggle physics debug render (`dev` only) |
| `F2` | Cycle the performance overlay: basic → detailed (physics timings) → hidden (`fps` only) |
| `F3` | Toggle VSync (`fps` only) |
| `F4` | Next camera mode: free → map overview (orbit) → player; the game opens in player (`dev` only; also in the shortcuts window). Overview: left drag rotates, right / middle / Shift + left drag pans (cursor held in place), wheel or pinch zooms. Back to free: the previous free view is restored |
| `F6` | Next map: procedural terrain ↔ flat test map with metric grid (`dev` only; also in the debug panel, "Map") |
| `F7` / `F8` | Pause / resume physics; one physics step while paused (`dev` only; also in the debug panel, "Physics clock", with a speed slider) |
| `Shift` + `R` | Reset the world on the current map: physics props and vehicles back in place, camera back on the spawn (also in the debug panel, "Map") |

Player camera (drives the active vehicle, the rigid-axle pickup at start; the test pickups wait in their bays on the spawn, sized to its content):

| Input | Action |
|---|---|
| `Z` / `W` / up | Throttle; brakes first when rolling backwards |
| `S` / down | Brake; reverse once nearly stopped |
| `Q` `D` / `A` `D` / left, right | Steer |
| `I` | Engine on / off (vehicles start parked: engine off, parking brake on) |
| `P` | Parking brake on / off; while on, the throttle does nothing |
| `Tab` / `Shift` + `Tab` | Next / previous vehicle |
| `V` | First ↔ third person |
| Mouse | Look around; the view swings back after a moment, only while the vehicle moves |
| Mouse wheel | Third-person distance |
| `R` | Put the vehicle back on its wheels where it stands, dropped from 1.5 m |

Vehicle definitions live in `crates/game/assets/vehicles/*.vehicle.ron`; the components they reference (engines, transmissions, wheels) in its subfolders. Hot-reloaded with `dev`: editing a vehicle or one of its components rebuilds it in its bay.

On macOS laptops, hold `fn` for the `F` keys.

### Cargo features (`crates/game`)

| Feature | Content | Shipped |
|---|---|---|
| `dev` | Dynamic linking, asset hot-reload, world inspector, debug panel (live tunables, terrain settings, map, camera mode, world reset, physics clock), physics debug render, wireframe, flat map grid | Never |
| `fps` | Performance overlay: FPS, frame time stats and graph, visible triangles, entities, CPU / RAM (not with `dev`), physics timings; VSync toggle | No |

## Project structure

```
.
├── Cargo.toml            # workspace: shared versions, lints, build profiles
├── rust-toolchain.toml   # pinned Rust version
├── .cargo/config.toml    # cargo aliases (dev, perf, lint)
├── bacon.toml            # bacon jobs (dev, lint)
├── crates/
│   ├── game/             # executable: window setup, plugin assembly, debug panel
│   ├── dynamics/         # vehicle dynamics as pure math (no ECS), headless test benches
│   ├── vehicle/          # vehicles in the ECS: definitions, simulation, input, display
│   └── tunables_meta/    # debug panel metadata shared by crates declaring tunables
└── .github/              # CI, PR template, dependabot
```

Each domain (world, player, vehicles, editor…) becomes its own crate exposing a Bevy `Plugin`, created only when needed. `game` assembles them.

## Contributing

Git flow, commit and PR conventions: see [CONTRIBUTING.md](CONTRIBUTING.md).
