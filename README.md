<p align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="assets/wordmark-dark.svg" />
    <source media="(prefers-color-scheme: light)" srcset="assets/wordmark.svg" />
    <img src="assets/wordmark.svg" alt="Halta" height="60" />
  </picture>
</p>

<p align="center">
  A single-tape and multi-tape Turing Machine simulator and editor written in <strong>Rust</strong>, compatible with JFLAP's <code>.jff</code> format.
</p>

## Features

- **Simulation engine**: single-tape and multi-tape ($k \ge 1$), infinite bidirectional tapes (`□`), deterministic and non-deterministic execution (BFS), configurable acceptance by final state and/or halting, transducer output, and Building Blocks (`turingbb`).
- **Transition patterns**: literal symbols, blank (`□`), wildcard (`~`), negation (`!c`) with *else* priority, and branch-scoped variables (`a,b}x`).
- **Static analysis**: detection of non-deterministic, unreachable, and useless states, plus pre-simulation validation.
- **`.jff` support**: XML parser and serializer preserving layout metadata (`x`, `y`, `controlx`, `controly`, `label`, `note`) and legacy flat format compatibility.
- **CLI & GUI**: command-line interface for single/batch runs and analysis, plus a GPU-accelerated desktop & WebAssembly-ready interface built with **Rune**.

## Project Layout

- `src/turing/` — pure domain model and simulation engine (no UI dependencies)
- `src/jff/` — `.jff` XML parser and serializer
- `src/main.rs` — CLI (`run`, `batch`, `validate`, `analyze`)
- `crates/halta-gui/` — Rune GUI (interactive vector graph editor, 4-tab Inspector, step-by-step simulator, NDTM frontier, Multiple Run, and visual static analysis)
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

### Desktop GUI (Rune)

```bash
# Launch with the built-in a^n b^n demo machine
cargo run -p halta-gui

# Open an existing .jff file directly
cargo run -p halta-gui -- tests/fixtures/tm_1tape_anbn.jff

# Render a headless snapshot of a preset scene (editor / inspector / simulator / batch)
cargo run -p halta-gui -- --scene simulator --snap simulator.png
```

### WebAssembly (Browser)

Requires the `wasm32-unknown-unknown` target and `wasm-bindgen-cli` matching the version in `Cargo.lock`:

```bash
rustup target add wasm32-unknown-unknown
cargo install wasm-bindgen-cli --version 0.2.130 --locked

# Build dual-GPU release bundle (WebGPU primary + WebGL2 fallback) into dist/
./scripts/build-web.sh

# Build and serve locally at http://127.0.0.1:8080/
./scripts/build-web.sh --serve

# Fast dev build (single WebGPU or WebGL2 bundle)
./scripts/build-web.sh --dev --webgpu --serve
```

### Tests

```bash
# Core, .jff parser, and fixture tests (fast, no GUI dependencies)
cargo test

# Full workspace test suite (including headless Rune GUI, geometry, and state tests)
cargo test --workspace
```

## License

Copyright 2026 Lucas Telles da Silva. Licensed under the [Apache License, Version 2.0](LICENSE).
