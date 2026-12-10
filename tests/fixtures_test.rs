//! Black-box simulation tests against `.jff` fixtures from `tests/fixtures/`.

use reflap::jff::{parse_file, parse_str, to_xml_string};
use reflap::turing::{
    ConfigStatus, Direction, ReadPattern, RunOutcome, SimulationConfig, StepSimulator,
    TapeOperation, Transition, TuringMachine, WriteAction, analyze_machine,
    find_nondeterministic_states, run_batch, run_fast,
};

/// Drives `StepSimulator` to completion (up to `max_steps`) and returns
/// `(outcome, outputs, max_frontier_size)`.
fn drive_step_simulator(
    machine: &TuringMachine,
    inputs: &[&str],
    config: SimulationConfig,
) -> (RunOutcome, Option<Vec<String>>, usize) {
    let mut sim = StepSimulator::new(machine, inputs, config.clone()).unwrap();
    let mut max_frontier = sim.frontier().len();

    for _ in 0..=config.max_steps {
        if let Some(acc) = sim.accepted_configurations().first() {
            return (RunOutcome::Accepted, Some(acc.outputs()), max_frontier);
        }
        if sim.active_count() == 0 {
            return (RunOutcome::Rejected, None, max_frontier);
        }
        sim.step();
        max_frontier = max_frontier.max(sim.frontier().len());
    }

    (RunOutcome::LimitExceeded, None, max_frontier)
}

/// Verifies that every consecutive pair of configurations in a trace
/// corresponds to an actual transition in `machine`.
fn assert_valid_trace(machine: &TuringMachine, trace: &[reflap::turing::Configuration]) {
    assert!(!trace.is_empty(), "accepted trace must not be empty");
    assert_eq!(trace[0].state, machine.initial_state().unwrap());
    assert_eq!(trace[0].step_index, 0);

    for (idx, pair) in trace.windows(2).enumerate() {
        let prev = &pair[0];
        let next = &pair[1];
        assert_eq!(next.step_index, idx + 1);
        assert_eq!(next.parent, Some(prev.id));

        let valid_edge = machine.transitions_from(prev.state).any(|t| {
            t.to == next.state
                && t.operations
                    .iter()
                    .enumerate()
                    .all(|(tape_idx, op)| op.read.matches(prev.tapes[tape_idx].read()))
        });
        assert!(
            valid_edge,
            "trace step {} -> {} (q{} -> q{}) has no matching transition",
            prev.step_index, next.step_index, prev.state, next.state
        );
    }
}

#[test]
fn fixture_1tape_anbn() {
    let machine = parse_file("tests/fixtures/tm_1tape_anbn.jff").unwrap();
    let cfg = SimulationConfig::default();

    let cases = [
        ("ab", RunOutcome::Accepted),
        ("aabb", RunOutcome::Accepted),
        ("aaabbb", RunOutcome::Accepted),
        ("", RunOutcome::Rejected),
        ("a", RunOutcome::Rejected),
        ("b", RunOutcome::Rejected),
        ("aab", RunOutcome::Rejected),
        ("abb", RunOutcome::Rejected),
        ("abab", RunOutcome::Rejected),
    ];

    for (input, expected) in cases {
        let fast = run_fast(&machine, &[input], &cfg).unwrap();
        assert_eq!(fast.outcome, expected, "fast run mismatch on {input:?}");

        let (step_outcome, step_outputs, max_frontier) =
            drive_step_simulator(&machine, &[input], cfg.clone());
        assert_eq!(step_outcome, fast.outcome, "step/fast mismatch on {input:?}");
        assert_eq!(step_outputs, fast.outputs);
        assert_eq!(max_frontier, 1, "deterministic 1-tape frontier must stay 1");

        if expected == RunOutcome::Accepted {
            assert_valid_trace(&machine, &fast.trace);
            assert_eq!(fast.trace.first().unwrap().state, 0);
            assert_eq!(fast.trace.last().unwrap().state, 4);
        }
    }
}

