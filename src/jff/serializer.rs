//! XML `.jff` serializer for single-tape and multi-tape Turing Machines.

use std::fs;
use std::io::Cursor;
use std::path::Path;

use quick_xml::Writer;
use quick_xml::events::{BytesDecl, BytesEnd, BytesStart, BytesText, Event};

use crate::jff::error::JffError;
use crate::turing::TuringMachine;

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
    write_text_element(&mut writer, "type", None, "turing")?;

    if machine.tape_count() > 1 {
        let count = machine.tape_count().to_string();
        write_text_element(&mut writer, "tapes", None, &count)?;
    }

    writer.write_event(Event::Start(BytesStart::new("automaton")))?;

    // States are already ordered by ascending ID via BTreeMap.
    for state in machine.states() {
        let mut elem = BytesStart::new("state");
        let id_str = state.id.to_string();
        elem.push_attribute(("id", id_str.as_str()));
        elem.push_attribute(("name", state.name.as_str()));
        writer.write_event(Event::Start(elem))?;

        if let Some((x, y)) = state.position {
            write_text_element(&mut writer, "x", None, &format_coord(x))?;
            write_text_element(&mut writer, "y", None, &format_coord(y))?;
        }
        if let Some(label) = &state.label {
            write_text_element(&mut writer, "label", None, label)?;
        }
        if machine.initial_state() == Some(state.id) {
            writer.write_event(Event::Empty(BytesStart::new("initial")))?;
        }
        if machine.is_final(state.id) {
            writer.write_event(Event::Empty(BytesStart::new("final")))?;
        }

        writer.write_event(Event::End(BytesEnd::new("state")))?;
    }

    for transition in machine.transitions() {
        writer.write_event(Event::Start(BytesStart::new("transition")))?;
        write_text_element(&mut writer, "from", None, &transition.from.to_string())?;
        write_text_element(&mut writer, "to", None, &transition.to.to_string())?;

        if let Some((cx, cy)) = transition.control_point {
            write_text_element(&mut writer, "controlx", None, &format_coord(cx))?;
            write_text_element(&mut writer, "controly", None, &format_coord(cy))?;
        }

        let multi_tape = machine.tape_count() > 1;
        for (idx, op) in transition.operations.iter().enumerate() {
            let tape_num = multi_tape.then(|| (idx + 1).to_string());
            let tape_attr = tape_num.as_deref();

            // BLANK must be serialized as an empty tag, never as literal '□'.
            // Negation of BLANK (`!□`) is serialized as `!` for `.jff` compatibility.
            match op.read.to_jff_text() {
                None => write_empty_element(&mut writer, "read", tape_attr)?,
                Some(text) => write_text_element(&mut writer, "read", tape_attr, &text)?,
            }

            if op.write.is_blank() {
                write_empty_element(&mut writer, "write", tape_attr)?;
            } else {
                write_text_element(&mut writer, "write", tape_attr, &op.write.to_string())?;
            }

            write_text_element(&mut writer, "move", tape_attr, op.direction.as_str())?;
        }

        writer.write_event(Event::End(BytesEnd::new("transition")))?;
    }

    for note in machine.notes() {
        writer.write_event(Event::Start(BytesStart::new("note")))?;
        write_text_element(&mut writer, "text", None, &note.text)?;
        if let Some((x, y)) = note.position {
            write_text_element(&mut writer, "x", None, &format_coord(x))?;
            write_text_element(&mut writer, "y", None, &format_coord(y))?;
        }
        writer.write_event(Event::End(BytesEnd::new("note")))?;
    }

    writer.write_event(Event::End(BytesEnd::new("automaton")))?;
    writer.write_event(Event::End(BytesEnd::new("structure")))?;

    let mut xml = String::from_utf8(writer.into_inner().into_inner())?;
    xml.push('\n');
    Ok(xml)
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
