//! Non-interactive CLI for running, batch-testing, validating, analyzing, and converting
//! Turing Machines in `.halta` and `.jff` formats.

use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::PathBuf;
use std::process::ExitCode;

use clap::{Args, Parser, Subcommand, ValueEnum};

use halta::project::{ProjectFormat, load_file, save_file};
use halta::turing::{
    Configuration, RunOutcome, SimulationConfig, StateId, TuringMachine, analyze_machine,
    run_batch, run_fast, validate_machine,
};

#[derive(Debug, Parser)]
#[command(
    name = "halta",
    version,
    about = "Educational single-tape and multi-tape Turing Machine simulator (.halta and .jff)"
)]
struct Cli {
    #[command(subcommand)]
    command: Command,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
enum CliFormat {
    Halta,
    Jff,
}

impl From<CliFormat> for ProjectFormat {
    fn from(value: CliFormat) -> Self {
        match value {
            CliFormat::Halta => Self::Halta,
            CliFormat::Jff => Self::Jff,
        }
    }
}

#[derive(Debug, Subcommand)]
enum Command {
    /// Run a single input (or multi-tape input tuple) on a `.halta` or `.jff` Turing Machine.
    Run {
        /// Path to the `.halta` or `.jff` machine definition.
        file: PathBuf,

        /// Tape input string (repeatable for multi-tape machines; single value populates tape 1).
        #[arg(short, long = "input")]
        inputs: Vec<String>,

        /// Print the full step-by-step computation trace for an accepting run.
        #[arg(long)]
        trace: bool,

        #[command(flatten)]
        sim: SimArgs,
    },

    /// Run a batch of test inputs from an external file/stdin, or run embedded `.halta` tests.
    Batch {
        /// Path to the `.halta` or `.jff` machine definition.
        file: PathBuf,

        /// Path to an inputs file (one case per line), or `-` for stdin.
        /// Omit to run embedded `tests` from a `.halta` project file.
        #[arg(short, long)]
        inputs: Option<PathBuf>,

        /// Column delimiter separating multi-tape inputs on each line.
        #[arg(short, long, default_value_t = '\t')]
        delimiter: char,

        /// Print traces for accepted cases.
        #[arg(long)]
        trace: bool,

        #[command(flatten)]
        sim: SimArgs,
    },

    /// Parse and validate a `.halta` or `.jff` Turing Machine without running it.
    Validate {
        /// Path to the `.halta` or `.jff` machine definition.
        file: PathBuf,

        /// Allow transitions leaving final states.
        #[arg(long)]
        allow_transitions_from_final_state: bool,

        /// Disallow `S` (Stay) head movements.
        #[arg(long)]
        disallow_stay: bool,
    },

    /// Run static analysis (non-determinism, unreachable states, useless states) and validation.
    Analyze {
        /// Path to the `.halta` or `.jff` machine definition.
        file: PathBuf,

        /// Flag overlaps between specific transitions and `!` fallback transitions as non-deterministic.
        #[arg(long)]
        strict_nondeterminism: bool,

        /// Allow transitions leaving final states during validation.
        #[arg(long)]
        allow_transitions_from_final_state: bool,

        /// Disallow `S` (Stay) head movements during validation.
        #[arg(long)]
        disallow_stay: bool,
    },

    /// Convert between `.halta` (JSON) and `.jff` (JFLAP XML) formats.
    Convert {
        /// Input `.halta` or `.jff` file path.
        input: PathBuf,

        /// Output file path.
        output: PathBuf,

        /// Explicit target format (defaults to inferring from output file extension).
        #[arg(long, value_enum)]
        to: Option<CliFormat>,
    },
}

#[derive(Debug, Args)]
struct SimArgs {
    /// Accept configurations reaching a final state.
    #[arg(long, action = clap::ArgAction::Set)]
    accept_by_final_state: Option<bool>,

    /// Accept configurations that halt with zero applicable transitions.
    #[arg(long)]
    accept_by_halting: bool,

    /// Allow transitions originating from final states.
    #[arg(long)]
    allow_transitions_from_final_state: bool,

    /// Disallow `S` (Stay) head movements.
    #[arg(long)]
    disallow_stay: bool,

    /// Maximum transition depth before stopping with LimitExceeded.
    #[arg(long)]
    max_steps: Option<usize>,

    /// Maximum configurations generated in BFS before stopping with LimitExceeded.
    #[arg(long)]
    max_configs: Option<usize>,

    /// Deduplicate visited configurations during BFS.
    #[arg(long)]
    deduplicate: bool,

