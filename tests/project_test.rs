//! Integration tests for native `.halta` (JSON v1) persistence, format auto-detection,
//! `.jff` export compatibility diagnostics, and CLI `run` / `batch` / `convert`.

use std::path::Path;
use std::process::Command;

use halta::project::{
    CanvasView, ExpectedOutcome, HaltaProject, JffExportWarning, ProjectError, ProjectFormat,
    ProjectMeta, TestCase, load_file, load_str, parse_halta_str, save_file, to_halta_string,
    to_string,
};
use halta::turing::{
    BLANK, Direction, ReadPattern, SimulationConfig, TapeOperation, Transition, TuringMachine,
    WriteAction,
};

const ALL_JFF_FIXTURES: &[&str] = &[
    "tests/fixtures/tm_1tape_anbn.jff",
    "tests/fixtures/tm_2tape_copy.jff",
    "tests/fixtures/tm_3tape_add.jff",
    "tests/fixtures/tm_1tape_ndtm.jff",
    "tests/fixtures/tm_1tape_patterns.jff",
    "tests/fixtures/tm_1tape_bb.jff",
    "tests/fixtures/tm_legacy_flat.jff",
];

#[test]
fn halta_round_trip_preserves_all_existing_jff_fixtures() {
    for path in ALL_JFF_FIXTURES {
        let (project, fmt) = load_file(path).unwrap_or_else(|e| panic!("load {path}: {e}"));
        assert_eq!(fmt, ProjectFormat::Jff);

        let halta_json = to_halta_string(&project).unwrap();
        assert!(
            !halta_json.contains(BLANK),
            "serialized .halta for {path} must never contain literal BLANK"
        );

        let (reloaded, reloaded_fmt) = load_str(&halta_json, None).unwrap();
        assert_eq!(reloaded_fmt, ProjectFormat::Halta);
        assert_eq!(project, reloaded, "round-trip mismatch for {path}");
    }
}

#[test]
fn halta_fixture_loads_full_project_and_round_trips() {
    let (project, fmt) = load_file("tests/fixtures/tm_2tape_copy.halta").unwrap();
    assert_eq!(fmt, ProjectFormat::Halta);
    assert_eq!(project.meta.title.as_deref(), Some("Cópia em 2 fitas"));
    assert_eq!(project.meta.author.as_deref(), Some("Halta"));
    assert_eq!(project.machine.tape_count(), 2);
    assert_eq!(project.simulation.max_steps, 5000);
    assert!(project.simulation.deduplicate_visited);
    assert_eq!(project.tests.len(), 3);
    assert_eq!(project.tests[0].expected, Some(ExpectedOutcome::Accepted));
    assert_eq!(
        project.tests[0].expected_outputs.as_deref(),
        Some(&["".to_string(), "101".to_string()][..])
    );
    assert_eq!(
        project.view,
        Some(CanvasView {
            pan: (32.5, 48.0),
            zoom: 1.15
        })
    );

    let serialized = to_halta_string(&project).unwrap();
    let reparsed = parse_halta_str(&serialized).unwrap();
    assert_eq!(project, reparsed);
}

