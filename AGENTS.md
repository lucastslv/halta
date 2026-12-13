# AGENTS.md — Halta

Guidance for AI coding agents working in this repository.

## Overview

**Halta** is a single-tape and multi-tape Turing Machine simulator and editor written in Rust (edition 2024, Apache-2.0), compatible with JFLAP's `.jff` XML format. It ships as a CLI (`halta`), a native desktop GUI (`halta-gui` via **Rune**), and a dual-GPU WebAssembly app (`web/` + `scripts/build-web.sh`).

## Repository Map

- `src/turing/` — Pure domain model and simulation engine (no UI dependencies): `tape.rs`, `pattern.rs`, `machine.rs`, `config.rs`, `simulator.rs`, `analysis.rs`.
- `src/jff/` — `.jff` XML parser and serializer preserving layout metadata and legacy flat format.
- `src/main.rs` — CLI (`run`, `batch`, `validate`, `analyze`).
- `spec/` — Authoritative functional and `.jff` format specs (`turing-machine.md`, `jff-format.md`, `test-suite.md`). Check these before changing simulation or `.jff` semantics.
- `tests/` — Core integration tests (`jff_test.rs`, `fixtures_test.rs`) and `.jff` fixtures in `tests/fixtures/`.
- `crates/halta-gui/src/` — Rune GUI (desktop + `wasm32`):
  - `lib.rs` — `AppSpec`, headless `--scene` presets, and headless `Runtime` UI tests.
  - `icons.rs` — 16×16 monochrome SVG toolbar icons + embedded brand PNGs (`LOGO_64_PNG`, `LOGO_256_PNG`, `WORDMARK_PNG`).
  - `theme.rs` — Traditional desktop palette (`#E3E2DD` chrome, `#F3F2EE` panels, `#31527A → #1E3756` titlebar), typography tokens, beveled/sunken helpers.
  - `state/` — `document.rs` (undo/redo, `.jff` I/O), `simulation.rs`, `batch.rs`.
  - `canvas/` — `geometry.rs` (viewport/Bezier math, hit testing) and `view.rs` (interactive vector graph editor).
  - `views/` — `inspector.rs`, `simulator_dock.rs`, `batch_dock.rs`, `tape_view.rs`, and `app.rs`.
- `assets/` — Brand assets (`logo.svg`, `logo-{64,256,512}.png`, `wordmark.svg`, `wordmark-dark.svg`, `wordmark.png`, `wordmark-dark.png`, `halta.desktop`).
- `web/index.html` & `scripts/build-web.sh` — Browser shell and WebGPU/WebGL2 WASM build pipeline (`dist/` is gitignored).

### Navigating `crates/halta-gui/src/views/app.rs`

`app.rs` is the largest file (~2,280 lines) and owns `HaltaState` + top-level shell:
- State & document/IO methods (`HaltaState`): top of file
- `poll` / `on_key` / `view`: middle (~lines 600–930)
- `render_title_menu_bar` & `render_menu_dropdown`: ~lines 930–1545
- `render_toolbar` & `render_status_bar`: ~lines 1545–1825
- Modals (`desktop_dialog_shell`, `render_new_machine_modal`, `render_shortcuts_modal`, `render_about_modal`): ~lines 1825–2080
- Tactile controls & panel resizers: ~lines 2080–end

## Rune Framework Quick Reference (Project Gotchas)

`halta-gui` pins `rune` by git rev in `crates/halta-gui/Cargo.toml` (with `png` feature enabled on all targets, desktop OS features gated under `cfg(not(target_arch = "wasm32"))`). Keep these APIs in mind to avoid compile round-trips:

- **Layout alignment:** `El` has `.center()` (both axes), `.center_y()`, `.justify_between()`, `.justify_end()`. There is **no** `.center_x()` method—use `.center()` on a `col()`.
- **Image fit:** `SurfaceFit` variants are `Fit` (`object-fit: contain`, default), `Fill` (`object-fit: cover`), and `Stretch` (`object-fit: fill`). There is **no** `SurfaceFit::Contain`.
- **Decoding embedded PNGs:**
  - Square icons: `rune::raster_rgba_cover(bytes, px, ImageLimits::default())` → `Pixels::from_rgba(px, px, rgba)`.
  - Non-square images (e.g., wordmark): `rune::image::png_rgba_bytes(bytes)` → `Pixels::from_rgba(w, h, rgba)` (works on both native and `wasm32` when `rune/png` is enabled). Render with `.pixels_fit(px, SurfaceFit::Fit)`.
- **State updates & redraws:** Call `tx.instant()` inside event handlers (`on_press`, `on_key`, etc.) when mutating `HaltaState` directly.
- **WASM compatibility:** Guard desktop-only APIs (`Titlebar`, filesystem paths, `set_app_icon`, `std::time::Instant` where unsupported) with `#[cfg(not(target_arch = "wasm32"))]`.

## Verification & Visual Testing

- **Fast core & `.jff` tests:** `cargo test`
- **Full workspace tests (including headless Rune GUI tests):** `cargo test --workspace`
- **Headless UI screenshots:** Render any preset scene without opening a window and inspect the resulting PNG directly:
  ```bash
  cargo run -p halta-gui -- --scene <name> --snap /tmp/halta-snap.png
  ```
  Available scenes in `crates/halta-gui/src/lib.rs`: `simulator`, `accepted`, `2tape`, `inspector`, `analysis`, `config`, `batch`, `menu`, `about`.
- **Headless interaction tests:** Use `rune::Runtime::new(initial, view, (1280.0, 820.0), env)`, advance with `rt.frame(t)`, locate elements by `.key("...")` via `rt.find("key")`, and dispatch `rt.pointer_down/up`.
- **WASM build check:** `./scripts/build-web.sh --dev --webgpu` (fast) or `./scripts/build-web.sh` (dual-GPU release).

## Conventions

- **UI language:** Brazilian Portuguese (`pt-BR`) for all labels, menus, dialogs, status messages, and `web/index.html`.
- **Code, comments, specs, README, and commits:** English. Follow Conventional Commits (`feat(gui): ...`, `fix(turing): ...`, `style(gui): ...`, `ci(web): ...`).
- **Visual design:** Classic tactile engineering-workstation aesthetic (warm neutral `#E3E2DD`/`#F3F2EE` chrome, crisp 1px bevels, steel-navy `#31527A → #1E3756` titlebar). Brand wordmark (`assets/wordmark.svg` / `wordmark-dark.svg`) uses pure `<path>` outlines derived from IBM Plex Mono Bold Italic (SIL OFL 1.1) with optical pair-kerning integrated with `assets/logo.svg`—do not commit raw `.ttf` font files.
- **Separation of concerns:** Never pull `rune` or UI dependencies into the root `halta` crate (`src/turing/`, `src/jff/`).
