//! XML `.jff` parser for single-tape, multi-tape, legacy flat, and Building Block (`turingbb`)
//! Turing Machines.

use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::Path;

use quick_xml::Reader;
use quick_xml::events::{BytesStart, Event};

use crate::jff::error::JffError;
use crate::turing::{
    BLANK, Direction, Note, ReadPattern, State, StateId, TapeOperation, Transition, TuringMachine,
    WriteAction,
};

#[derive(Debug, Default)]
struct RawDocument {
    structure_type: Option<String>,
    tapes: Option<usize>,
    body: RawBody,
}

#[derive(Debug, Default)]
struct RawBody {
    states: Vec<RawState>,
    transitions: Vec<RawTransition>,
    notes: Vec<Note>,
    submachines: HashMap<String, RawBody>,
    has_block_elements: bool,
}

#[derive(Debug)]
struct RawState {
    id: StateId,
    name: String,
    label: Option<String>,
    position: Option<(f64, f64)>,
    tag: Option<String>,
    is_initial: bool,
    is_final: bool,
}

#[derive(Debug)]
enum RawTapeField {
    Read(Option<String>, String),
    Write(Option<String>, String),
    Move(Option<String>, String),
}

#[derive(Debug, Default)]
struct RawTransition {
    from: Option<StateId>,
    to: Option<StateId>,
    control_x: Option<f64>,
    control_y: Option<f64>,
    is_block_transition: bool,
    fields: Vec<RawTapeField>,
}

/// Parses a `.jff` XML file from disk into a [`TuringMachine`].
pub fn parse_file(path: impl AsRef<Path>) -> Result<TuringMachine, JffError> {
    let xml = fs::read_to_string(path)?;
    parse_str(&xml)
}

/// Parses a `.jff` XML string into a [`TuringMachine`].
pub fn parse_str(xml: &str) -> Result<TuringMachine, JffError> {
    let mut reader = Reader::from_str(xml);
    reader.config_mut().trim_text(false);

    let mut doc = None;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) if e.name().as_ref() == b"structure" => {
                doc = Some(parse_structure(&mut reader)?);
                break;
            }
            Event::Empty(e) if e.name().as_ref() == b"structure" => {
                doc = Some(RawDocument::default());
                break;
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    let doc = doc.ok_or(JffError::MissingStructureRoot)?;
    build_machine(doc)
}

fn parse_structure(reader: &mut Reader<&[u8]>) -> Result<RawDocument, JffError> {
    let mut doc = RawDocument::default();
    let mut parsed_automaton = false;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match e.name().as_ref() {
                b"type" => {
                    let text = read_text_until_end(reader, b"type")?;
                    doc.structure_type = Some(text.trim().to_string());
                }
                b"tapes" => {
                    let text = read_text_until_end(reader, b"tapes")?;
                    let trimmed = text.trim();
                    let count: usize = trimmed
                        .parse()
                        .map_err(|_| JffError::InvalidTapeCount(trimmed.to_string()))?;
                    if count < 1 {
                        return Err(JffError::InvalidTapeCount(trimmed.to_string()));
                    }
                    doc.tapes = Some(count);
                }
                b"automaton" => {
                    if !parsed_automaton {
                        parsed_automaton = true;
                        parse_body(reader, b"automaton", &mut doc.body)?;
                    } else {
                        skip_element(reader, b"automaton")?;
                    }
                }
                b"state" => {
                    let owned = e.into_owned();
                    doc.body
                        .states
                        .push(parse_state_or_block(reader, &owned, b"state", false)?);
                }
                b"block" => {
                    let owned = e.into_owned();
                    doc.body.has_block_elements = true;
                    doc.body
                        .states
                        .push(parse_state_or_block(reader, &owned, b"block", false)?);
                }
                b"transition" => {
                    let owned = e.into_owned();
                    doc.body
                        .transitions
                        .push(parse_transition(reader, &owned)?);
                }
                b"note" => {
                    if let Some(note) = parse_note(reader)? {
                        doc.body.notes.push(note);
                    }
                }
                other => {
                    let tag_bytes = other.to_vec();
                    let tag_name = String::from_utf8_lossy(&tag_bytes).into_owned();
                    let mut sub_body = RawBody::default();
                    parse_body(reader, &tag_bytes, &mut sub_body)?;
                    doc.body.submachines.insert(tag_name, sub_body);
                }
            },
            Event::Empty(e) => match e.name().as_ref() {
                b"state" => {
                    let owned = e.into_owned();
                    doc.body
                        .states
                        .push(parse_state_or_block(reader, &owned, b"state", true)?);
                }
                b"block" => {
                    let owned = e.into_owned();
                    doc.body.has_block_elements = true;
                    doc.body
                        .states
                        .push(parse_state_or_block(reader, &owned, b"block", true)?);
                }
                b"automaton" => {
                    parsed_automaton = true;
                }
                other => {
                    let tag_name = String::from_utf8_lossy(other).into_owned();
                    doc.body.submachines.insert(tag_name, RawBody::default());
                }
            },
            Event::End(e) if e.name().as_ref() == b"structure" => break,
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    Ok(doc)
}

