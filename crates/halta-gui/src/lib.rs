//! Halta GUI — Desktop & WebAssembly Turing Machine Editor & Simulator powered by Rune.

pub mod canvas;
pub mod state;
pub mod theme;
pub mod views;

use rune::{App, AppSpec};

use crate::views::app::{AppMode, HaltaState, on_key, poll, view};

#[cfg(not(target_arch = "wasm32"))]
fn load_initial_state_from_args() -> HaltaState {
    use std::path::PathBuf;
    use crate::state::document::DocumentModel;

    // Pick the first positional `.jff` argument that is not a Rune CLI flag (`--snap`, etc.).
    let args: Vec<String> = std::env::args().skip(1).collect();
    let mut skip_next = false;
    for arg in &args {
        if skip_next {
            skip_next = false;
            continue;
        }
        if arg.starts_with("--") {
            // Most Rune tooling flags take a value (e.g. `--snap out.png`, `--scene name`).
            if !arg.contains('=')
                && matches!(
                    arg.as_str(),
                    "--snap" | "--scene" | "--script" | "--tree" | "--size" | "--at" | "--frames" | "--every" | "--cols" | "--strip" | "--video" | "--html"
                )
            {
                skip_next = true;
            }
            continue;
        }
        let path = PathBuf::from(arg);
        if path.exists() {
            match DocumentModel::load_file(&path) {
                Ok(doc) => return HaltaState::from_document(doc),
                Err(err) => {
                    eprintln!("warning: failed to load '{}': {err}", path.display());
                }
            }
        }
    }
    HaltaState::default_demo()
}

fn scene_simulator(s: &mut HaltaState) {
    s.mode = AppMode::Simulator;
    s.sim.set_inputs(&["aabb"]);
    s.sim.start_or_reset(&s.doc.machine, &s.doc.sim_config);
    // Advance two steps so active state, transition, and tape head are highlighted.
    s.sim.step_once(&s.doc.machine, &s.doc.sim_config);
    s.sim.step_once(&s.doc.machine, &s.doc.sim_config);
}

fn scene_accepted(s: &mut HaltaState) {
    s.mode = AppMode::Simulator;
    s.sim.set_inputs(&["aabb"]);
    s.sim.run_fast_now(&s.doc.machine, &s.doc.sim_config);
}

fn scene_two_tape(s: &mut HaltaState) {
    const COPY_2TAPE: &str = include_str!("../../../tests/fixtures/tm_2tape_copy.jff");
    s.load_example("tm_2tape_copy.jff", COPY_2TAPE, &["101010101010101010101010", ""]);
    s.mode = AppMode::Simulator;
    s.sim.start_or_reset(&s.doc.machine, &s.doc.sim_config);
    s.sim.step_once(&s.doc.machine, &s.doc.sim_config);
    s.sim.step_once(&s.doc.machine, &s.doc.sim_config);
}

fn scene_big_mtu(s: &mut HaltaState) {
    const BIG_MTU: &str = include_str!("../../../tests/fixtures/trabalh-descartavel.jff");
    s.load_example("trabalh-descartavel.jff", BIG_MTU, &["101", "", ""]);
    s.mode = AppMode::Simulator;
    s.canvas.canvas_size = crate::canvas::geometry::Vec2::new(1280.0, 490.0);
    s.canvas.fit_to_machine(&s.doc.machine);
}

pub fn app_spec(initial: HaltaState) -> App<HaltaState> {
    let spec = AppSpec::<HaltaState> {
        min_size: Some((860.0, 560.0)),
        scenes: &[
            ("simulator", scene_simulator),
            ("accepted", scene_accepted),
            ("2tape", scene_two_tape),
            ("big", scene_big_mtu),
        ],
        setup: Some(|s, waker| s.set_waker(waker)),
        poll: Some(poll),
        on_key: Some(on_key),
        ..AppSpec::without_init(
            "Halta — Simulador de Máquinas de Turing",
            (1280.0, 820.0),
            view,
        )
    };
    App::new(spec).with_state(initial)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run_desktop() {
    let initial = load_initial_state_from_args();
    app_spec(initial).run();
}

#[cfg_attr(target_arch = "wasm32", wasm_bindgen::prelude::wasm_bindgen(start))]
#[cfg(target_arch = "wasm32")]
pub fn start() {
    app_spec(HaltaState::default_demo()).run();
}

#[cfg(test)]
mod tests {
    use super::*;
    use rune::{Env, Runtime};

    #[test]
    fn headless_runtime_renders_editor_and_steps_simulator() {
        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut rt = Runtime::new(HaltaState::default_demo(), view, (1280.0, 820.0), env);
        rt.frame(0.0);
        assert!(rt.find("halta-graph-canvas").is_some());
        assert!(rt.find("mode-sim").is_some());

        // Click "Simulador" button to open the simulator dock.
        let (x, y) = rt.find("mode-sim").unwrap();
        rt.pointer_down(x, y);
        rt.pointer_up(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.mode, AppMode::Simulator);
        assert!(rt.find("halta-simulator-dock").is_some());

        // Click "Passo (F10)" twice and verify simulator progresses.
        let (sx, sy) = rt.find("sim-step").unwrap();
        rt.pointer_down(sx, sy);
        rt.pointer_up(sx, sy);
        rt.frame(2.0 / 60.0);
        assert!(rt.state.sim.session.is_some());

        rt.pointer_down(sx, sy);
        rt.pointer_up(sx, sy);
        rt.frame(3.0 / 60.0);
        assert_eq!(rt.state.sim.steps_taken, 1);
    }

    #[test]
    fn big_mtu_pan_and_zoom_updates_live_camera_fast() {
        let mut initial = HaltaState::default_demo();
        scene_big_mtu(&mut initial);
        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut rt = Runtime::new(initial, view, (1280.0, 820.0), env);
        rt.frame(0.0);

        // At 25% fit zoom on the 141-transition MTU, LOD culls transition labels.
        assert!(!rt.state.canvas.show_detail_labels());
        assert!(rt.find("t-lbl-0").is_none());

        // Measure 20 pan frames while zoomed out (LOD active)
        let t_pan_lod = std::time::Instant::now();
        rt.pointer_down(100.0, 100.0);
        for i in 1..=20 {
            rt.pointer_move(100.0 + i as f32 * 5.0, 100.0 + i as f32 * 3.0);
            rt.frame(i as f64 / 60.0);
        }
        rt.pointer_up(200.0, 160.0);
        rt.frame(21.0 / 60.0);
        let pan_lod_ms = t_pan_lod.elapsed().as_secs_f64() * 1000.0 / 20.0;

        // Zoom in past EDGE_LABEL_MIN_ZOOM (0.48) and verify labels reappear automatically.
        let t0 = std::time::Instant::now();
        for i in 1..=10 {
            rt.wheel_event(
                rune::WheelEvent::new(0.0, -12.0)
                    .at(640.0, 300.0)
                    .precise(true),
            );
            rt.frame((21 + i) as f64 / 60.0);
        }
        let zoom_ms = t0.elapsed().as_secs_f64() * 1000.0 / 10.0;

        assert!(rt.state.canvas.show_detail_labels());
        assert!(rt.find("t-lbl-0").is_some());

        eprintln!(
            "big_mtu LOD (debug): pan_zoomed_out={pan_lod_ms:.2} ms/frame, zoom_across_lod={zoom_ms:.2} ms/frame"
        );
        assert_eq!(rt.state.canvas.live_zoom.get(), rt.state.canvas.viewport.zoom);
    }
}
