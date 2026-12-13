//! XML `.jff` serializer for single-tape, multi-tape, and Building Block (`turingbb`)
//! Turing Machines.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};

use crate::jff::error::JffError;
use crate::turing::{StateId, TuringMachine};

/// Writes a [`TuringMachine`] to disk in `.jff` XML format.
pub fn write_file(machine: &TuringMachine, path: impl AsRef<Path>) -> Result<(), JffError> {
    let xml = to_xml_string(machine)?;
    fs::write(path, xml)?;
    Ok(())
}

/// Serializes a [`TuringMachine`] into a formatted `.jff` XML string.
pub fn to_xml_string(machine: &TuringMachine) -> Result<String, JffError> {
    let mut writer = Writer::new_with_indent(Cursor::new(Vec::new()), b' ', 4);

    writer.write_event(Event::Decl(BytesDecl::new(
        "1.0",
        Some("UTF-8"),
        Some("no"),
    )))?;

    writer.write_event(Event::Start(BytesStart::new("structure")))?;
    let structure_type = if machine.has_building_blocks() {
        "turingbb"
    } else {
        "turing"
    };
    write_text_element(&mut writer, "type", None, structure_type)?;

    if machine.tape_count() > 1 {
        let count = machine.tape_count().to_string();
        write_text_element(&mut writer, "tapes", None, &count)?;
    }

    writer.write_event(Event::Start(BytesStart::new("automaton")))?;
    write_machine_body(&mut writer, machine)?;
    writer.write_event(Event::End(BytesEnd::new("automaton")))?;
    writer.write_event(Event::End(BytesEnd::new("structure")))?;

    let mut xml = String::from_utf8(writer.into_inner().into_inner())?;
    xml.push('\n');
    Ok(xml)
}

fn write_machine_body(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    machine: &TuringMachine,
) -> Result<(), JffError> {
    let use_blocks = machine.has_building_blocks();
    let mut submachines: Vec<(String, Option<&TuringMachine>)> = Vec::new();

    // States are already ordered by ascending ID via BTreeMap.
    for state in machine.states() {
        let tag_elem_name = if use_blocks { "block" } else { "state" };
        let mut elem = BytesStart::new(tag_elem_name);
        let id_str = state.id.to_string();
        elem.push_attribute(("id", id_str.as_str()));
        elem.push_attribute(("name", state.name.as_str()));
        writer.write_event(Event::Start(elem))?;

        if use_blocks {
            let block_tag = match &state.tag {
                Some(raw) => sanitize_xml_tag(raw, state.id),
                None => format!("Machine{}", state.id),
            };
            write_text_element(writer, "tag", None, &block_tag)?;
            submachines.push((block_tag, state.inner_machine.as_deref()));
        }

        if let Some((x, y)) = state.position {
            write_text_element(writer, "x", None, &format_coord(x))?;
            write_text_element(writer, "y", None, &format_coord(y))?;
        }
        if let Some(label) = &state.label {
            write_text_element(writer, "label", None, label)?;
        }
        if machine.initial_state() == Some(state.id) {
            writer.write_event(Event::Empty(BytesStart::new("initial")))?;
        }
        if machine.is_final(state.id) {
            writer.write_event(Event::Empty(BytesStart::new("final")))?;
        }

        writer.write_event(Event::End(BytesEnd::new(tag_elem_name)))?;
    }

    for transition in machine.transitions() {
        let mut trans_elem = BytesStart::new("transition");
        if transition.is_block_transition {
            trans_elem.push_attribute(("block", "true"));
        }
        writer.write_event(Event::Start(trans_elem))?;
        write_text_element(writer, "from", None, &transition.from.to_string())?;
        write_text_element(writer, "to", None, &transition.to.to_string())?;

        if let Some((cx, cy)) = transition.control_point {
            write_text_element(writer, "controlx", None, &format_int_coord(cx))?;
            write_text_element(writer, "controly", None, &format_int_coord(cy))?;
        }

        let multi_tape = machine.tape_count() > 1;
        for (idx, op) in transition.operations.iter().enumerate() {
            let tape_num = multi_tape.then(|| (idx + 1).to_string());
            let tape_attr = tape_num.as_deref();

            // BLANK must be serialized as an empty tag, never as literal '□'.
            // Negation of BLANK (`!□`) is serialized as `!` for `.jff` compatibility.
            match op.read.to_jff_text() {
                None => write_empty_element(writer, "read", tape_attr)?,
                Some(text) => write_text_element(writer, "read", tape_attr, &text)?,
            }

            // Block transitions omit `<write>` and `<move>`.
            if !transition.is_block_transition {
                if op.write.is_blank() {
                    write_empty_element(writer, "write", tape_attr)?;
                } else {
                    write_text_element(writer, "write", tape_attr, &op.write.to_string())?;
                }

                write_text_element(writer, "move", tape_attr, op.direction.as_str())?;
            }
        }

        writer.write_event(Event::End(BytesEnd::new("transition")))?;
    }

    for (tag_name, inner_opt) in submachines {
        match inner_opt {
            Some(inner) if inner.state_count() > 0 => {
                writer.write_event(Event::Start(BytesStart::new(tag_name.as_str())))?;
                write_machine_body(writer, inner)?;
                writer.write_event(Event::End(BytesEnd::new(tag_name.as_str())))?;
            }
            _ => {
                writer.write_event(Event::Empty(BytesStart::new(tag_name.as_str())))?;
            }
        }
    }

    for note in machine.notes() {
        writer.write_event(Event::Start(BytesStart::new("note")))?;
        write_text_element(writer, "text", None, &note.text)?;
        if let Some((x, y)) = note.position {
            write_text_element(writer, "x", None, &format_coord(x))?;
            write_text_element(writer, "y", None, &format_coord(y))?;
        }
        writer.write_event(Event::End(BytesEnd::new("note")))?;
    }

    Ok(())
}

