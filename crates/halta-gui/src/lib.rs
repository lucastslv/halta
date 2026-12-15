//! Halta GUI — Desktop & WebAssembly Turing Machine Editor & Simulator powered by Rune.

pub mod canvas;
pub mod icons;
pub mod state;
pub mod theme;
pub mod views;

use rune::{App, AppSpec};
#[cfg(not(target_arch = "wasm32"))]
use rune::Titlebar;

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
            match DocumentModel::load_file_project(&path) {
                Ok((doc, tests, view)) => {
                    return HaltaState::from_loaded_project(doc, tests, view);
                }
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
    s.load_example("tm_2tape_copy.jff", COPY_2TAPE, &["101", ""]);
    s.mode = AppMode::Simulator;
    s.sim.start_or_reset(&s.doc.machine, &s.doc.sim_config);
    s.sim.step_once(&s.doc.machine, &s.doc.sim_config);
    s.sim.step_once(&s.doc.machine, &s.doc.sim_config);
}

fn scene_inspector(s: &mut HaltaState) {
    s.show_inspector = true;
    s.inspector.tab = crate::views::inspector::InspectorTab::Inspector;
    s.select_entity(crate::canvas::view::Selection::Transition(0));
}

fn scene_analysis(s: &mut HaltaState) {
    const NDTM: &str = include_str!("../../../tests/fixtures/tm_1tape_ndtm.jff");
    s.load_example("tm_1tape_ndtm.jff", NDTM, &["abba"]);
    s.show_inspector = true;
    s.inspector.tab = crate::views::inspector::InspectorTab::Analysis;
}

fn scene_config(s: &mut HaltaState) {
    s.show_inspector = true;
    s.inspector.tab = crate::views::inspector::InspectorTab::Config;
}

fn scene_batch(s: &mut HaltaState) {
    s.mode = AppMode::MultipleRun;
    s.batch.set_cases(1, &[&["ab"], &["aabb"], &["aab"], &["aaabbb"], &[""]]);
    s.batch.run_all_sync(&s.doc.machine, &s.doc.sim_config);
}

fn scene_menu(s: &mut HaltaState) {
    s.open_menu = Some(crate::views::app::MenuId::File);
}

fn scene_about(s: &mut HaltaState) {
    s.show_about_modal = true;
}

fn scene_prefs(s: &mut HaltaState) {
    s.show_preferences_modal = true;
}