#[test]
fn fixture_2tape_copy_and_multi_tape_invariants() {
    let machine = parse_file("tests/fixtures/tm_2tape_copy.jff").unwrap();
    let cfg = SimulationConfig::default();

    let cases: &[(&str, &str, RunOutcome, Option<[&str; 2]>)] = &[
        ("", "", RunOutcome::Accepted, Some(["", ""])),
        ("1", "", RunOutcome::Accepted, Some(["", "1"])),
        ("10110", "", RunOutcome::Accepted, Some(["", "10110"])),
        ("01010101", "", RunOutcome::Accepted, Some(["", "01010101"])),
        ("10a", "", RunOutcome::Rejected, None),
    ];

    let batch_inputs: Vec<Vec<&str>> = cases.iter().map(|&(a, b, _, _)| vec![a, b]).collect();
    let batch = run_batch(&machine, &batch_inputs, &cfg).unwrap();

    for (idx, &(t1, t2, expected_outcome, expected_outputs)) in cases.iter().enumerate() {
        let fast = run_fast(&machine, &[t1, t2], &cfg).unwrap();
        assert_eq!(fast.outcome, expected_outcome);
        let expected_vec =
            expected_outputs.map(|arr| arr.iter().map(ToString::to_string).collect::<Vec<_>>());
        assert_eq!(fast.outputs, expected_vec);

        // Parity with Multiple Run (Batch).
        assert_eq!(batch[idx].result.outcome, fast.outcome);
        assert_eq!(batch[idx].result.outputs, fast.outputs);

        // Parity with Step-by-Step + frontier size strictly 1 at every step.
        let (step_outcome, step_outputs, max_frontier) =
            drive_step_simulator(&machine, &[t1, t2], cfg.clone());
        assert_eq!(step_outcome, fast.outcome);
        assert_eq!(step_outputs, fast.outputs);
        assert_eq!(
            max_frontier, 1,
            "deterministic 2-tape machine must never branch (frontier was {max_frontier})"
        );

        // Linear configuration growth check for "10110".
        if t1 == "10110" {
            assert!(
                fast.configurations_generated <= 20,
                "expected linear configurations (<= 20), got {}",
                fast.configurations_generated
            );
        }
    }
}

#[test]
fn fixture_3tape_add_with_wildcard_and_stay() {
    let machine = parse_file("tests/fixtures/tm_3tape_add.jff").unwrap();
    let cfg = SimulationConfig::default();

    let cases = [
        (["11", "111", ""], "11111"),
        (["", "11", ""], "11"),
        (["111", "", ""], "111"),
        (["", "", ""], ""),
    ];

    let batch_inputs: Vec<Vec<&str>> = cases.iter().map(|(inp, _)| inp.to_vec()).collect();
    let batch = run_batch(&machine, &batch_inputs, &cfg).unwrap();

    for (idx, (inputs, expected_sum)) in cases.iter().enumerate() {
        let fast = run_fast(&machine, inputs, &cfg).unwrap();
        assert_eq!(fast.outcome, RunOutcome::Accepted);
        assert_eq!(fast.outputs.as_ref().unwrap()[2], *expected_sum);
        assert_valid_trace(&machine, &fast.trace);
        assert!(
            fast.configurations_generated <= fast.steps + 1,
            "expected linear growth in deterministic 3-tape machine"
        );

        // Batch parity.
        assert_eq!(batch[idx].result.outcome, fast.outcome);
        assert_eq!(batch[idx].result.outputs, fast.outputs);

        // Step parity.
        let (step_outcome, step_outputs, max_frontier) =
            drive_step_simulator(&machine, inputs, cfg.clone());
        assert_eq!(step_outcome, fast.outcome);
        assert_eq!(step_outputs, fast.outputs);
        assert_eq!(max_frontier, 1);
    }
}

