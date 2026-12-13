//! Integration tests for `.jff` XML parsing, serialization, round-trips, and error handling.

use std::path::Path;

use halta::jff::{JffError, parse_file, parse_str, to_xml_string};
use halta::turing::{BLANK, Direction, PatternError, ReadPattern, WriteAction};

const ALL_FIXTURES: &[&str] = &[
    "tests/fixtures/tm_1tape_anbn.jff",
    "tests/fixtures/tm_2tape_copy.jff",
    "tests/fixtures/tm_3tape_add.jff",
    "tests/fixtures/tm_1tape_ndtm.jff",
    "tests/fixtures/tm_1tape_patterns.jff",
    "tests/fixtures/tm_1tape_bb.jff",
    "tests/fixtures/tm_legacy_flat.jff",
];

#[test]
fn round_trip_preserves_semantics_and_metadata_for_all_fixtures() {
    for path in ALL_FIXTURES {
        let first = parse_file(Path::new(path))
            .unwrap_or_else(|e| panic!("failed to parse {path}: {e}"));
        let serialized = to_xml_string(&first)
            .unwrap_or_else(|e| panic!("failed to serialize {path}: {e}"));
        assert!(
            !serialized.contains(BLANK),
            "serialized XML for {path} must never contain literal BLANK symbol"
        );
        let second = parse_str(&serialized)
            .unwrap_or_else(|e| panic!("failed to re-parse serialized {path}: {e}"));
        assert_eq!(first, second, "round-trip mismatch for {path}");
    }
}

#[test]
fn empty_and_self_closing_tags_parse_as_blank_and_serialize_empty() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<structure>
    <type>turing</type>
    <automaton>
        <state id="0" name="q0"><initial/></state>
        <state id="1" name="q1"><final/></state>
        <transition>
            <from>0</from>
            <to>1</to>
            <read></read>
            <write/>
            <move>S</move>
        </transition>
    </automaton>
</structure>"#;

    let tm = parse_str(xml).unwrap();
    let op = &tm.transitions()[0].operations[0];
    assert_eq!(op.read, ReadPattern::Exact(BLANK));
    assert_eq!(op.write, WriteAction::Literal(BLANK));
    assert_eq!(op.direction, Direction::Stay);

    let out = to_xml_string(&tm).unwrap();
    assert!(out.contains("<read/>"), "expected <read/> in:\n{out}");
    assert!(out.contains("<write/>"), "expected <write/> in:\n{out}");
    assert!(!out.contains(BLANK));
}

#[test]
fn omitted_transition_tags_use_spec_defaults() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<structure>
    <type>turing</type>
    <automaton>
        <state id="0"><initial/></state>
        <state id="1"><final/></state>
        <transition>
            <from>0</from>
            <to>1</to>
        </transition>
    </automaton>
</structure>"#;

    let tm = parse_str(xml).unwrap();
    assert_eq!(tm.state(0).unwrap().name, "q0");
    assert_eq!(tm.state(1).unwrap().name, "q1");

    let op = &tm.transitions()[0].operations[0];
    assert_eq!(op.read, ReadPattern::Exact(BLANK));
    assert_eq!(op.write, WriteAction::Literal(BLANK));
    assert_eq!(op.direction, Direction::Right);
}

#[test]
fn xml_entities_and_name_subelement_override_round_trip() {
    let xml = r#"<?xml version="1.0" encoding="UTF-8" standalone="no"?>
<structure>
    <type>turing</type>
    <automaton>
        <state id="0" name="ignored">
            <name>start</name>
            <label>line1
line2 &amp; &lt;tag&gt;</label>
            <initial/>
        </state>
        <state id="1" name="done"><final/></state>
        <transition>
            <from>0</from>
            <to>1</to>
            <read>&amp;</read>
            <write>&lt;</write>
            <move>R</move>
        </transition>
    </automaton>
</structure>"#;

    let tm = parse_str(xml).unwrap();
    assert_eq!(tm.state(0).unwrap().name, "start");
    assert_eq!(
        tm.state(0).unwrap().label.as_deref(),
        Some("line1\nline2 & <tag>")
    );
    assert_eq!(tm.transitions()[0].operations[0].read, ReadPattern::Exact('&'));
    assert_eq!(
        tm.transitions()[0].operations[0].write,
        WriteAction::Literal('<')
    );

    let re_parsed = parse_str(&to_xml_string(&tm).unwrap()).unwrap();
    assert_eq!(tm, re_parsed);
}

#[test]
fn rejects_duplicate_state_id() {
    let xml = r#"<structure><type>turing</type><automaton>
        <state id="0" name="q0"/>
        <state id="0" name="q0_dup"/>
    </automaton></structure>"#;

    assert!(matches!(parse_str(xml), Err(JffError::DuplicateStateId(0))));
}

#[test]
fn rejects_unknown_transition_endpoints() {
    let xml = r#"<structure><type>turing</type><automaton>
        <state id="0" name="q0"><initial/></state>
        <transition><from>0</from><to>99</to><read>a</read><write>a</write><move>R</move></transition>
    </automaton></structure>"#;

    assert!(matches!(parse_str(xml), Err(JffError::UnknownStateId(99))));
}