pub fn app_spec(initial: HaltaState) -> App<HaltaState> {
    let spec = AppSpec::<HaltaState> {
        min_size: Some((860.0, 560.0)),
        scenes: &[
            ("simulator", scene_simulator),
            ("accepted", scene_accepted),
            ("2tape", scene_two_tape),
            ("inspector", scene_inspector),
            ("analysis", scene_analysis),
            ("config", scene_config),
            ("batch", scene_batch),
            ("menu", scene_menu),
            ("prefs", scene_prefs),
            ("about", scene_about),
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
    let app = App::new(spec);
    #[cfg(not(target_arch = "wasm32"))]
    let app = app.titlebar(Titlebar::new(32.0).own_frame(true));
    app.with_state(initial)
}

#[cfg(not(target_arch = "wasm32"))]
pub fn run_desktop() {
    rune::set_app_id("halta");
    if let Err(err) = rune::set_app_icon(crate::icons::LOGO_256_PNG) {
        eprintln!("warning: failed to set app icon: {err}");
    }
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
        use halta::turing::{
            BLANK, Direction, ReadPattern, TapeOperation, Transition, TuringMachine, WriteAction,
        };

        // Build a synthetic wide 30-state, 90-transition machine to exercise LOD at fit zoom.
        let mut machine = TuringMachine::new(2).unwrap();
        let mut ids = Vec::new();
        for i in 0..30 {
            let col = (i % 6) as f64;
            let row = (i / 6) as f64;
            ids.push(machine.create_state_at(col * 500.0, row * 400.0));
        }
        let _ = machine.set_initial_state(ids[0]);
        let _ = machine.add_final_state(ids[29]);
        for i in 0..29 {
            for sym in ['0', '1', BLANK] {
                let ops = vec![
                    TapeOperation::new(ReadPattern::Exact(sym), WriteAction::Literal(sym), Direction::Right),
                    TapeOperation::new(ReadPattern::Wildcard, WriteAction::Keep, Direction::Stay),
                ];
                let _ = machine.add_transition(Transition::new(ids[i], ids[i + 1], ops));
            }
        }

        let doc = crate::state::document::DocumentModel::from_machine(machine, None);
        let mut initial = HaltaState::from_document(doc);
        initial.canvas.canvas_size = crate::canvas::geometry::Vec2::new(1280.0, 740.0);
        initial.canvas.fit_to_machine(&initial.doc.machine);

        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut rt = Runtime::new(initial, view, (1280.0, 820.0), env);
        rt.frame(0.0);

        // At fit zoom (< 48%) on the large machine, LOD culls transition labels.
        assert!(!rt.state.canvas.show_detail_labels());
        assert!(rt.find("t-lbl-0").is_none());

        // Zoom in past EDGE_LABEL_MIN_ZOOM (0.48) and verify labels reappear automatically.
        for i in 1..=12 {
            rt.wheel_event(
                rune::WheelEvent::new(0.0, 12.0)
                    .at(640.0, 300.0)
                    .precise(true),
            );
            rt.frame(i as f64 / 60.0);
        }

        assert!(rt.state.canvas.show_detail_labels());
        assert!(rt.find("t-lbl-0").is_some());
        assert_eq!(rt.state.canvas.live_zoom.get(), rt.state.canvas.viewport.zoom);
    }

    #[test]
    fn inspector_edits_state_and_transition_and_validates() {
        use crate::canvas::view::Selection;
        use crate::views::inspector::InspectorTab;
        use halta::turing::Direction;

        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        // Select state 0 before first frame so Inspector opens State editor, then edit & Apply.
        let mut initial = HaltaState::default_demo();
        let s0 = initial.doc.machine.states().next().unwrap().id;
        initial.select_entity(Selection::State(s0));

        let mut rt = Runtime::new(initial, view, (1280.0, 820.0), env);
        rt.frame(0.0);

        // Inspector is visible by default with State editor.
        assert!(rt.find("halta-inspector-panel").is_some());
        assert!(rt.find("insp-st-apply").is_some());

        rt.state.inspector.state_name = rune::TextEdit::new("start");
        rt.state.inspector.state_label = rune::TextEdit::new("inicio");
        let (ax, ay) = rt.find("insp-st-apply").unwrap();
        rt.pointer_down(ax, ay);
        rt.pointer_up(ax, ay);
        rt.frame(1.0 / 60.0);

        assert_eq!(rt.state.doc.machine.state_name(s0), Some("start"));
        assert_eq!(
            rt.state.doc.machine.state(s0).unwrap().label.as_deref(),
            Some("inicio")
        );

        // Click outgoing transition 0 in the State Inspector to jump into Transition editor.
        let (ox, oy) = rt.find("insp-out-0").unwrap();
        rt.pointer_down(ox, oy);
        rt.pointer_up(ox, oy);
        rt.frame(2.0 / 60.0);
        assert!(rt.find("insp-tr-apply").is_some());

        // Test invalid pattern error, then apply a valid direction change.
        rt.state.inspector.trans_reads[0] = rune::TextEdit::new("abc");
        let (tx_x, tx_y) = rt.find("insp-tr-apply").unwrap();
        rt.pointer_down(tx_x, tx_y);
        rt.pointer_up(tx_x, tx_y);
        rt.frame(3.0 / 60.0);
        assert!(rt.state.inspector.error_msg.is_some());
        assert!(rt.find("insp-error").is_some());

        // Fix read pattern and click Direction Left ("qd-l-0") + Apply.
        rt.state.inspector.trans_reads[0] = rune::TextEdit::new("a");
        let (lx, ly) = rt.find("qd-l-0").unwrap();
        rt.pointer_down(lx, ly);
        rt.pointer_up(lx, ly);
        rt.frame(4.0 / 60.0);
        assert_eq!(rt.state.inspector.trans_dirs[0], Direction::Left);

        let (tx_x, tx_y) = rt.find("insp-tr-apply").unwrap();
        rt.pointer_down(tx_x, tx_y);
        rt.pointer_up(tx_x, tx_y);
        rt.frame(5.0 / 60.0);
        assert!(rt.state.inspector.error_msg.is_none());
        assert_eq!(
            rt.state.doc.machine.transitions()[0].operations[0].direction,
            Direction::Left
        );

        // Switch tabs: Analysis -> Config -> Trace.
        let (an_x, an_y) = rt.find("tab-analysis").unwrap();
        rt.pointer_down(an_x, an_y);
        rt.pointer_up(an_x, an_y);
        rt.frame(6.0 / 60.0);
        assert_eq!(rt.state.inspector.tab, InspectorTab::Analysis);

        let (cf_x, cf_y) = rt.find("tab-config").unwrap();
        rt.pointer_down(cf_x, cf_y);
        rt.pointer_up(cf_x, cf_y);
        rt.frame(7.0 / 60.0);
        assert_eq!(rt.state.inspector.tab, InspectorTab::Config);

        // Toggle accept_by_halting and apply max_steps limit.
        let prev_halt = rt.state.doc.sim_config.accept_by_halting;
        let (hx, hy) = rt.find("cfg-acc-halt").unwrap();
        rt.pointer_down(hx, hy);
        rt.pointer_up(hx, hy);
        rt.frame(8.0 / 60.0);
        assert_eq!(rt.state.doc.sim_config.accept_by_halting, !prev_halt);

        rt.state.inspector.cfg_max_steps = rune::TextEdit::new("500");
        let (lx, ly) = rt.find("cfg-apply-limits").unwrap();
        rt.pointer_down(lx, ly);
        rt.pointer_up(lx, ly);
        rt.frame(9.0 / 60.0);
        assert_eq!(rt.state.doc.sim_config.max_steps, 500);

        // Run fast simulation and check Trace tab renders steps.
        rt.state.sim.set_inputs(&["aabb"]);
        rt.state
            .sim
            .run_fast_now(&rt.state.doc.machine, &rt.state.doc.sim_config);
        let (tr_x, tr_y) = rt.find("tab-trace").unwrap();
        rt.pointer_down(tr_x, tr_y);
        rt.pointer_up(tr_x, tr_y);
        rt.frame(10.0 / 60.0);
        assert_eq!(rt.state.inspector.tab, InspectorTab::Trace);
        assert!(rt.find("insp-trace-row-0").is_some());
    }

    #[test]
    fn multiple_run_executes_batch_and_jumps_to_debugger() {
        use halta::turing::RunOutcome;

        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut initial = HaltaState::default_demo();
        let imported = initial.batch.import_str(1, "ab\naabb\naab\n");
        assert_eq!(imported, 3);

        let mut rt = Runtime::new(initial, view, (1280.0, 820.0), env);
        rt.frame(0.0);

        // Switch to Multiple Run mode via toolbar button.
        let (bx, by) = rt.find("mode-batch").unwrap();
        rt.pointer_down(bx, by);
        rt.pointer_up(bx, by);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.mode, AppMode::MultipleRun);
        assert!(rt.find("halta-batch-dock").is_some());

        // Click "Executar Todos".
        let (rx, ry) = rt.find("batch-run-all").unwrap();
        rt.pointer_down(rx, ry);
        rt.pointer_up(rx, ry);
        rt.frame(2.0 / 60.0);

        assert_eq!(
            rt.state.batch.rows[0].result.as_ref().unwrap().result.outcome,
            RunOutcome::Accepted
        );
        assert_eq!(
            rt.state.batch.rows[1].result.as_ref().unwrap().result.outcome,
            RunOutcome::Accepted
        );
        assert_eq!(
            rt.state.batch.rows[2].result.as_ref().unwrap().result.outcome,
            RunOutcome::Rejected
        );
        assert_eq!(rt.state.batch.summary_counts(), (2, 1, 0));

        // Add a row, then remove it.
        let (ax, ay) = rt.find("batch-add-row").unwrap();
        rt.pointer_down(ax, ay);
        rt.pointer_up(ax, ay);
        rt.frame(3.0 / 60.0);
        assert_eq!(rt.state.batch.rows.len(), 4);

        let (dx, dy) = rt.find("batch-del-3").unwrap();
        rt.pointer_down(dx, dy);
        rt.pointer_up(dx, dy);
        rt.frame(4.0 / 60.0);
        assert_eq!(rt.state.batch.rows.len(), 3);

        // Click "Depurar" on row 1 ("aabb") and verify jump into Simulator.
        let (dbg_x, dbg_y) = rt.find("batch-debug-1").unwrap();
        rt.pointer_down(dbg_x, dbg_y);
        rt.pointer_up(dbg_x, dbg_y);
        rt.frame(5.0 / 60.0);

        assert_eq!(rt.state.mode, AppMode::Simulator);
        assert_eq!(rt.state.sim.tape_inputs[0].text, "aabb");
        assert!(rt.state.sim.session.is_some());
    }

    #[test]
    fn resizable_dividers_and_direct_disk_save() {
        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let tmp_path = std::env::temp_dir().join("halta_direct_save_test.jff");
        let _ = std::fs::remove_file(&tmp_path);

        let mut doc = crate::state::document::DocumentModel::new_empty(1);
        doc.file_path = Some(tmp_path.clone());
        let mut initial = HaltaState::from_disk_document(doc);
        initial.mode = AppMode::Simulator;
        initial.doc.mutate(|m| {
            m.create_state_at(320.0, 200.0);
        });
        assert!(initial.doc.dirty);

        let mut rt = Runtime::new(initial, view, (1280.0, 820.0), env);
        rt.frame(0.0);

        // Drag Inspector vertical divider 60px to the left -> width increases 310 -> 370.
        let (ix, iy) = rt.find("halta-insp-resizer").unwrap();
        rt.pointer_down(ix, iy);
        rt.pointer_move(ix - 60.0, iy);
        rt.pointer_up(ix - 60.0, iy);
        rt.frame(1.0 / 60.0);
        assert!((rt.state.inspector_width - 370.0).abs() < 1.5);

        // Drag Dock horizontal divider 50px upward -> height increases 250 -> 300.
        let (dx, dy) = rt.find("halta-dock-resizer").unwrap();
        rt.pointer_down(dx, dy);
        rt.pointer_move(dx, dy - 50.0);
        rt.pointer_up(dx, dy - 50.0);
        rt.frame(2.0 / 60.0);
        assert!((rt.state.dock_height - 300.0).abs() < 1.5);

        // Open "Arquivo" -> "Salvar" -> writes directly to tmp_path without opening Save As dialog.
        let (fx, fy) = rt.find("menu-file").unwrap();
        rt.pointer_down(fx, fy);
        rt.pointer_up(fx, fy);
        rt.frame(3.0 / 60.0);

        let (sx, sy) = rt.find("mi-save").unwrap();
        rt.pointer_down(sx, sy);
        rt.pointer_up(sx, sy);
        rt.frame(4.0 / 60.0);

        assert!(!rt.state.doc.dirty);
        assert!(tmp_path.exists());
        let reloaded = crate::state::document::DocumentModel::load_file(&tmp_path).unwrap();
        assert_eq!(reloaded.machine.state_count(), 2);
        let _ = std::fs::remove_file(&tmp_path);
    }

    #[test]
    fn title_menu_bar_opens_dropdowns_and_triggers_actions() {
        use crate::views::app::MenuId;

        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut rt = Runtime::new(HaltaState::default_demo(), view, (1280.0, 820.0), env);
        rt.frame(0.0);

        assert!(rt.find("halta-titlebar").is_some());
        assert!(rt.find("halta-menubar").is_some());
        assert!(rt.find("titlebar-doc-title").is_some());

        // Open File menu, hover across Edit -> Simulate -> File, and load 2-tape example.
        let (fx, fy) = rt.find("menu-file").unwrap();
        let (edx, edy) = rt.find("menu-edit").unwrap();
        let (smx, smy) = rt.find("menu-sim").unwrap();

        rt.pointer_down(fx, fy);
        rt.pointer_up(fx, fy);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.open_menu, Some(MenuId::File));
        assert!(rt.find("halta-menu-dropdown-file").is_some());

        // Hovering another top-level menu while one is open immediately switches the dropdown
        // with zero slide/spring animation.
        rt.pointer_move(edx, edy);
        rt.frame(2.0 / 60.0);
        assert_eq!(rt.state.open_menu, Some(MenuId::Edit));
        assert!(rt.find("halta-menu-dropdown-edit").is_some());
        assert!(rt.find("mi-undo").is_some());

        rt.pointer_move(smx, smy);
        rt.frame(3.0 / 60.0);
        assert_eq!(rt.state.open_menu, Some(MenuId::Simulate));
        assert!(rt.find("halta-menu-dropdown-sim").is_some());
        assert!(rt.find("mi-sim-step").is_some());

        // Hover back to File and click the 2-tape copy example.
        rt.pointer_move(fx, fy);
        rt.frame(4.0 / 60.0);
        assert_eq!(rt.state.open_menu, Some(MenuId::File));

        let (ex, ey) = rt.find("ex-2tape").unwrap();
        rt.pointer_down(ex, ey);
        rt.pointer_up(ex, ey);
        rt.frame(5.0 / 60.0);
        assert_eq!(rt.state.open_menu, None);
        assert_eq!(rt.state.doc.machine.tape_count(), 2);

        // Open Help menu -> About dialog -> close it.
        let (hx, hy) = rt.find("menu-help").unwrap();
        rt.pointer_down(hx, hy);
        rt.pointer_up(hx, hy);
        rt.frame(6.0 / 60.0);
        assert_eq!(rt.state.open_menu, Some(MenuId::Help));

        let (abx, aby) = rt.find("mi-about").unwrap();
        rt.pointer_down(abx, aby);
        rt.pointer_up(abx, aby);
        rt.frame(7.0 / 60.0);
        assert!(rt.state.show_about_modal);
        assert!(rt.find("about-dialog").is_some());

        let (okx, oky) = rt.find("about-ok").unwrap();
        rt.pointer_down(okx, oky);
        rt.pointer_up(okx, oky);
        rt.frame(8.0 / 60.0);
        assert!(!rt.state.show_about_modal);

        // Clicking inside the workspace body dismisses an open menu.
        rt.pointer_down(fx, fy);
        rt.pointer_up(fx, fy);
        rt.frame(9.0 / 60.0);
        assert_eq!(rt.state.open_menu, Some(MenuId::File));

        let (cx, cy) = rt.find("halta-graph-canvas").unwrap();
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(10.0 / 60.0);
        assert_eq!(rt.state.open_menu, None);
    }

    #[test]
    fn pan_release_restores_default_cursor() {
        use crate::canvas::view::Selection;
        use rune::Cursor;

        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut initial = HaltaState::default_demo();
        let s0 = initial.doc.machine.states().next().unwrap().id;
        initial.select_entity(Selection::State(s0));

        let mut rt = Runtime::new(initial, view, (1280.0, 820.0), env);
        rt.frame(0.0);

        // Pan from an empty spot on the canvas while a state was previously selected.
        let (x, y) = (120.0, 140.0);
        rt.pointer_move(x, y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.cursor(), Cursor::Default);

        rt.pointer_down(x, y);
        rt.pointer_move(x + 40.0, y + 25.0);
        rt.frame(2.0 / 60.0);
        assert_eq!(rt.cursor(), Cursor::Grabbing);

        rt.pointer_up(x + 40.0, y + 25.0);
        rt.frame(3.0 / 60.0);
        assert_eq!(rt.cursor(), Cursor::Default);
    }

    #[test]
    fn adding_state_note_or_transition_switches_to_inspector_tab() {
        use crate::canvas::view::{EditorTool, Selection};
        use crate::views::inspector::InspectorTab;

        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut initial = HaltaState::default_demo();
        initial.inspector.tab = InspectorTab::Analysis;
        initial.show_inspector = false;

        let mut rt = Runtime::new(initial, view, (1280.0, 820.0), env);
        rt.frame(0.0);

        // 1. Add a state -> opens Inspector panel on the Inspector tab.
        let (ts_x, ts_y) = rt.find("tool-state").unwrap();
        rt.pointer_down(ts_x, ts_y);
        rt.pointer_up(ts_x, ts_y);
        rt.frame(1.0 / 60.0);
        assert_eq!(rt.state.canvas.tool, EditorTool::AddState);

        rt.pointer_down(140.0, 180.0);
        rt.pointer_up(140.0, 180.0);
        rt.frame(2.0 / 60.0);
        assert!(rt.state.show_inspector);
        assert_eq!(rt.state.inspector.tab, InspectorTab::Inspector);
        assert!(matches!(rt.state.canvas.selection, Selection::State(_)));

        // 2. Switch to Config tab, then add a note -> jumps back to Inspector tab.
        let (cf_x, cf_y) = rt.find("tab-config").unwrap();
        rt.pointer_down(cf_x, cf_y);
        rt.pointer_up(cf_x, cf_y);
        rt.frame(3.0 / 60.0);
        assert_eq!(rt.state.inspector.tab, InspectorTab::Config);

        let (tn_x, tn_y) = rt.find("tool-note").unwrap();
        rt.pointer_down(tn_x, tn_y);
        rt.pointer_up(tn_x, tn_y);
        rt.frame(4.0 / 60.0);

        rt.pointer_down(180.0, 240.0);
        rt.pointer_up(180.0, 240.0);
        rt.frame(5.0 / 60.0);
        assert_eq!(rt.state.inspector.tab, InspectorTab::Inspector);
        assert!(matches!(rt.state.canvas.selection, Selection::Note(_)));

        // 3. Switch to Trace tab, then add a transition -> jumps back to Inspector tab.
        let (tr_x, tr_y) = rt.find("tab-trace").unwrap();
        rt.pointer_down(tr_x, tr_y);
        rt.pointer_up(tr_x, tr_y);
        rt.frame(6.0 / 60.0);
        assert_eq!(rt.state.inspector.tab, InspectorTab::Trace);

        let (tt_x, tt_y) = rt.find("tool-trans").unwrap();
        rt.pointer_down(tt_x, tt_y);
        rt.pointer_up(tt_x, tt_y);
        rt.frame(7.0 / 60.0);

        let (q0_x, q0_y) = rt.find("st-0").unwrap();
        let (q1_x, q1_y) = rt.find("st-1").unwrap();
        rt.pointer_down(q0_x, q0_y);
        rt.pointer_up(q0_x, q0_y);
        rt.frame(8.0 / 60.0);
        rt.pointer_down(q1_x, q1_y);
        rt.pointer_up(q1_x, q1_y);
        rt.frame(9.0 / 60.0);
        assert_eq!(rt.state.inspector.tab, InspectorTab::Inspector);
        assert!(matches!(rt.state.canvas.selection, Selection::Transition(_)));
    }

    #[test]
    fn right_click_opens_context_menu_without_panning() {
        use rune::{Cursor, PointerButton};

        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut rt = Runtime::new(HaltaState::default_demo(), view, (1280.0, 820.0), env);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);

        let before = rt.state.canvas.viewport.offset;
        let (x, y) = (180.0, 200.0);
        rt.button_down(x, y, PointerButton::Secondary);
        rt.pointer_move(x + 25.0, y + 18.0);
        rt.frame(2.0 / 60.0);

        assert_eq!(rt.state.canvas.viewport.offset, before);
        assert_eq!(rt.cursor(), Cursor::Default);

        rt.button_up(x + 25.0, y + 18.0, PointerButton::Secondary);
        rt.frame(3.0 / 60.0);

        assert_eq!(rt.state.canvas.viewport.offset, before);
        assert!(rt.state.canvas.context_menu.is_some());
        assert!(rt.find("canvas-context-menu").is_some());

        // Dismiss context menu by clicking outside, then verify middle-button drag still pans.
        rt.pointer_down(120.0, 120.0);
        rt.pointer_up(120.0, 120.0);
        rt.frame(4.0 / 60.0);
        assert!(rt.state.canvas.context_menu.is_none());

        rt.button_down(x, y, PointerButton::Middle);
        rt.pointer_move(x + 30.0, y + 20.0);
        rt.frame(5.0 / 60.0);
        assert_eq!(rt.cursor(), Cursor::Grabbing);
        rt.button_up(x + 30.0, y + 20.0, PointerButton::Middle);
        rt.frame(6.0 / 60.0);
        assert_eq!(rt.cursor(), Cursor::Default);
        assert!((rt.state.canvas.viewport.offset.x - (before.x + 30.0)).abs() < 1e-3);
        assert!((rt.state.canvas.viewport.offset.y - (before.y + 20.0)).abs() < 1e-3);
    }

    #[test]
    fn preferences_modal_controls_zoom_direction_and_lod() {
        use crate::state::preferences::{DEFAULT_ZOOM_SENSITIVITY_PCT, MAX_ZOOM_SENSITIVITY_PCT};

        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut rt = Runtime::new(HaltaState::default_demo(), view, (1280.0, 820.0), env);
        rt.frame(0.0);
        rt.frame(1.0 / 60.0);

        // Default: wheel UP (dy > 0 in Rune) zooms IN.
        let z0 = rt.state.canvas.viewport.zoom;
        rt.wheel_event(rune::WheelEvent::new(0.0, 12.0).at(400.0, 300.0).precise(true));
        rt.frame(2.0 / 60.0);
        let z1 = rt.state.canvas.viewport.zoom;
        assert!(z1 > z0, "wheel up should zoom in by default ({z0} -> {z1})");

        // Open Arquivo -> Preferências...
        let (fx, fy) = rt.find("menu-file").unwrap();
        rt.pointer_down(fx, fy);
        rt.pointer_up(fx, fy);
        rt.frame(3.0 / 60.0);

        let (px, py) = rt.find("mi-prefs").unwrap();
        rt.pointer_down(px, py);
        rt.pointer_up(px, py);
        rt.frame(4.0 / 60.0);
        assert!(rt.state.show_preferences_modal);
        assert!(rt.find("prefs-dialog").is_some());

        // Toggle invert scroll zoom + drag zoom sensitivity slider to max + disable LOD culling.
        let (ix, iy) = rt.find("prefs-invert-zoom").unwrap();
        rt.pointer_down(ix, iy);
        rt.pointer_up(ix, iy);
        rt.frame(5.0 / 60.0);
        assert!(rt.state.prefs.invert_zoom_scroll);

        let (sx, sy) = rt.find("prefs-zoom-slider").unwrap();
        rt.pointer_down(sx, sy);
        rt.pointer_move(sx + 200.0, sy);
        rt.pointer_up(sx + 200.0, sy);
        rt.frame(6.0 / 60.0);
        assert_eq!(rt.state.prefs.zoom_sensitivity_pct, MAX_ZOOM_SENSITIVITY_PCT);

        let (lx, ly) = rt.find("prefs-lod").unwrap();
        rt.pointer_down(lx, ly);
        rt.pointer_up(lx, ly);
        rt.frame(7.0 / 60.0);
        assert!(!rt.state.prefs.hide_labels_at_low_zoom);
        assert!(!rt.state.canvas.hide_labels_at_low_zoom);

        // Close modal and verify wheel UP now zooms OUT by the max slider factor (1.30).
        let (cx, cy) = rt.find("prefs-close").unwrap();
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(8.0 / 60.0);
        assert!(!rt.state.show_preferences_modal);

        let before_inv = rt.state.canvas.viewport.zoom;
        let expected_factor = rt.state.prefs.zoom_factor();
        rt.wheel_event(rune::WheelEvent::new(0.0, 12.0).at(400.0, 300.0).precise(true));
        rt.frame(9.0 / 60.0);
        let after_inv = rt.state.canvas.viewport.zoom;
        assert!(
            after_inv < before_inv,
            "inverted wheel up should zoom out ({before_inv} -> {after_inv})"
        );
        assert!(((before_inv / after_inv) - expected_factor).abs() < 1e-3);

        // Even at low zoom (< 48%), labels remain visible when LOD is disabled.
        rt.state.canvas.viewport.zoom = 0.30;
        assert!(rt.state.canvas.show_detail_labels());

        // Re-open preferences and verify "Restaurar Padrões" resets sensitivity and invert flag.
        rt.pointer_down(fx, fy);
        rt.pointer_up(fx, fy);
        rt.frame(10.0 / 60.0);
        let (px, py) = rt.find("mi-prefs").unwrap();
        rt.pointer_down(px, py);
        rt.pointer_up(px, py);
        rt.frame(11.0 / 60.0);

        let (rx, ry) = rt.find("prefs-reset").unwrap();
        rt.pointer_down(rx, ry);
        rt.pointer_up(rx, ry);
        rt.frame(12.0 / 60.0);
        assert!(!rt.state.prefs.invert_zoom_scroll);
        assert_eq!(rt.state.prefs.zoom_sensitivity_pct, DEFAULT_ZOOM_SENSITIVITY_PCT);
    }

    #[test]
    fn embedded_halta_logo_decodes_and_sets_app_icon() {
        assert!(crate::icons::halta_logo_small().is_some());
        assert!(crate::icons::halta_logo_large().is_some());
        assert!(crate::icons::halta_wordmark().is_some());
        assert!(rune::set_app_icon(crate::icons::LOGO_256_PNG).is_ok());
    }

    #[test]
    fn halta_project_restores_config_meta_tests_view_and_exports_jff_non_destructively() {
        use crate::state::document::DocumentModel;
        use halta::project::{ExpectedOutcome, ProjectFormat};

        let fixture = std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../tests/fixtures/tm_2tape_copy.halta");
        let (doc, tests, saved_view) = DocumentModel::load_file_project(&fixture).unwrap();
        assert_eq!(doc.format, ProjectFormat::Halta);
        assert_eq!(doc.meta.title.as_deref(), Some("Cópia em 2 fitas"));
        assert_eq!(doc.sim_config.max_steps, 5000);
        assert_eq!(tests.len(), 3);
        assert!(saved_view.is_some());

        let tmp_halta = std::env::temp_dir().join("halta_gui_roundtrip.halta");
        let tmp_jff = std::env::temp_dir().join("halta_gui_export.jff");

        let mut state = HaltaState::from_loaded_project(doc, tests, saved_view);
        state.saved_disk_path = Some(tmp_halta.clone());
        state.doc.file_path = Some(tmp_halta.clone());

        // Camera and embedded batch tests were restored.
        assert!((state.canvas.viewport.zoom - 1.15).abs() < 1e-3);
        assert_eq!(state.batch.rows.len(), 3);
        assert_eq!(state.batch.rows[0].expected, Some(ExpectedOutcome::Accepted));

        // Running embedded tests evaluates assertions cleanly.
        state
            .batch
            .run_all_sync(&state.doc.machine, &state.doc.sim_config);
        assert_eq!(state.batch.assertion_counts(), (3, 0));

        // Export to JFLAP (.jff) writes valid XML with warnings and does NOT mutate open `.halta`.
        let warnings = state.export_jff_to_path(&tmp_jff).unwrap();
        assert!(!warnings.is_empty());
        assert_eq!(state.doc.format, ProjectFormat::Halta);
        assert_eq!(state.saved_disk_path.as_deref(), Some(tmp_halta.as_path()));
        let exported_xml = std::fs::read_to_string(&tmp_jff).unwrap();
        assert!(exported_xml.contains("<controlx>191</controlx>"));
        assert!(exported_xml.contains("<controly>92</controly>"));

        // Direct save via Arquivo -> Salvar preserves `.halta` JSON format, tests, config, meta, and camera.
        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut rt = Runtime::new(state, view, (1280.0, 820.0), env);
        rt.frame(0.0);
        rt.state
            .doc
            .update_meta(|m| m.author = Some("GuiTest".to_string()));
        assert!(rt.state.doc.dirty);

        let (fx, fy) = rt.find("menu-file").unwrap();
        rt.pointer_down(fx, fy);
        rt.pointer_up(fx, fy);
        rt.frame(1.0 / 60.0);
        assert!(rt.find("mi-export-jff").is_some());

        let (sx, sy) = rt.find("mi-save").unwrap();
        rt.pointer_down(sx, sy);
        rt.pointer_up(sx, sy);
        rt.frame(2.0 / 60.0);
        assert!(!rt.state.doc.dirty);

        let saved_json = std::fs::read_to_string(&tmp_halta).unwrap();
        let (reloaded, reloaded_fmt) = halta::project::load_str(&saved_json, None).unwrap();
        assert_eq!(reloaded_fmt, ProjectFormat::Halta);
        assert_eq!(reloaded.meta.author.as_deref(), Some("GuiTest"));
        assert_eq!(reloaded.tests.len(), 3);
        assert_eq!(reloaded.simulation.max_steps, 5000);
        assert!(reloaded.view.is_some());

        let _ = std::fs::remove_file(&tmp_halta);
        let _ = std::fs::remove_file(&tmp_jff);
    }

    #[test]
    fn simulator_close_button_returns_to_editor_and_stops_play() {
        let mut state = HaltaState::default_demo();
        scene_simulator(&mut state);
        state.sim.is_playing = true;
        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut rt = Runtime::new(state, view, (1280.0, 820.0), env);
        rt.frame(0.0);

        let (cx, cy) = rt.find("sim-close").expect("sim-close button should exist");
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(1.0 / 60.0);

        assert_eq!(rt.state.mode, AppMode::Editor);
        assert!(!rt.state.sim.is_playing);
        assert!(rt.find("sim-close").is_none());
    }

    #[test]
    fn batch_close_button_returns_to_editor() {
        let mut state = HaltaState::default_demo();
        scene_batch(&mut state);
        let env = Env {
            system_dark: false,
            scale: 1.0,
        };
        let mut rt = Runtime::new(state, view, (1280.0, 820.0), env);
        rt.frame(0.0);

        let (cx, cy) = rt.find("batch-close").expect("batch-close button should exist");
        rt.pointer_down(cx, cy);
        rt.pointer_up(cx, cy);
        rt.frame(1.0 / 60.0);

        assert_eq!(rt.state.mode, AppMode::Editor);
        assert!(rt.find("batch-close").is_none());
    }
}
