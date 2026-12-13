//! Format-agnostic project data model shared across `.halta`, `.jff`, CLI, and GUI.

use std::fmt;
use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::project::error::ProjectError;
use crate::turing::{RunOutcome, SimulationConfig, TuringMachine};

/// Maximum tape count supported by JFLAP 7.1's `TMTransducer`.
pub const JFLAP_MAX_TAPES: usize = 5;

/// Supported on-disk file formats for Halta.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum ProjectFormat {
    /// Native Halta JSON project format (`.halta`).
    Halta,
    /// JFLAP-compatible XML format (`.jff` / `.xml`).
    Jff,
}

impl ProjectFormat {
    /// Canonical lowercase file extension without leading dot.
    pub const fn extension(self) -> &'static str {
        match self {
            Self::Halta => "halta",
            Self::Jff => "jff",
        }
    }

    /// Infers format from a file path's extension.
    pub fn from_path(path: &Path) -> Option<Self> {
        let ext = path.extension()?.to_str()?.to_ascii_lowercase();
        match ext.as_str() {
            "halta" | "json" => Some(Self::Halta),
            "jff" | "xml" => Some(Self::Jff),
            _ => None,
        }
    }

    /// Detects format by inspecting leading non-whitespace content, falling back to `hint_path`.
    pub fn detect(content: &str, hint_path: Option<&Path>) -> Result<Self, ProjectError> {
        let trimmed = content.trim_start_matches('\u{feff}').trim_start();
        if trimmed.starts_with('{') {
            return Ok(Self::Halta);
        }
        if trimmed.starts_with('<') {
            return Ok(Self::Jff);
        }
        hint_path
            .and_then(Self::from_path)
            .ok_or(ProjectError::UnknownFormat)
    }
}

/// Optional human-readable project metadata persisted in `.halta` files.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ProjectMeta {
    pub title: Option<String>,
    pub description: Option<String>,
    pub author: Option<String>,
}

impl ProjectMeta {
    /// Returns `true` if all metadata fields are absent or blank.
    pub fn is_empty(&self) -> bool {
        self.normalized_title().is_none()
            && self.normalized_description().is_none()
            && self.normalized_author().is_none()
    }

    pub fn normalized_title(&self) -> Option<&str> {
        non_empty_trimmed(self.title.as_deref())
    }

    pub fn normalized_description(&self) -> Option<&str> {
        non_empty_trimmed(self.description.as_deref())
    }

    pub fn normalized_author(&self) -> Option<&str> {
        non_empty_trimmed(self.author.as_deref())
    }
}

fn non_empty_trimmed(opt: Option<&str>) -> Option<&str> {
    opt.map(str::trim).filter(|s| !s.is_empty())
}

/// Expected outcome of an embedded [`TestCase`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ExpectedOutcome {
    Accepted,
    Rejected,
    LimitExceeded,
}

impl ExpectedOutcome {
    /// Returns `true` if this expectation matches a simulator [`RunOutcome`].
    pub const fn matches(self, actual: RunOutcome) -> bool {
        matches!(
            (self, actual),
            (Self::Accepted, RunOutcome::Accepted)
                | (Self::Rejected, RunOutcome::Rejected)
                | (Self::LimitExceeded, RunOutcome::LimitExceeded)
        )
    }

    /// Canonical snake_case string used in `.halta` JSON and CLI diagnostics.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Accepted => "accepted",
            Self::Rejected => "rejected",
            Self::LimitExceeded => "limit_exceeded",
        }
    }
}

impl From<RunOutcome> for ExpectedOutcome {
    fn from(outcome: RunOutcome) -> Self {
        match outcome {
            RunOutcome::Accepted => Self::Accepted,
            RunOutcome::Rejected => Self::Rejected,
            RunOutcome::LimitExceeded => Self::LimitExceeded,
        }
    }
}

impl fmt::Display for ExpectedOutcome {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// An embedded batch test case persisted inside a `.halta` project.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TestCase {
    pub name: Option<String>,
    pub comment: Option<String>,
    pub inputs: Vec<String>,
    pub expected: Option<ExpectedOutcome>,
    pub expected_outputs: Option<Vec<String>>,
}

impl TestCase {
    /// Creates a minimal test case with only tape inputs.
    pub fn new(inputs: Vec<String>) -> Self {
        Self {
            name: None,
            comment: None,
            inputs,
            expected: None,
            expected_outputs: None,
        }
    }

