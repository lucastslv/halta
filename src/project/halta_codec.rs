//! JSON `.halta` (v1) parser and serializer.

use serde::{Deserialize, Serialize};

use crate::project::error::ProjectError;
use crate::project::model::{CanvasView, ExpectedOutcome, HaltaProject, ProjectMeta, TestCase};
use crate::turing::{
    DEFAULT_MAX_CONFIGURATIONS, DEFAULT_MAX_STEPS, Direction, Note, ReadPattern, SimulationConfig,
    State, StateId, TapeOperation, Transition, TuringMachine, WriteAction,
};

/// Current supported `.halta` schema version.
pub const HALTA_FORMAT_VERSION: u32 = 1;
const HALTA_FORMAT_ID: &str = "halta";

/// Parses a `.halta` JSON document into a validated [`HaltaProject`].
pub fn parse_halta_str(input: &str) -> Result<HaltaProject, ProjectError> {
    let clean = input.trim_start_matches('\u{feff}');
    let dto: HaltaFileV1 = serde_json::from_str(clean)?;

    if dto.format != HALTA_FORMAT_ID {
        return Err(ProjectError::UnsupportedFormat(dto.format));
    }
    if dto.version == 0 || dto.version > HALTA_FORMAT_VERSION {
        return Err(ProjectError::UnsupportedVersion {
            found: dto.version,
            max_supported: HALTA_FORMAT_VERSION,
        });
    }

    let machine = machine_from_dto(dto.machine)?;
    let tape_count = machine.tape_count();

    let meta = dto.meta.map(meta_from_dto).unwrap_or_default();
    let simulation = dto.simulation.map(simulation_from_dto).unwrap_or_default();

    let mut tests = Vec::with_capacity(dto.tests.len());
    for (idx, tc_dto) in dto.tests.into_iter().enumerate() {
        tests.push(test_case_from_dto(tc_dto, idx + 1, tape_count)?);
    }

    let view = match dto.view {
        Some(v) => Some(view_from_dto(v)?),
        None => None,
    };

    Ok(HaltaProject {
        meta,
        machine,
        simulation,
        tests,
        view,
    })
}

/// Serializes a [`HaltaProject`] into a formatted `.halta` JSON string (v1).
pub fn to_halta_string(project: &HaltaProject) -> Result<String, ProjectError> {
    let meta = if project.meta.is_empty() {
        None
    } else {
        Some(MetaDto {
            title: project.meta.normalized_title().map(ToString::to_string),
            description: project
                .meta
                .normalized_description()
                .map(ToString::to_string),
            author: project.meta.normalized_author().map(ToString::to_string),
        })
    };

    let simulation = if project.simulation == SimulationConfig::default() {
        None
    } else {
        Some(simulation_to_dto(&project.simulation))
    };

    let tests: Vec<TestCaseDto> = project.tests.iter().map(test_case_to_dto).collect();
    let view = project.view.map(|v| ViewDto {
        pan: [v.pan.0, v.pan.1],
        zoom: v.zoom,
    });

    let dto = HaltaFileV1 {
        format: HALTA_FORMAT_ID.to_string(),
        version: HALTA_FORMAT_VERSION,
        meta,
        machine: machine_to_dto(&project.machine),
        simulation,
        tests,
        view,
    };

    let mut out = serde_json::to_string_pretty(&dto)?;
    out.push('\n');
    Ok(out)
}

#[derive(Debug, Serialize, Deserialize)]
struct HaltaFileV1 {
    format: String,
    version: u32,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    meta: Option<MetaDto>,
    machine: MachineDto,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    simulation: Option<SimulationDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    tests: Vec<TestCaseDto>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    view: Option<ViewDto>,
}

#[derive(Debug, Serialize, Deserialize)]
struct MetaDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    description: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    author: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct MachineDto {
    tapes: usize,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    initial: Option<StateId>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    finals: Vec<StateId>,
    #[serde(default)]
    states: Vec<StateDto>,
    #[serde(default)]
    transitions: Vec<TransitionDto>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    notes: Vec<NoteDto>,
}