    /// Disable `else` priority for `!` negation patterns (fire all matching transitions equally).
    #[arg(long)]
    no_negation_priority: bool,
}

impl SimArgs {
    /// Applies explicit CLI overrides on top of a base [`SimulationConfig`] (e.g. from `.halta`).
    fn apply_to(&self, base: &SimulationConfig) -> SimulationConfig {
        let mut cfg = base.clone();
        if let Some(v) = self.accept_by_final_state {
            cfg.accept_by_final_state = v;
        }
        if self.accept_by_halting {
            cfg.accept_by_halting = true;
        }
        if self.allow_transitions_from_final_state {
            cfg.allow_transitions_from_final_state = true;
        }
        if self.disallow_stay {
            cfg.allow_stay = false;
        }
        if let Some(v) = self.max_steps {
            cfg.max_steps = v;
        }
        if let Some(v) = self.max_configs {
            cfg.max_configurations = v;
        }
        if self.deduplicate {
            cfg.deduplicate_visited = true;
        }
        if self.no_negation_priority {
            cfg.negation_else_priority = false;
        }
        cfg
    }
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    match execute(cli) {
        Ok(()) => ExitCode::SUCCESS,
        Err(msg) => {
            eprintln!("error: {msg}");
            ExitCode::FAILURE
        }
    }
}

fn execute(cli: Cli) -> Result<(), String> {
    match cli.command {
        Command::Run {
            file,
            inputs,
            trace,
            sim,
        } => {
            let (project, _) = load_file(&file).map_err(|e| e.to_string())?;
            let machine = &project.machine;
            let tape_inputs = normalize_inputs(inputs, machine.tape_count())?;
            let config = sim.apply_to(&project.simulation);
            let result = run_fast(machine, &tape_inputs, &config).map_err(|e| e.to_string())?;

            println!("Outcome: {}", outcome_label(result.outcome));
            println!(
                "Steps: {} (configurations generated: {})",
                result.steps, result.configurations_generated
            );

            if let Some(outputs) = &result.outputs {
                for (i, out) in outputs.iter().enumerate() {
                    println!("Tape {} output: {:?}", i + 1, out);
                }
            }

            if trace && !result.trace.is_empty() {
                println!("\nTrace:");
                print_trace(machine, &result.trace);
            }

            Ok(())
        }

        Command::Batch {
            file,
            inputs,
            delimiter,
            trace,
            sim,
        } => {
            let (project, format) = load_file(&file).map_err(|e| e.to_string())?;
            let machine = &project.machine;
            let config = sim.apply_to(&project.simulation);

            if let Some(inputs_path) = inputs {
                let cases = read_batch_cases(&inputs_path, delimiter, machine.tape_count())?;
                let entries = run_batch(machine, &cases, &config).map_err(|e| e.to_string())?;

                for (idx, entry) in entries.iter().enumerate() {
                    let outcome = outcome_label(entry.result.outcome);
                    match &entry.result.outputs {
                        Some(outputs) => println!(
                            "Case {}: inputs={:?} -> {} (steps={}, configs={}) | outputs={:?}",
                            idx + 1,
                            entry.inputs,
                            outcome,
                            entry.result.steps,
                            entry.result.configurations_generated,
                            outputs
                        ),
                        None => println!(
                            "Case {}: inputs={:?} -> {} (steps={}, configs={})",
                            idx + 1,
                            entry.inputs,
                            outcome,
                            entry.result.steps,
                            entry.result.configurations_generated
                        ),
                    }

                    if trace && !entry.result.trace.is_empty() {
                        print_trace(machine, &entry.result.trace);
                    }
                }

                return Ok(());
            }

            if project.tests.is_empty() {
                return Err(match format {
                    ProjectFormat::Halta => {
                        format!(
                            "'{}' has no embedded tests (pass --inputs <file> to run external cases)",
                            file.display()
                        )
                    }
                    ProjectFormat::Jff => {
                        "'.jff' files do not store embedded tests (pass --inputs <file>)"
                            .to_string()
                    }
                });
            }

            let cases: Vec<Vec<String>> = project.tests.iter().map(|t| t.inputs.clone()).collect();
            let entries = run_batch(machine, &cases, &config).map_err(|e| e.to_string())?;

            let mut passed = 0usize;
            let mut failed = 0usize;

            for (idx, (tc, entry)) in project.tests.iter().zip(entries.iter()).enumerate() {
                let outcome = outcome_label(entry.result.outcome);
                let label = match &tc.name {
                    Some(name) => format!("Case {} ({name})", idx + 1),
                    None => format!("Case {}", idx + 1),
                };
                let check = tc.check(entry.result.outcome, entry.result.outputs.as_deref());
                let badge = match check {
                    Some(true) => {
                        passed += 1;
                        " [PASS]"
                    }
                    Some(false) => {
                        failed += 1;
                        " [FAIL]"
                    }
                    None => "",
                };

                match &entry.result.outputs {
                    Some(outputs) => println!(
                        "{label}{badge}: inputs={:?} -> {} (steps={}, configs={}) | outputs={:?}",
                        entry.inputs,
                        outcome,
                        entry.result.steps,
                        entry.result.configurations_generated,
                        outputs
                    ),
                    None => println!(
                        "{label}{badge}: inputs={:?} -> {} (steps={}, configs={})",
                        entry.inputs,
                        outcome,
                        entry.result.steps,
                        entry.result.configurations_generated
                    ),
                }

                if check == Some(false) {
                    if let Some(exp) = tc.expected {
                        println!("  expected outcome: {exp}");
                    }
                    if let Some(exp_out) = &tc.expected_outputs {
                        println!("  expected outputs: {exp_out:?}");
                    }
                }

                if trace && !entry.result.trace.is_empty() {
                    print_trace(machine, &entry.result.trace);
                }
            }

            if passed + failed > 0 {
                println!(
                    "Summary: {passed} passed, {failed} failed (total {} case(s))",
                    project.tests.len()
                );
            }

            if failed > 0 {
                return Err(format!("{failed} embedded test case(s) failed"));
            }

            Ok(())
        }

        Command::Validate {
            file,
            allow_transitions_from_final_state,
            disallow_stay,
        } => {
            let (project, format) = load_file(&file).map_err(|e| e.to_string())?;
            let machine = &project.machine;
            let mut config = project.simulation.clone();
            if allow_transitions_from_final_state {
                config.allow_transitions_from_final_state = true;
            }
            if disallow_stay {
                config.allow_stay = false;
            }
            validate_machine(machine, &config, None).map_err(|e| e.to_string())?;

            let initial = machine
                .initial_state()
                .and_then(|id| machine.state_name(id))
                .unwrap_or("<none>");
            let finals: Vec<&str> = machine
                .final_states()
                .iter()
                .filter_map(|&id| machine.state_name(id))
                .collect();

            println!("Valid Turing Machine: {}", file.display());
            println!("Format: .{}", format.extension());
            if let Some(title) = project.meta.normalized_title() {
                println!("Title: {title}");
            }
            println!(
                "Type: {}",
                if machine.has_building_blocks() {
                    "turingbb (Building Blocks)"
                } else {
                    "turing"
                }
            );
            println!("Tapes: {}", machine.tape_count());
            println!(
                "States: {} (initial: {}, final: [{}])",
                machine.state_count(),
                initial,
                finals.join(", ")
            );
            println!("Transitions: {}", machine.transitions().len());
            if !machine.notes().is_empty() {
                println!("Notes: {}", machine.notes().len());
            }
            if !project.tests.is_empty() {
                println!("Embedded tests: {}", project.tests.len());
            }

            Ok(())
        }

        Command::Analyze {
            file,
            strict_nondeterminism,
            allow_transitions_from_final_state,
            disallow_stay,
        } => {
            let (project, _) = load_file(&file).map_err(|e| e.to_string())?;
            let machine = &project.machine;
            let mut config = project.simulation.clone();
            if allow_transitions_from_final_state {
                config.allow_transitions_from_final_state = true;
            }
            if disallow_stay {
                config.allow_stay = false;
            }
            let validation = validate_machine(machine, &config, None);
            let negation_priority = if strict_nondeterminism {
                false
            } else {
                config.negation_else_priority
            };
            let report = analyze_machine(machine, negation_priority);

            println!("Machine: {}", file.display());
            println!(
                "Structure: {} ({} tape(s), {} state(s), {} transition(s))",
                if machine.has_building_blocks() {
                    "turingbb"
                } else {
                    "turing"
                },
                machine.tape_count(),
                machine.state_count(),
                machine.transitions().len()
            );
            match validation {
                Ok(()) => println!("Validation: OK"),
                Err(err) => println!("Validation: FAILED ({err})"),
            }
            if report.is_deterministic() {
                println!("Determinism: Deterministic");
            } else {
                println!(
                    "Determinism: Non-deterministic (states: [{}])",
                    format_state_list(machine, &report.nondeterministic_states)
                );
            }
            println!(
                "Unreachable states: {}",
                if report.unreachable_states.is_empty() {
                    "None".to_string()
                } else {
                    format!(
                        "[{}]",
                        format_state_list(machine, &report.unreachable_states)
                    )
                }
            );
            println!(
                "Useless states: {}",
                if report.useless_states.is_empty() {
                    "None".to_string()
                } else {
                    format!("[{}]", format_state_list(machine, &report.useless_states))
                }
            );

            Ok(())
        }

        Command::Convert { input, output, to } => {
            let (project, src_format) = load_file(&input).map_err(|e| e.to_string())?;
            let dst_format = match to {
                Some(fmt) => ProjectFormat::from(fmt),
                None => ProjectFormat::from_path(&output).ok_or_else(|| {
                    format!(
                        "could not infer target format from '{}' (use --to halta or --to jff)",
                        output.display()
                    )
                })?,
            };

            if dst_format == ProjectFormat::Jff {
                for warning in project.jff_export_warnings() {
                    eprintln!("warning: {warning}");
                }
            }

            save_file(&project, &output, dst_format).map_err(|e| e.to_string())?;
            println!(
                "Converted {} (.{}) -> {} (.{})",
                input.display(),
                src_format.extension(),
                output.display(),
                dst_format.extension()
            );
            Ok(())
        }
    }
}

fn normalize_inputs(mut inputs: Vec<String>, tape_count: usize) -> Result<Vec<String>, String> {
    if inputs.is_empty() {
        return Ok(vec![String::new(); tape_count]);
    }
    if inputs.len() == 1 && tape_count > 1 {
        inputs.resize(tape_count, String::new());
        return Ok(inputs);
    }
    if inputs.len() == tape_count {
        return Ok(inputs);
    }
    Err(format!(
        "machine expects {tape_count} tape input(s) (or 0/1 shorthand), but {} were provided",
        inputs.len()
    ))
}

fn read_batch_cases(
    path: &PathBuf,
    delimiter: char,
    tape_count: usize,
) -> Result<Vec<Vec<String>>, String> {
    let reader: Box<dyn BufRead> = if path.as_os_str() == "-" {
        Box::new(BufReader::new(io::stdin()))
    } else {
        let file = File::open(path)
            .map_err(|e| format!("failed to open inputs file '{}': {e}", path.display()))?;
        Box::new(BufReader::new(file))
    };

    let mut cases = Vec::new();
    for (line_no, line) in reader.lines().enumerate() {
        let line = line.map_err(|e| format!("failed to read line {}: {e}", line_no + 1))?;
        let parts: Vec<String> = if tape_count == 1 {
            vec![line]
        } else {
            line.split(delimiter).map(ToString::to_string).collect()
        };
        let normalized = normalize_inputs(parts, tape_count)
            .map_err(|e| format!("line {}: {e}", line_no + 1))?;
        cases.push(normalized);
    }

    Ok(cases)
}

fn outcome_label(outcome: RunOutcome) -> &'static str {
    match outcome {
        RunOutcome::Accepted => "Accepted",
        RunOutcome::Rejected => "Rejected",
        RunOutcome::LimitExceeded => "LimitExceeded",
    }
}