    /// Returns `true` if `actual_outcome` and `actual_outputs` satisfy all set expectations.
    /// Returns `None` if neither `expected` nor `expected_outputs` is configured.
    pub fn check(
        &self,
        actual_outcome: RunOutcome,
        actual_outputs: Option<&[String]>,
    ) -> Option<bool> {
        if self.expected.is_none() && self.expected_outputs.is_none() {
            return None;
        }
        if let Some(exp) = self.expected
            && !exp.matches(actual_outcome)
        {
            return Some(false);
        }
        if let Some(exp_out) = &self.expected_outputs {
            match actual_outputs {
                Some(actual) if actual == exp_out.as_slice() => {}
                _ => return Some(false),
            }
        }
        Some(true)
    }
}

/// Persisted 2D camera state for the interactive graph editor canvas.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct CanvasView {
    pub pan: (f64, f64),
    pub zoom: f64,
}

/// Complete Halta project bundling machine, simulation config, embedded tests, metadata, and view.
#[derive(Debug, Clone, PartialEq)]
pub struct HaltaProject {
    pub meta: ProjectMeta,
    pub machine: TuringMachine,
    pub simulation: SimulationConfig,
    pub tests: Vec<TestCase>,
    pub view: Option<CanvasView>,
}

impl HaltaProject {
    /// Wraps a [`TuringMachine`] with default simulation config and empty project metadata/tests.
    pub fn from_machine(machine: TuringMachine) -> Self {
        Self {
            meta: ProjectMeta::default(),
            machine,
            simulation: SimulationConfig::default(),
            tests: Vec::new(),
            view: None,
        }
    }

    /// Returns warnings describing features of this project that `.jff` / JFLAP 7.1 cannot represent.
    pub fn jff_export_warnings(&self) -> Vec<JffExportWarning> {
        let mut warnings = Vec::new();
        let tapes = self.machine.tape_count();

        if tapes > JFLAP_MAX_TAPES {
            warnings.push(JffExportWarning::TooManyTapesForJflap { tape_count: tapes });
        }
        if self.machine.has_building_blocks() && tapes > 1 {
            warnings.push(JffExportWarning::MultiTapeBuildingBlocks { tape_count: tapes });
        }
        if self.simulation != SimulationConfig::default() {
            warnings.push(JffExportWarning::CustomSimulationConfigOmitted);
        }
        if !self.tests.is_empty() {
            warnings.push(JffExportWarning::TestsOmitted {
                count: self.tests.len(),
            });
        }
        if !self.meta.is_empty() {
            warnings.push(JffExportWarning::MetadataOmitted);
        }
        if self.view.is_some() {
            warnings.push(JffExportWarning::ViewOmitted);
        }

        warnings
    }
}

/// Non-fatal compatibility warning raised when exporting a [`HaltaProject`] to `.jff`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum JffExportWarning {
    /// JFLAP 7.1 rejects Turing Machines with more than 5 tapes.
    TooManyTapesForJflap { tape_count: usize },
    /// JFLAP 7.1 only supports single-tape Building Blocks.
    MultiTapeBuildingBlocks { tape_count: usize },
    /// Non-default `SimulationConfig` settings cannot be stored in `.jff`.
    CustomSimulationConfigOmitted,
    /// Embedded test cases cannot be stored in `.jff`.
    TestsOmitted { count: usize },
    /// Project metadata (`title`, `description`, `author`) cannot be stored in `.jff`.
    MetadataOmitted,
    /// Saved canvas viewport (`pan`, `zoom`) cannot be stored in `.jff`.
    ViewOmitted,
}

impl fmt::Display for JffExportWarning {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooManyTapesForJflap { tape_count } => write!(
                f,
                "machine has {tape_count} tapes, but JFLAP 7.1 only supports 1..={JFLAP_MAX_TAPES} tapes"
            ),
            Self::MultiTapeBuildingBlocks { tape_count } => write!(
                f,
                "machine uses Building Blocks with {tape_count} tapes, but JFLAP 7.1 only supports single-tape Building Blocks"
            ),
            Self::CustomSimulationConfigOmitted => {
                write!(f, "custom simulation configuration is omitted in .jff")
            }
            Self::TestsOmitted { count } => {
                write!(f, "{count} embedded test case(s) are omitted in .jff")
            }
            Self::MetadataOmitted => write!(f, "project metadata is omitted in .jff"),
            Self::ViewOmitted => write!(f, "canvas camera position/zoom is omitted in .jff"),
        }
    }
}