#[derive(Debug, Serialize, Deserialize)]
struct StateDto {
    id: StateId,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    label: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    tag: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    inner: Option<Box<MachineDto>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct TransitionDto {
    from: StateId,
    to: StateId,
    #[serde(default, skip_serializing_if = "is_false")]
    block: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    control: Option<[f64; 2]>,
    ops: Vec<OpDto>,
}

#[derive(Debug, Serialize, Deserialize)]
struct OpDto {
    #[serde(default)]
    read: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    write: Option<String>,
    #[serde(rename = "move", default, skip_serializing_if = "Option::is_none")]
    direction: Option<String>,
}

#[derive(Debug, Serialize, Deserialize)]
struct NoteDto {
    text: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    x: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    y: Option<f64>,
}

#[derive(Debug, Serialize, Deserialize)]
struct SimulationDto {
    #[serde(default = "default_true")]
    accept_by_final_state: bool,
    #[serde(default)]
    accept_by_halting: bool,
    #[serde(default)]
    allow_transitions_from_final_state: bool,
    #[serde(default = "default_true")]
    allow_stay: bool,
    #[serde(default = "default_max_steps")]
    max_steps: usize,
    #[serde(default = "default_max_configs")]
    max_configurations: usize,
    #[serde(default)]
    deduplicate_visited: bool,
    #[serde(default = "default_true")]
    negation_else_priority: bool,
}

#[derive(Debug, Serialize, Deserialize)]
struct TestCaseDto {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    name: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    comment: Option<String>,
    inputs: Vec<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expected: Option<ExpectedOutcome>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    expected_outputs: Option<Vec<String>>,
}

#[derive(Debug, Serialize, Deserialize)]
struct ViewDto {
    pan: [f64; 2],
    zoom: f64,
}

fn is_false(v: &bool) -> bool {
    !*v
}

fn default_true() -> bool {
    true
}

fn default_max_steps() -> usize {
    DEFAULT_MAX_STEPS
}

fn default_max_configs() -> usize {
    DEFAULT_MAX_CONFIGURATIONS
}

fn normalize_opt_string(opt: Option<String>) -> Option<String> {
    opt.and_then(|s| {
        let trimmed = s.trim();
        if trimmed.is_empty() {
            None
        } else {
            Some(trimmed.to_string())
        }
    })
}

fn meta_from_dto(dto: MetaDto) -> ProjectMeta {
    ProjectMeta {
        title: normalize_opt_string(dto.title),
        description: normalize_opt_string(dto.description),
        author: normalize_opt_string(dto.author),
    }
}

fn simulation_from_dto(dto: SimulationDto) -> SimulationConfig {
    SimulationConfig {
        accept_by_final_state: dto.accept_by_final_state,
        accept_by_halting: dto.accept_by_halting,
        allow_transitions_from_final_state: dto.allow_transitions_from_final_state,
        allow_stay: dto.allow_stay,
        max_steps: dto.max_steps,
        max_configurations: dto.max_configurations,
        deduplicate_visited: dto.deduplicate_visited,
        negation_else_priority: dto.negation_else_priority,
    }
}

fn simulation_to_dto(cfg: &SimulationConfig) -> SimulationDto {
    SimulationDto {
        accept_by_final_state: cfg.accept_by_final_state,
        accept_by_halting: cfg.accept_by_halting,
        allow_transitions_from_final_state: cfg.allow_transitions_from_final_state,
        allow_stay: cfg.allow_stay,
        max_steps: cfg.max_steps,
        max_configurations: cfg.max_configurations,
        deduplicate_visited: cfg.deduplicate_visited,
        negation_else_priority: cfg.negation_else_priority,
    }
}

fn parse_optional_position(
    context: &str,
    x: Option<f64>,
    y: Option<f64>,
) -> Result<Option<(f64, f64)>, ProjectError> {
    match (x, y) {
        (None, None) => Ok(None),
        (Some(x), Some(y)) if x.is_finite() && y.is_finite() => Ok(Some((x, y))),
        (Some(_), Some(_)) => Err(ProjectError::InvalidCoordinates(format!(
            "{context} has non-finite x/y coordinates"
        ))),
        _ => Err(ProjectError::InvalidCoordinates(format!(
            "{context} must specify both x and y or neither"
        ))),
    }
}

fn machine_from_dto(dto: MachineDto) -> Result<TuringMachine, ProjectError> {
    if dto.tapes == 0 {
        return Err(ProjectError::InvalidTapeCount(0));
    }
    let mut machine = TuringMachine::new(dto.tapes)?;

    for s_dto in dto.states {
        let mut state = match s_dto.name {
            Some(name) => State::with_name(s_dto.id, name),
            None => State::new(s_dto.id),
        };
        state.label = s_dto.label;
        state.position = parse_optional_position(&format!("state {}", s_dto.id), s_dto.x, s_dto.y)?;
        state.tag = s_dto.tag;
        if let Some(inner_dto) = s_dto.inner {
            let inner = machine_from_dto(*inner_dto)?;
            state.inner_machine = Some(Box::new(inner));
        }

        if machine.state(state.id).is_some() {
            return Err(ProjectError::DuplicateStateId(state.id));
        }
        machine.add_state(state)?;
    }

    if let Some(initial) = dto.initial {
        if machine.state(initial).is_none() {
            return Err(ProjectError::UnknownStateId(initial));
        }
        machine.set_initial_state(initial)?;
    }

    for final_id in dto.finals {
        if machine.state(final_id).is_none() {
            return Err(ProjectError::UnknownStateId(final_id));
        }
        machine.add_final_state(final_id)?;
    }

    for t_dto in dto.transitions {
        if machine.state(t_dto.from).is_none() {
            return Err(ProjectError::UnknownStateId(t_dto.from));
        }
        if machine.state(t_dto.to).is_none() {
            return Err(ProjectError::UnknownStateId(t_dto.to));
        }
        if t_dto.ops.len() != dto.tapes {
            return Err(ProjectError::TransitionArityMismatch {
                expected: dto.tapes,
                actual: t_dto.ops.len(),
            });
        }

        let control_point = match t_dto.control {
            Some([cx, cy]) if cx.is_finite() && cy.is_finite() => Some((cx, cy)),
            Some(_) => {
                return Err(ProjectError::InvalidCoordinates(format!(
                    "transition {} -> {} has non-finite control point",
                    t_dto.from, t_dto.to
                )));
            }
            None => None,
        };

        let mut ops = Vec::with_capacity(dto.tapes);
        for op_dto in t_dto.ops {
            let read = ReadPattern::parse(&op_dto.read)?;
            let (write, direction) = if t_dto.block {
                (WriteAction::Keep, Direction::Stay)
            } else {
                let write_raw = op_dto.write.as_deref().unwrap_or("");
                let write = WriteAction::parse(write_raw)?;
                let dir_raw = op_dto.direction.as_deref().unwrap_or("R");
                let direction = Direction::parse(dir_raw)
                    .map_err(|_| ProjectError::InvalidDirection(dir_raw.to_string()))?;
                (write, direction)
            };
            ops.push(TapeOperation::new(read, write, direction));
        }

        let mut transition = Transition::new(t_dto.from, t_dto.to, ops);
        transition.is_block_transition = t_dto.block;
        transition.control_point = control_point;
        machine.add_transition(transition)?;
    }

    for (idx, n_dto) in dto.notes.into_iter().enumerate() {
        let position = parse_optional_position(&format!("note #{idx}"), n_dto.x, n_dto.y)?;
        machine.add_note(Note {
            text: n_dto.text,
            position,
        });
    }

    Ok(machine)
}

fn machine_to_dto(machine: &TuringMachine) -> MachineDto {
    let states = machine
        .states()
        .map(|s| StateDto {
            id: s.id,
            name: Some(s.name.clone()),
            label: s.label.clone(),
            x: s.position.map(|(x, _)| x),
            y: s.position.map(|(_, y)| y),
            tag: s.tag.clone(),
            inner: s
                .inner_machine
                .as_deref()
                .map(|sub| Box::new(machine_to_dto(sub))),
        })
        .collect();

    let transitions = machine
        .transitions()
        .iter()
        .map(|t| {
            let ops = t
                .operations
                .iter()
                .map(|op| {
                    let read = op.read.to_jff_text().unwrap_or_default();
                    if t.is_block_transition {
                        OpDto {
                            read,
                            write: None,
                            direction: None,
                        }
                    } else {
                        let write = if op.write.is_blank() {
                            String::new()
                        } else {
                            op.write.to_string()
                        };
                        OpDto {
                            read,
                            write: Some(write),
                            direction: Some(op.direction.as_str().to_string()),
                        }
                    }
                })
                .collect();
            TransitionDto {
                from: t.from,
                to: t.to,
                block: t.is_block_transition,
                control: t.control_point.map(|(cx, cy)| [cx, cy]),
                ops,
            }
        })
        .collect();

    let notes = machine
        .notes()
        .iter()
        .map(|n| NoteDto {
            text: n.text.clone(),
            x: n.position.map(|(x, _)| x),
            y: n.position.map(|(_, y)| y),
        })
        .collect();

    MachineDto {
        tapes: machine.tape_count(),
        initial: machine.initial_state(),
        finals: machine.final_states().iter().copied().collect(),
        states,
        transitions,
        notes,
    }
}

fn test_case_from_dto(
    dto: TestCaseDto,
    index: usize,
    tape_count: usize,
) -> Result<TestCase, ProjectError> {
    let mut inputs = dto.inputs;
    if inputs.len() == 1 && tape_count > 1 {
        inputs.resize(tape_count, String::new());
    } else if inputs.len() != tape_count {
        return Err(ProjectError::TestInputArityMismatch {
            index,
            expected: tape_count,
            actual: inputs.len(),
        });
    }

    if let Some(ref outputs) = dto.expected_outputs
        && outputs.len() != tape_count
    {
        return Err(ProjectError::TestOutputArityMismatch {
            index,
            expected: tape_count,
            actual: outputs.len(),
        });
    }

    Ok(TestCase {
        name: normalize_opt_string(dto.name),
        comment: normalize_opt_string(dto.comment),
        inputs,
        expected: dto.expected,
        expected_outputs: dto.expected_outputs,
    })
}

fn test_case_to_dto(tc: &TestCase) -> TestCaseDto {
    TestCaseDto {
        name: normalize_opt_string(tc.name.clone()),
        comment: normalize_opt_string(tc.comment.clone()),
        inputs: tc.inputs.clone(),
        expected: tc.expected,
        expected_outputs: tc.expected_outputs.clone(),
    }
}

fn view_from_dto(dto: ViewDto) -> Result<CanvasView, ProjectError> {
    let [px, py] = dto.pan;
    if !px.is_finite() || !py.is_finite() {
        return Err(ProjectError::InvalidView(
            "pan coordinates must be finite".to_string(),
        ));
    }
    if !dto.zoom.is_finite() || dto.zoom <= 0.0 {
        return Err(ProjectError::InvalidView(format!(
            "zoom must be finite and > 0, got {}",
            dto.zoom
        )));
    }
    Ok(CanvasView {
        pan: (px, py),
        zoom: dto.zoom,
    })
}
