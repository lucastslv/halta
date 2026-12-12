//! Halta GUI — Desktop binary entrypoint powered by Rune.

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    halta_gui::run_desktop();
}

#[cfg(target_arch = "wasm32")]
fn main() {}