#[test]
fn fixture_1tape_ndtm_and_bfs_with_diverging_cycle() {
    let machine = parse_file("tests/fixtures/tm_1tape_ndtm.jff").unwrap();
    let cfg = SimulationConfig::default();

    assert_eq!(find_nondeterministic_states(&machine, true), vec![0]);

    for (input, expected) in [
        ("bb", RunOutcome::Accepted),
        ("abba", RunOutcome::Accepted),
        ("aaabb", RunOutcome::Accepted),
        ("aba", RunOutcome::Rejected),
    ] {
        let fast = run_fast(&machine, &[input], &cfg).unwrap();
        assert_eq!(fast.outcome, expected, "NDTM mismatch on {input:?}");

        let (step_outcome, step_outputs, _) =
            drive_step_simulator(&machine, &[input], cfg.clone());
        assert_eq!(step_outcome, fast.outcome);
        assert_eq!(step_outputs, fast.outputs);

        if expected == RunOutcome::Accepted {
            assert_valid_trace(&machine, &fast.trace);
            assert_eq!(fast.trace.last().unwrap().status, ConfigStatus::Accepted);
        }
    }

    // Add an infinite self-loop branch at q0 on 'a' (Stay) and verify BFS still accepts "aaabb".
    let mut looping_ndtm = machine.clone();
    looping_ndtm
        .add_transition(Transition::new(
            0,
            0,
            vec![TapeOperation::new(
                ReadPattern::Exact('a'),
                WriteAction::Literal('a'),
                Direction::Stay,
            )],
        ))
        .unwrap();

    let fast = run_fast(&looping_ndtm, &["aaabb"], &cfg).unwrap();
    assert_eq!(fast.outcome, RunOutcome::Accepted);
    assert_valid_trace(&looping_ndtm, &fast.trace);
}

#[test]
fn fixture_legacy_flat_loads_simulates_and_round_trips() {
    let machine = parse_file("tests/fixtures/tm_legacy_flat.jff").unwrap();
    assert_eq!(machine.tape_count(), 1);
    assert_eq!(machine.notes().len(), 1);
    assert_eq!(machine.transitions()[0].control_point, Some((180.0, 80.0)));

    let cfg = SimulationConfig::default();
    assert_eq!(
        run_fast(&machine, &["a"], &cfg).unwrap().outcome,
        RunOutcome::Accepted
    );
    assert_eq!(
        run_fast(&machine, &["b"], &cfg).unwrap().outcome,
        RunOutcome::Rejected
    );

    let re_parsed = parse_str(&to_xml_string(&machine).unwrap()).unwrap();
    assert_eq!(machine, re_parsed);
    assert_eq!(
        run_fast(&re_parsed, &["a"], &cfg).unwrap().outcome,
        RunOutcome::Accepted
    );
    assert_eq!(
        run_fast(&re_parsed, &["b"], &cfg).unwrap().outcome,
        RunOutcome::Rejected
    );
}

#[test]
fn fixture_1tape_patterns_variables_and_negation_priority() {
    let machine = parse_file("tests/fixtures/tm_1tape_patterns.jff").unwrap();
    let cfg = SimulationConfig::default();

    let cases: &[(&str, RunOutcome, Option<&str>)] = &[
        ("a12", RunOutcome::Accepted, Some("a12a")),
        ("b9", RunOutcome::Accepted, Some("b9b")),
        ("c1", RunOutcome::Rejected, None),
    ];

    let batch_inputs: Vec<Vec<&str>> = cases.iter().map(|&(s, _, _)| vec![s]).collect();
    let batch = run_batch(&machine, &batch_inputs, &cfg).unwrap();

    for (idx, &(input, expected_outcome, expected_output)) in cases.iter().enumerate() {
        let fast = run_fast(&machine, &[input], &cfg).unwrap();
        assert_eq!(fast.outcome, expected_outcome, "mismatch on {input:?}");
        let expected_vec = expected_output.map(|o| vec![o.to_string()]);
        assert_eq!(fast.outputs, expected_vec);

        // Batch parity (also verifies variables never leak across cases).
        assert_eq!(batch[idx].result.outcome, fast.outcome);
        assert_eq!(batch[idx].result.outputs, fast.outputs);

        // Step parity and deterministic frontier size.
        let (step_outcome, step_outputs, max_frontier) =
            drive_step_simulator(&machine, &[input], cfg.clone());
        assert_eq!(step_outcome, fast.outcome);
        assert_eq!(step_outputs, fast.outputs);
        assert_eq!(max_frontier, 1);

        if expected_outcome == RunOutcome::Accepted {
            assert_valid_trace(&machine, &fast.trace);
            // Verify at q1 reading BLANK fires `□ ; x , L -> q2`, not `!□ ; ~ , R -> q1`.
            let q1_to_q2 = fast
                .trace
                .windows(2)
                .any(|w| w[0].state == 1 && w[1].state == 2);
            assert!(q1_to_q2, "expected transition q1 -> q2 on BLANK");
        }
    }
}