fn parse_body(
    reader: &mut Reader<&[u8]>,
    end_tag: &[u8],
    body: &mut RawBody,
) -> Result<(), JffError> {
    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match e.name().as_ref() {
                b"state" => {
                    let owned = e.into_owned();
                    body.states
                        .push(parse_state_or_block(reader, &owned, b"state", false)?);
                }
                b"block" => {
                    let owned = e.into_owned();
                    body.has_block_elements = true;
                    body.states
                        .push(parse_state_or_block(reader, &owned, b"block", false)?);
                }
                b"transition" => {
                    let owned = e.into_owned();
                    body.transitions.push(parse_transition(reader, &owned)?);
                }
                b"note" => {
                    if let Some(note) = parse_note(reader)? {
                        body.notes.push(note);
                    }
                }
                other => {
                    let tag_bytes = other.to_vec();
                    let tag_name = String::from_utf8_lossy(&tag_bytes).into_owned();
                    let mut sub_body = RawBody::default();
                    parse_body(reader, &tag_bytes, &mut sub_body)?;
                    body.submachines.insert(tag_name, sub_body);
                }
            },
            Event::Empty(e) => match e.name().as_ref() {
                b"state" => {
                    let owned = e.into_owned();
                    body.states
                        .push(parse_state_or_block(reader, &owned, b"state", true)?);
                }
                b"block" => {
                    let owned = e.into_owned();
                    body.has_block_elements = true;
                    body.states
                        .push(parse_state_or_block(reader, &owned, b"block", true)?);
                }
                other => {
                    let tag_name = String::from_utf8_lossy(other).into_owned();
                    body.submachines.insert(tag_name, RawBody::default());
                }
            },
            Event::End(e) if e.name().as_ref() == end_tag => break,
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(())
}

fn parse_state_or_block(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
    end_tag: &[u8],
    is_empty: bool,
) -> Result<RawState, JffError> {
    let element_name = if end_tag == b"block" {
        "block"
    } else {
        "state"
    };
    let mut id_attr: Option<String> = None;
    let mut name_attr: Option<String> = None;

    for attr in start.attributes() {
        let attr = attr?;
        let val = attr.decode_and_unescape_value(reader.decoder())?.into_owned();
        match attr.key.as_ref() {
            b"id" => id_attr = Some(val),
            b"name" => name_attr = Some(val),
            _ => {}
        }
    }

    let id_str = id_attr.ok_or(JffError::MissingAttribute {
        element: element_name,
        attribute: "id",
    })?;
    let id: StateId = id_str
        .trim()
        .parse()
        .map_err(|_| JffError::InvalidStateId(id_str))?;

    let mut name = match name_attr {
        Some(n) if !n.is_empty() => n,
        _ => format!("q{id}"),
    };
    let mut label = None;
    let mut x = None;
    let mut y = None;
    let mut tag = None;
    let mut is_initial = false;
    let mut is_final = false;

    if !is_empty {
        let mut buf = Vec::new();
        loop {
            match reader.read_event_into(&mut buf)? {
                Event::Start(e) => match e.name().as_ref() {
                    b"name" => {
                        let text = read_text_until_end(reader, b"name")?;
                        if !text.is_empty() {
                            name = text;
                        }
                    }
                    b"tag" => {
                        let text = read_text_until_end(reader, b"tag")?;
                        let trimmed = text.trim();
                        if !trimmed.is_empty() {
                            tag = Some(trimmed.to_string());
                        }
                    }
                    b"x" => {
                        let text = read_text_until_end(reader, b"x")?;
                        x = Some(parse_f64("x", &text)?);
                    }
                    b"y" => {
                        let text = read_text_until_end(reader, b"y")?;
                        y = Some(parse_f64("y", &text)?);
                    }
                    b"label" => {
                        label = Some(read_text_until_end(reader, b"label")?);
                    }
                    b"initial" => {
                        is_initial = true;
                        skip_element(reader, b"initial")?;
                    }
                    b"final" => {
                        is_final = true;
                        skip_element(reader, b"final")?;
                    }
                    other => {
                        let child = other.to_vec();
                        skip_element(reader, &child)?;
                    }
                },
                Event::Empty(e) => match e.name().as_ref() {
                    b"initial" => is_initial = true,
                    b"final" => is_final = true,
                    b"label" => label = Some(String::new()),
                    _ => {}
                },
                Event::End(e) if e.name().as_ref() == end_tag => break,
                Event::Eof => break,
                _ => {}
            }
            buf.clear();
        }
    }

    Ok(RawState {
        id,
        name,
        label,
        position: x.zip(y),
        tag,
        is_initial,
        is_final,
    })
}