/// Sanitizes a Building Block `<tag>` into a valid XML element name by removing
/// invalid characters (`'`, `&`, `"`, `<`, `>`, whitespace).
fn sanitize_xml_tag(raw: &str, fallback_id: StateId) -> String {
    let cleaned: String = raw
        .chars()
        .filter(|c| !matches!(c, '\'' | '&' | '"' | '<' | '>') && !c.is_whitespace())
        .collect();

    if cleaned.is_empty() {
        return format!("Machine{fallback_id}");
    }

    let first = cleaned.chars().next().unwrap();
    if first.is_ascii_alphabetic() || first == '_' {
        cleaned
    } else {
        format!("M{cleaned}")
    }
}

fn write_empty_element(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    name: &str,
    tape_attr: Option<&str>,
) -> Result<(), JffError> {
    let mut elem = BytesStart::new(name);
    if let Some(tape) = tape_attr {
        elem.push_attribute(("tape", tape));
    }
    writer.write_event(Event::Empty(elem))?;
    Ok(())
}

fn write_text_element(
    writer: &mut Writer<Cursor<Vec<u8>>>,
    name: &str,
    tape_attr: Option<&str>,
    value: &str,
) -> Result<(), JffError> {
    let mut elem = BytesStart::new(name);
    if let Some(tape) = tape_attr {
        elem.push_attribute(("tape", tape));
    }
    writer.write_event(Event::Start(elem))?;
    writer.write_event(Event::Text(BytesText::new(value)))?;
    writer.write_event(Event::End(BytesEnd::new(name)))?;
    Ok(())
}

fn format_coord(value: f64) -> String {
    if value.fract() == 0.0 {
        format!("{value:.1}")
    } else {
        value.to_string()
    }
}

/// Formats transition `<controlx>` / `<controly>` coordinates as rounded 32-bit integers.
///
/// JFLAP's `AutomatonTransducer.readTransitions` parses these tags with `Integer.parseInt`,
/// so emitting floats such as `"2120.0"` triggers an uncaught `NumberFormatException`.
fn format_int_coord(value: f64) -> String {
    (value.round() as i32).to_string()
}
