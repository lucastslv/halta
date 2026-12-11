# Halta

A single-tape and multi-tape Turing Machine simulator and editor written in **Rust**, compatible with JFLAP's `.jff` format.

## Features

- **Simulation engine**: single-tape and multi-tape ($k \ge 1$), infinite bidirectional tapes (`□`), deterministic and non-deterministic execution (BFS), configurable acceptance by final state and/or halting, transducer output, and Building Blocks (`turingbb`).
- **Transition patterns**: literal symbols, blank (`□`), wildcard (`~`), negation (`!c`) with *else* priority, and branch-scoped variables (`a,b}x`).
- **Static analysis**: detection of non-deterministic, unreachable, and useless states, plus pre-simulation validation.
- **`.jff` support**: XML parser and serializer preserving layout metadata (`x`, `y`, `controlx`, `controly`, `label`, `note`) and legacy flat format compatibility.
- **CLI & Desktop GUI**: command-line interface for single/batch runs and analysis, plus a GPU-accelerated desktop app built with **GPUI**.

## Project Layout

- `src/turing/` — pure domain model and simulation engine (no UI dependencies)
- `src/jff/` — `.jff` XML parser and serializer
- `src/main.rs` — CLI (`run`, `batch`, `validate`, `analyze`)
- `crates/halta-gui/` — GPUI desktop interface (graph editor, step-by-step simulator, NDTM frontier, Multiple Run, and visual static analysis)
- `spec/` — functional and `.jff` format specifications

## Usage

### CLI

```bash
# Run a single input (with optional trace)
cargo run -- run tests/fixtures/tm_1tape_anbn.jff -i "aabb" --trace

# Run a multi-tape machine
cargo run -- run tests/fixtures/tm_2tape_copy.jff -i "aba"

# Run a batch file (one case per line; '\t' separates tapes)
cargo run -- batch tests/fixtures/tm_1tape_anbn.jff -i inputs.txt

# Validate and run static analysis
cargo run -- validate tests/fixtures/tm_1tape_anbn.jff
cargo run -- analyze tests/fixtures/tm_1tape_ndtm.jff
```

### Desktop GUI (GPUI)

```bash
# Launch with an empty machine
cargo run -p halta-gui

# Open an existing .jff file directly
cargo run -p halta-gui -- tests/fixtures/tm_1tape_anbn.jff
```

> On Linux, building `halta-gui` requires development headers for Wayland/X11, `xkbcommon`, `fontconfig`, `freetype`, and `vulkan-loader`.

### Tests

```bash
# Core, .jff parser, and fixture tests (fast, no GUI dependencies)
cargo test

# Full workspace test suite (including GUI geometry and state tests)
cargo test --workspace
```