fn parse_transition(
    reader: &mut Reader<&[u8]>,
    start: &BytesStart<'_>,
) -> Result<RawTransition, JffError> {
    let mut raw = RawTransition::default();

    for attr in start.attributes() {
        let attr = attr?;
        if attr.key.as_ref() == b"block" {
            let val = attr.decode_and_unescape_value(reader.decoder())?;
            raw.is_block_transition = val.trim().eq_ignore_ascii_case("true");
        }
    }

    let mut buf = Vec::new();
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match e.name().as_ref() {
                b"from" => {
                    let text = read_text_until_end(reader, b"from")?;
                    let id = text
                        .trim()
                        .parse()
                        .map_err(|_| JffError::InvalidStateId(text))?;
                    raw.from = Some(id);
                }
                b"to" => {
                    let text = read_text_until_end(reader, b"to")?;
                    let id = text
                        .trim()
                        .parse()
                        .map_err(|_| JffError::InvalidStateId(text))?;
                    raw.to = Some(id);
                }
                b"controlx" => {
                    let text = read_text_until_end(reader, b"controlx")?;
                    raw.control_x = Some(parse_f64("controlx", &text)?);
                }
                b"controly" => {
                    let text = read_text_until_end(reader, b"controly")?;
                    raw.control_y = Some(parse_f64("controly", &text)?);
                }
                b"read" => {
                    let tape_attr = extract_tape_attr(reader, &e)?;
                    let text = read_text_until_end(reader, b"read")?;
                    raw.fields.push(RawTapeField::Read(tape_attr, text));
                }
                b"write" => {
                    let tape_attr = extract_tape_attr(reader, &e)?;
                    let text = read_text_until_end(reader, b"write")?;
                    raw.fields.push(RawTapeField::Write(tape_attr, text));
                }
                b"move" => {
                    let tape_attr = extract_tape_attr(reader, &e)?;
                    let text = read_text_until_end(reader, b"move")?;
                    raw.fields.push(RawTapeField::Move(tape_attr, text));
                }
                other => {
                    let tag = other.to_vec();
                    skip_element(reader, &tag)?;
                }
            },
            Event::Empty(e) => match e.name().as_ref() {
                b"read" => {
                    let tape_attr = extract_tape_attr(reader, &e)?;
                    raw.fields.push(RawTapeField::Read(tape_attr, String::new()));
                }
                b"write" => {
                    let tape_attr = extract_tape_attr(reader, &e)?;
                    raw.fields
                        .push(RawTapeField::Write(tape_attr, String::new()));
                }
                b"move" => {
                    let tape_attr = extract_tape_attr(reader, &e)?;
                    raw.fields.push(RawTapeField::Move(tape_attr, String::new()));
                }
                _ => {}
            },
            Event::End(e) if e.name().as_ref() == b"transition" => break,
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    Ok(raw)
}