fn format_state_list(machine: &TuringMachine, ids: &[StateId]) -> String {
    ids.iter()
        .map(|&id| {
            machine
                .state_name(id)
                .map_or_else(|| format!("q{id}"), ToString::to_string)
        })
        .collect::<Vec<_>>()
        .join(", ")
}

fn format_vars(cfg: &Configuration) -> String {
    if cfg.vars.is_empty() {
        return String::new();
    }
    let bindings: Vec<String> = cfg
        .vars
        .iter()
        .map(|(k, v)| format!("{k}='{v}'"))
        .collect();
    format!(" | vars={{{}}}", bindings.join(", "))
}

fn format_state_path(machine: &TuringMachine, stack: &[StateId], state: StateId) -> String {
    let mut parts = Vec::with_capacity(stack.len() + 1);
    let mut current = machine;

    for &block_id in stack {
        let name = current
            .state_name(block_id)
            .map_or_else(|| format!("q{block_id}"), ToString::to_string);
        parts.push(name);
        if let Some(sub) = current
            .state(block_id)
            .and_then(|s| s.inner_machine.as_deref())
        {
            current = sub;
        } else {
            break;
        }
    }

    let leaf = current
        .state_name(state)
        .map_or_else(|| format!("q{state}"), ToString::to_string);
    parts.push(leaf);
    parts.join("::")
}

fn print_trace(machine: &TuringMachine, trace: &[Configuration]) {
    for cfg in trace {
        let state_path = format_state_path(machine, &cfg.stack, cfg.state);
        let vars_suffix = format_vars(cfg);
        if cfg.tapes.len() == 1 {
            println!(
                "  step {:>3} | {:<16} | {}{}",
                cfg.step_index,
                state_path,
                cfg.tapes[0].format_window(1),
                vars_suffix
            );
        } else {
            println!("  step {:>3} | {}{}", cfg.step_index, state_path, vars_suffix);
            for (i, tape) in cfg.tapes.iter().enumerate() {
                println!("    tape {}: {}", i + 1, tape.format_window(1));
            }
        }
    }
}