#[test]
fn halta_supports_more_than_five_tapes_and_reports_jff_export_warnings() {
    let mut tm = TuringMachine::new(6).unwrap();
    let q0 = tm.create_state_at(10.0, 20.0);
    let q1 = tm.create_state_at(150.0, 20.0);
    tm.set_initial_state(q0).unwrap();
    tm.add_final_state(q1).unwrap();
    let ops = (0..6)
        .map(|_| TapeOperation::new(ReadPattern::Wildcard, WriteAction::Keep, Direction::Right))
        .collect();
    let mut tr = Transition::new(q0, q1, ops);
    tr.control_point = Some((80.75, 10.25));
    tm.add_transition(tr).unwrap();

    let project = HaltaProject {
        meta: ProjectMeta {
            title: Some("6-tape machine".to_string()),
            description: None,
            author: Some("Tester".to_string()),
        },
        machine: tm,
        simulation: SimulationConfig {
            accept_by_halting: true,
            ..SimulationConfig::default()
        },
        tests: vec![TestCase {
            name: Some("smoke".to_string()),
            comment: None,
            inputs: vec!["a".into(), "".into(), "".into(), "".into(), "".into(), "".into()],
            expected: Some(ExpectedOutcome::Accepted),
            expected_outputs: None,
        }],
        view: Some(CanvasView {
            pan: (12.0, -5.0),
            zoom: 0.9,
        }),
    };

    let json = to_halta_string(&project).unwrap();
    let reparsed = parse_halta_str(&json).unwrap();
    assert_eq!(project, reparsed);
    assert_eq!(
        reparsed.machine.transitions()[0].control_point,
        Some((80.75, 10.25))
    );

    let warnings = project.jff_export_warnings();
    assert!(warnings.contains(&JffExportWarning::TooManyTapesForJflap { tape_count: 6 }));
    assert!(warnings.contains(&JffExportWarning::CustomSimulationConfigOmitted));
    assert!(warnings.contains(&JffExportWarning::TestsOmitted { count: 1 }));
    assert!(warnings.contains(&JffExportWarning::MetadataOmitted));
    assert!(warnings.contains(&JffExportWarning::ViewOmitted));

    // Export to .jff still serializes valid integer control points.
    let xml = to_string(&project, ProjectFormat::Jff).unwrap();
    assert!(xml.contains("<controlx>81</controlx>"));
    assert!(xml.contains("<controly>10</controly>"));
}

#[test]
fn halta_rejects_invalid_version_format_and_structural_errors() {
    let wrong_format = r#"{"format":"other","version":1,"machine":{"tapes":1}}"#;
    assert!(matches!(
        parse_halta_str(wrong_format),
        Err(ProjectError::UnsupportedFormat(_))
    ));

    let future_version = r#"{"format":"halta","version":99,"machine":{"tapes":1}}"#;
    assert!(matches!(
        parse_halta_str(future_version),
        Err(ProjectError::UnsupportedVersion {
            found: 99,
            max_supported: 1
        })
    ));

    let zero_tapes = r#"{"format":"halta","version":1,"machine":{"tapes":0}}"#;
    assert!(matches!(
        parse_halta_str(zero_tapes),
        Err(ProjectError::InvalidTapeCount(0))
    ));

    let dup_state = r#"{
        "format": "halta",
        "version": 1,
        "machine": {
            "tapes": 1,
            "states": [{"id": 0}, {"id": 0}]
        }
    }"#;
    assert!(matches!(
        parse_halta_str(dup_state),
        Err(ProjectError::DuplicateStateId(0))
    ));

    let unknown_target = r#"{
        "format": "halta",
        "version": 1,
        "machine": {
            "tapes": 1,
            "states": [{"id": 0}],
            "transitions": [{"from": 0, "to": 9, "ops": [{"read": "a", "write": "a", "move": "R"}]}]
        }
    }"#;
    assert!(matches!(
        parse_halta_str(unknown_target),
        Err(ProjectError::UnknownStateId(9))
    ));

    let bad_test_arity = r#"{
        "format": "halta",
        "version": 1,
        "machine": {"tapes": 3, "states": [{"id": 0}], "initial": 0},
        "tests": [{"inputs": ["a", "b"]}]
    }"#;
    assert!(matches!(
        parse_halta_str(bad_test_arity),
        Err(ProjectError::TestInputArityMismatch {
            index: 1,
            expected: 3,
            actual: 2
        })
    ));

    let bad_view = r#"{
        "format": "halta",
        "version": 1,
        "machine": {"tapes": 1},
        "view": {"pan": [0.0, 0.0], "zoom": 0.0}
    }"#;
    assert!(matches!(
        parse_halta_str(bad_view),
        Err(ProjectError::InvalidView(_))
    ));
}