fn parse_note(reader: &mut Reader<&[u8]>) -> Result<Option<Note>, JffError> {
    let mut text = None;
    let mut x = None;
    let mut y = None;
    let mut buf = Vec::new();

    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(e) => match e.name().as_ref() {
                b"text" => {
                    text = Some(read_text_until_end(reader, b"text")?);
                }
                b"x" => {
                    let raw = read_text_until_end(reader, b"x")?;
                    x = Some(parse_f64("x", &raw)?);
                }
                b"y" => {
                    let raw = read_text_until_end(reader, b"y")?;
                    y = Some(parse_f64("y", &raw)?);
                }
                other => {
                    let tag = other.to_vec();
                    skip_element(reader, &tag)?;
                }
            },
            Event::Empty(e) => {
                if e.name().as_ref() == b"text" {
                    text = Some(String::new());
                }
            }
            Event::End(e) if e.name().as_ref() == b"note" => break,
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    Ok(text.map(|t| Note {
        text: t,
        position: x.zip(y),
    }))
}

fn build_machine(doc: RawDocument) -> Result<TuringMachine, JffError> {
    match doc.structure_type.as_deref() {
        Some("turing") | Some("turingbb") => {}
        Some(other) => return Err(JffError::UnsupportedStructureType(other.to_string())),
        None => {
            if doc.tapes.is_none() && !doc.body.has_block_elements {
                return Err(JffError::MissingTypeTag);
            }
        }
    }

    let tape_count = doc.tapes.unwrap_or(1);
    let mut scopes: Vec<&HashMap<String, RawBody>> = Vec::new();
    let mut visiting = HashSet::new();
    build_machine_from_body(&doc.body, tape_count, &mut scopes, &mut visiting)
}

fn build_machine_from_body<'a>(
    body: &'a RawBody,
    tape_count: usize,
    scopes: &mut Vec<&'a HashMap<String, RawBody>>,
    visiting: &mut HashSet<String>,
) -> Result<TuringMachine, JffError> {
    scopes.push(&body.submachines);
    let result = build_machine_inner(body, tape_count, scopes, visiting);
    scopes.pop();
    result
}

fn build_machine_inner<'a>(
    body: &'a RawBody,
    tape_count: usize,
    scopes: &mut Vec<&'a HashMap<String, RawBody>>,
    visiting: &mut HashSet<String>,
) -> Result<TuringMachine, JffError> {
    let mut machine = TuringMachine::new(tape_count)?;
    let mut saw_initial = false;

    for raw_state in &body.states {
        let mut state = State::with_name(raw_state.id, raw_state.name.clone());
        state.label = raw_state.label.clone();
        state.position = raw_state.position;
        state.tag = raw_state.tag.clone();

        if let Some(tag_name) = &raw_state.tag
            && let Some(sub_body) = lookup_submachine(scopes, tag_name)
            && !sub_body.states.is_empty()
        {
            if !visiting.insert(tag_name.clone()) {
                return Err(JffError::CyclicBlockReference(tag_name.clone()));
            }
            let sub_machine = build_machine_from_body(sub_body, tape_count, scopes, visiting);
            visiting.remove(tag_name);
            state.inner_machine = Some(Box::new(sub_machine?));
        }

        machine.add_state(state).map_err(|err| match err {
            crate::turing::MachineError::DuplicateStateId(id) => JffError::DuplicateStateId(id),
            other => JffError::Machine(other),
        })?;

        if raw_state.is_initial {
            if saw_initial {
                return Err(JffError::MultipleInitialStates);
            }
            saw_initial = true;
            machine.set_initial_state(raw_state.id)?;
        }

        if raw_state.is_final {
            machine.add_final_state(raw_state.id)?;
        }
    }

    for raw_transition in &body.transitions {
        let from = raw_transition
            .from
            .ok_or(JffError::MissingTransitionEndpoint { element: "from" })?;
        let to = raw_transition
            .to
            .ok_or(JffError::MissingTransitionEndpoint { element: "to" })?;

        let default_op = if raw_transition.is_block_transition {
            TapeOperation::new(ReadPattern::Exact(BLANK), WriteAction::Keep, Direction::Stay)
        } else {
            TapeOperation::new(
                ReadPattern::Exact(BLANK),
                WriteAction::Literal(BLANK),
                Direction::Right,
            )
        };
        let mut operations = vec![default_op; tape_count];

        for field in &raw_transition.fields {
            match field {
                RawTapeField::Read(tape_attr, value) => {
                    let idx = resolve_tape_index(tape_attr.as_deref(), tape_count)?;
                    operations[idx].read = ReadPattern::parse(value)?;
                }
                RawTapeField::Write(tape_attr, value) => {
                    let idx = resolve_tape_index(tape_attr.as_deref(), tape_count)?;
                    if !raw_transition.is_block_transition {
                        operations[idx].write = WriteAction::parse(value)?;
                    }
                }
                RawTapeField::Move(tape_attr, value) => {
                    let idx = resolve_tape_index(tape_attr.as_deref(), tape_count)?;
                    if !raw_transition.is_block_transition {
                        operations[idx].direction = Direction::parse(value.trim())?;
                    }
                }
            }
        }

        let mut transition = Transition::new(from, to, operations);
        transition.is_block_transition = raw_transition.is_block_transition;
        transition.control_point = raw_transition.control_x.zip(raw_transition.control_y);

        machine.add_transition(transition).map_err(|err| match err {
            crate::turing::MachineError::UnknownState(id) => JffError::UnknownStateId(id),
            other => JffError::Machine(other),
        })?;
    }

    for note in &body.notes {
        machine.add_note(note.clone());
    }

    Ok(machine)
}