#[test]
fn static_analysis_across_all_fixtures() {
    let deterministic_fixtures = [
        "tests/fixtures/tm_1tape_anbn.jff",
        "tests/fixtures/tm_2tape_copy.jff",
        "tests/fixtures/tm_3tape_add.jff",
        "tests/fixtures/tm_1tape_patterns.jff",
        "tests/fixtures/tm_legacy_flat.jff",
    ];

    for path in deterministic_fixtures {
        let machine = parse_file(path).unwrap();
        let report = analyze_machine(&machine, true);
        assert!(report.is_deterministic(), "{path} should be deterministic");
        assert!(
            report.unreachable_states.is_empty(),
            "{path} should have no unreachable states"
        );
        assert!(
            report.useless_states.is_empty(),
            "{path} should have no useless states"
        );
    }

    let ndtm = parse_file("tests/fixtures/tm_1tape_ndtm.jff").unwrap();
    let report = analyze_machine(&ndtm, true);
    assert_eq!(report.nondeterministic_states, vec![0]);
    assert!(report.unreachable_states.is_empty());
    assert!(report.useless_states.is_empty());
}

#[test]
fn fixture_1tape_building_blocks_execution_and_step_by_block() {
    let machine = parse_file("tests/fixtures/tm_1tape_bb.jff").unwrap();
    let cfg = SimulationConfig::default();

    let accepted = run_fast(&machine, &["00#10"], &cfg).unwrap();
    assert_eq!(accepted.outcome, RunOutcome::Accepted);
    assert_eq!(accepted.outputs, Some(vec!["10".to_string()]));
    assert!(accepted.trace.first().unwrap().is_at_root());
    assert!(accepted.trace.last().unwrap().is_at_root());
    assert!(
        accepted.trace.iter().any(|c| !c.is_at_root()),
        "trace must descend into sub-machines"
    );

    assert_eq!(
        run_fast(&machine, &["#1"], &cfg).unwrap().outcome,
        RunOutcome::Accepted
    );
    assert_eq!(
        run_fast(&machine, &["00#0"], &cfg).unwrap().outcome,
        RunOutcome::Rejected
    );
    assert_eq!(
        run_fast(&machine, &["001"], &cfg).unwrap().outcome,
        RunOutcome::Rejected
    );

    // Step-by-block advances across FlipZeros -> SkipHash in call 1, then SkipHash -> Done in call 2.
    let mut sim = StepSimulator::new(&machine, &["00#10"], cfg).unwrap();
    let block1_steps = sim.step_by_block().unwrap();
    assert!(block1_steps >= 2);
    assert_eq!(sim.frontier().len(), 1);
    assert!(sim.frontier()[0].is_at_root());
    assert_eq!(sim.frontier()[0].state, 1); // SkipHash
    assert!(!sim.has_accepted());

    let block2_steps = sim.step_by_block().unwrap();
    assert!(block2_steps >= 2);
    assert!(sim.has_accepted());
    let done = sim.accepted_configurations()[0];
    assert!(done.is_at_root());
    assert_eq!(done.state, 2); // Done
    assert_eq!(done.outputs(), vec!["10"]);
}