#[test]
fn auto_detect_works_with_bom_and_extension_fallback() {
    let bom_json = "\u{feff}  {\"format\":\"halta\",\"version\":1,\"machine\":{\"tapes\":1}}";
    let (_, fmt) = load_str(bom_json, None).unwrap();
    assert_eq!(fmt, ProjectFormat::Halta);

    let xml = "<structure><type>turing</type><automaton/></structure>";
    let (_, fmt) = load_str(xml, Some(Path::new("x.halta"))).unwrap();
    assert_eq!(fmt, ProjectFormat::Jff);

    assert!(matches!(load_str("   ", None), Err(ProjectError::UnknownFormat)));
}

#[test]
fn cli_runs_embedded_halta_tests_and_converts_formats() {
    let bin = env!("CARGO_BIN_EXE_halta");

    // 1. Validate `.halta`
    let val = Command::new(bin)
        .args(["validate", "tests/fixtures/tm_2tape_copy.halta"])
        .output()
        .unwrap();
    assert!(
        val.status.success(),
        "validate failed: {}",
        String::from_utf8_lossy(&val.stderr)
    );
    let val_out = String::from_utf8_lossy(&val.stdout);
    assert!(val_out.contains("Format: .halta"));
    assert!(val_out.contains("Embedded tests: 3"));

    // 2. Batch with embedded tests (all pass -> exit 0)
    let batch_ok = Command::new(bin)
        .args(["batch", "tests/fixtures/tm_2tape_copy.halta"])
        .output()
        .unwrap();
    assert!(
        batch_ok.status.success(),
        "batch embedded failed: stdout={} stderr={}",
        String::from_utf8_lossy(&batch_ok.stdout),
        String::from_utf8_lossy(&batch_ok.stderr)
    );
    let batch_out = String::from_utf8_lossy(&batch_ok.stdout);
    assert!(batch_out.contains("3 passed, 0 failed"));

    // 3. Batch with a failing embedded assertion -> non-zero exit
    let fail_path = std::env::temp_dir().join("halta_cli_fail_test.halta");
    let (mut project, _) = load_file("tests/fixtures/tm_2tape_copy.halta").unwrap();
    project.tests[0].expected = Some(ExpectedOutcome::Rejected);
    save_file(&project, &fail_path, ProjectFormat::Halta).unwrap();

    let batch_fail = Command::new(bin)
        .args(["batch", fail_path.to_str().unwrap()])
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&fail_path);
    assert!(
        !batch_fail.status.success(),
        "expected non-zero exit when embedded test fails"
    );
    assert!(String::from_utf8_lossy(&batch_fail.stdout).contains("[FAIL]"));

    // 4. Convert `.halta` -> `.jff` -> `.halta`
    let jff_out = std::env::temp_dir().join("halta_cli_converted.jff");
    let halta_out = std::env::temp_dir().join("halta_cli_reconverted.halta");

    let conv1 = Command::new(bin)
        .args([
            "convert",
            "tests/fixtures/tm_2tape_copy.halta",
            jff_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(conv1.status.success());
    let stderr1 = String::from_utf8_lossy(&conv1.stderr);
    assert!(stderr1.contains("embedded test case(s) are omitted"));
    assert!(stderr1.contains("custom simulation configuration is omitted"));

    let conv2 = Command::new(bin)
        .args([
            "convert",
            jff_out.to_str().unwrap(),
            halta_out.to_str().unwrap(),
        ])
        .output()
        .unwrap();
    assert!(conv2.status.success());

    let (reconverted, fmt) = load_file(&halta_out).unwrap();
    assert_eq!(fmt, ProjectFormat::Halta);
    assert_eq!(reconverted.machine.state_count(), 3);
    assert_eq!(reconverted.machine.transitions().len(), 6);

    let _ = std::fs::remove_file(&jff_out);
    let _ = std::fs::remove_file(&halta_out);
}