fn lookup_submachine<'a>(
    scopes: &[&'a HashMap<String, RawBody>],
    tag_name: &str,
) -> Option<&'a RawBody> {
    for scope in scopes.iter().rev() {
        if let Some(body) = scope.get(tag_name) {
            return Some(body);
        }
    }
    None
}

fn extract_tape_attr(
    reader: &Reader<&[u8]>,
    elem: &BytesStart<'_>,
) -> Result<Option<String>, JffError> {
    for attr in elem.attributes() {
        let attr = attr?;
        if attr.key.as_ref() == b"tape" {
            let val = attr.decode_and_unescape_value(reader.decoder())?.into_owned();
            return Ok(Some(val));
        }
    }
    Ok(None)
}

fn resolve_tape_index(tape_attr: Option<&str>, tape_count: usize) -> Result<usize, JffError> {
    let Some(raw) = tape_attr else {
        return Ok(0);
    };
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return Ok(0);
    }
    let one_based: usize = trimmed.parse().map_err(|_| JffError::InvalidTapeIndex {
        tape: trimmed.to_string(),
        tape_count,
    })?;
    if one_based == 0 || one_based > tape_count {
        return Err(JffError::InvalidTapeIndex {
            tape: trimmed.to_string(),
            tape_count,
        });
    }
    Ok(one_based - 1)
}

fn parse_f64(element: &'static str, raw: &str) -> Result<f64, JffError> {
    let trimmed = raw.trim();
    trimmed.parse::<f64>().map_err(|_| JffError::InvalidFloat {
        element,
        value: trimmed.to_string(),
    })
}

fn read_text_until_end(reader: &mut Reader<&[u8]>, end_tag: &[u8]) -> Result<String, JffError> {
    let mut text = String::new();
    let mut buf = Vec::new();
    let mut depth = 0usize;

    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Text(e) if depth == 0 => {
                text.push_str(&e.unescape()?);
            }
            Event::CData(e) if depth == 0 => {
                text.push_str(&String::from_utf8_lossy(e.as_ref()));
            }
            Event::Start(_) => depth += 1,
            Event::End(e) => {
                if depth == 0 && e.name().as_ref() == end_tag {
                    break;
                }
                depth = depth.saturating_sub(1);
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }

    Ok(text)
}

fn skip_element(reader: &mut Reader<&[u8]>, end_tag: &[u8]) -> Result<(), JffError> {
    let mut buf = Vec::new();
    let mut depth = 0usize;
    loop {
        match reader.read_event_into(&mut buf)? {
            Event::Start(_) => depth += 1,
            Event::End(e) => {
                if depth == 0 && e.name().as_ref() == end_tag {
                    break;
                }
                depth = depth.saturating_sub(1);
            }
            Event::Eof => break,
            _ => {}
        }
        buf.clear();
    }
    Ok(())
}
