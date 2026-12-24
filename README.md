<p align="center">
  <img src=".github/media/banner.jpg" alt="Aldermouth: a gas-lit harbour street at night" width="100%">
</p>

<p align="center">
  <a href="https://github.com/Betreazen/aldermouth/actions/workflows/ci.yml"><img src="https://github.com/Betreazen/aldermouth/actions/workflows/ci.yml/badge.svg" alt="CI status"></a>
  <img src="https://img.shields.io/badge/Godot-4.7.2-478cbf?logo=godotengine&logoColor=white" alt="Godot 4.7.2">
  <img src="https://img.shields.io/badge/Rust-GDExtension-b7410e?logo=rust&logoColor=white" alt="Rust via GDExtension">
  <img src="https://img.shields.io/badge/status-work%20in%20progress-c9a227" alt="Status: work in progress">
  <img src="https://img.shields.io/badge/license-all%20rights%20reserved-555" alt="License: all rights reserved">
</p>

<p align="center"><b>English</b> · <a href="README.ru.md">Русский</a></p>

**Aldermouth** is a first-person stealth game set in a 19th-century port city. Watch the patrols, pick your own way
through the harbour, over the rooftops, along the canal or straight across the square, and stay out of the lamplight.

There is no release yet. The repository shows the game as it is being built, and much of the art is temporary.

<table>
  <tr>
    <td width="50%"><img src=".github/media/street.jpg" alt="A guard on a lamp-lit street"></td>
    <td width="50%"><img src=".github/media/rooftops.jpg" alt="Rooftops above the harbour, the mansion in the distance"></td>
  </tr>
  <tr>
    <td width="50%"><img src=".github/media/courtyard.jpg" alt="A guard in the mansion courtyard"></td>
    <td width="50%"><img src=".github/media/quay.jpg" alt="The quay at night"></td>
  </tr>
</table>

<p align="center"><sub>In-engine screenshots of the current development build, taken with the interface hidden.</sub></p>

## What already works

- **Movement with weight.** Sprint, slow walk, crouch, slide, vault, climb and hang from ledges.
- **A short-range blink.** The marker shows in advance whether you will land, catch a ledge or fall.
- **Guards that see and hear.** Light, distance, posture and noise all matter, and walls muffle sound.
- **Silent takedowns.** Lethal or not, from behind or from the side.
- **Several routes to every goal.** Streets, roofs, canal and interiors with doors and keys.
- **English and Russian** interface.

**Still to come:** open combat, more tools and traversal, sound and music, saves, final art.

## Controls

| Key | Action |
|---|---|
| <kbd>W</kbd> <kbd>A</kbd> <kbd>S</kbd> <kbd>D</kbd> | Move |
| <kbd>Shift</kbd> | Sprint. Fast and loud |
| <kbd>Alt</kbd> | Slow walk. Almost silent |
| <kbd>Ctrl</kbd> or <kbd>C</kbd> | Crouch. While sprinting: slide |
| <kbd>Space</kbd> | Jump, climb. Hold in the air to catch a ledge |
| Right mouse button | Hold to aim the blink, release to go |
| Left mouse button | Lethal takedown |
| <kbd>V</kbd> | Knock out |
| <kbd>F</kbd> | Interact |
| <kbd>Q</kbd> / <kbd>E</kbd> | Lean |
| <kbd>F9</kbd> | Restart the mission |
| <kbd>F3</kbd> | Debug view: sight cones and noise rings |

## Run it from source

You need [Godot 4.7.2](https://godotengine.org/download/), [Rust](https://rustup.rs/), [Git LFS](https://git-lfs.com/)
and Bash (Git Bash on Windows). The checkout takes about 700 MB.

```bash
git lfs install
git clone https://github.com/Betreazen/aldermouth.git
cd aldermouth
tools/build_extension.sh      # builds the Rust library into game/bin/
```

Open `game/project.godot` in Godot and press <kbd>F5</kbd>.

<details>
<summary><b>Run the checks</b></summary>

```bash
GODOT=/path/to/godot tools/check.sh           # everything CI runs
GODOT=/path/to/godot tools/check.sh --quick   # formatting, lints and script compilation
```

</details>

## How it is built

The rules of the game live in a plain Rust library that knows nothing about the engine. Godot supplies scenes, physics,
navigation, camera and interface. That keeps stealth logic fast, repeatable and easy to test.

```mermaid
flowchart LR
    D["TOML data<br/>tuning and levels"] --> C["stealth_core<br/>Rust: rules, perception, AI"]
    C <--> G["stealth_godot<br/>GDExtension bridge"]
    G <--> E["Godot 4.7<br/>scenes, physics, UI"]
```

| Folder | Contents |
|---|---|
| `rust/crates/stealth_core` | Game rules: movement, perception, guard behaviour, missions |
| `rust/crates/stealth_godot` | The bridge that exposes the rules to Godot |
| `game/` | The Godot project: levels, player, guards, interface, tests |
| `game/data/` | Balance and level data in TOML |
| `tools/` | Build scripts, checks and asset pipeline |

Code comments are in Russian.

## License and credits

© 2026 [Betreazen](https://github.com/Betreazen). **All rights reserved.** You are welcome to read the code, but it is
not open source: please ask before reusing any part of it. See [LICENSE](LICENSE).

Third-party assets keep their own licenses, listed in the `PROVENANCE.toml` next to each group:
[Poly Haven](https://polyhaven.com/), [ambientCG](https://ambientcg.com/) and [Quaternius](https://quaternius.com/) (CC0),
tests run on [GUT](https://github.com/bitwes/Gut) (MIT).

**AI disclosure.** The game is developed with the help of AI tools. Some props in `game/assets/generated/` are
AI-generated and marked as such in their `PROVENANCE.toml`.