#[test]
fn rejects_out_of_range_tape_index() {
    for bad_tape in ["0", "4"] {
        let xml = format!(
            r#"<structure><type>turing</type><tapes>3</tapes><automaton>
                <state id="0" name="q0"><initial/></state>
                <state id="1" name="q1"><final/></state>
                <transition>
                    <from>0</from><to>1</to>
                    <read tape="{bad_tape}">a</read>
                </transition>
            </automaton></structure>"#
        );
        assert!(
            matches!(parse_str(&xml), Err(JffError::InvalidTapeIndex { tape_count: 3, .. })),
            "expected InvalidTapeIndex for tape=\"{bad_tape}\""
        );
    }
}

#[test]
fn rejects_invalid_direction() {
    let xml = r#"<structure><type>turing</type><automaton>
        <state id="0" name="q0"><initial/></state>
        <state id="1" name="q1"><final/></state>
        <transition><from>0</from><to>1</to><read>a</read><write>a</write><move>X</move></transition>
    </automaton></structure>"#;

    assert!(matches!(parse_str(xml), Err(JffError::InvalidDirection(_))));
}

#[test]
fn rejects_mixed_negation_and_assignment_read_pattern() {
    let xml = r#"<structure><type>turing</type><automaton>
        <state id="0" name="q0"><initial/></state>
        <state id="1" name="q1"><final/></state>
        <transition><from>0</from><to>1</to><read>!a}x</read><write>a</write><move>R</move></transition>
    </automaton></structure>"#;

    assert!(matches!(
        parse_str(xml),
        Err(JffError::InvalidPattern(
            PatternError::MixedNegationAndAssignment(_)
        ))
    ));
}

#[test]
fn rejects_unsupported_structure_type_and_missing_type() {
    let fa_xml = r#"<structure><type>fa</type><automaton/></structure>"#;
    assert!(matches!(
        parse_str(fa_xml),
        Err(JffError::UnsupportedStructureType(ref t)) if t == "fa"
    ));

    let missing_xml = r#"<structure><automaton/></structure>"#;
    assert!(matches!(parse_str(missing_xml), Err(JffError::MissingTypeTag)));
}

#[test]
fn turingbb_serializes_block_transitions_without_write_or_move_and_sanitizes_tags() {
    let tm = parse_file("tests/fixtures/tm_1tape_bb.jff").unwrap();
    assert!(tm.has_building_blocks());
    let xml = to_xml_string(&tm).unwrap();

    assert!(xml.contains("<type>turingbb</type>"));
    assert!(xml.contains(r#"<transition block="true">"#));
    assert!(xml.contains("<Machine2/>"));

    // Verify block transition section does not emit <write> or <move>.
    let block_trans_start = xml.find(r#"<transition block="true">"#).unwrap();
    let block_trans_end = xml[block_trans_start..].find("</transition>").unwrap();
    let block_trans_slice = &xml[block_trans_start..block_trans_start + block_trans_end];
    assert!(!block_trans_slice.contains("<write"));
    assert!(!block_trans_slice.contains("<move"));

    // Sanitization of invalid XML tag characters (' & " < > whitespace).
    let mut dirty = tm.clone();
    dirty.state_mut(0).unwrap().tag = Some("My 'Block' & <1>".to_string());
    let dirty_xml = to_xml_string(&dirty).unwrap();
    assert!(dirty_xml.contains("<tag>MyBlock1</tag>"));
    assert!(dirty_xml.contains("<MyBlock1>"));
    let reparsed = parse_str(&dirty_xml).unwrap();
    assert_eq!(reparsed.state(0).unwrap().tag.as_deref(), Some("MyBlock1"));
}

#[test]
fn turingbb_rejects_cyclic_block_reference_and_infers_type_from_block() {
    let cyclic_xml = r#"<structure>
        <type>turingbb</type>
        <automaton>
            <block id="0" name="A"><tag>Loop</tag><initial/></block>
            <Loop>
                <block id="0" name="B"><tag>Loop</tag><initial/></block>
            </Loop>
        </automaton>
    </structure>"#;
    assert!(matches!(
        parse_str(cyclic_xml),
        Err(JffError::CyclicBlockReference(ref t)) if t == "Loop"
    ));

    // Omitted <type> is inferred when <block> elements are present.
    let inferred_xml = r#"<structure>
        <automaton>
            <block id="0" name="Start"><tag>M0</tag><initial/><final/></block>
            <M0/>
        </automaton>
    </structure>"#;
    let inferred = parse_str(inferred_xml).unwrap();
    assert_eq!(inferred.state_count(), 1);
}

#[test]
fn transition_control_points_serialize_as_integers_for_jflap_compatibility() {
    let mut tm = parse_file("tests/fixtures/tm_legacy_flat.jff").unwrap();
    assert_eq!(tm.transitions()[0].control_point, Some((180.0, 80.0)));

    let xml = to_xml_string(&tm).unwrap();
    assert!(
        xml.contains("<controlx>180</controlx>") && xml.contains("<controly>80</controly>"),
        "expected integer controlx/controly in:\n{xml}"
    );
    assert!(
        !xml.contains("<controlx>180.0</controlx>") && !xml.contains("<controly>80.0</controly>"),
        "controlx/controly must not contain decimal point:\n{xml}"
    );

    // Fractional coordinates from canvas curve dragging must also round to integers.
    tm.transition_mut(0).unwrap().control_point = Some((2120.6, -12.4));
    let rounded_xml = to_xml_string(&tm).unwrap();
    assert!(
        rounded_xml.contains("<controlx>2121</controlx>")
            && rounded_xml.contains("<controly>-12</controly>"),
        "expected rounded integer controlx/controly in:\n{rounded_xml}"
    );
}
