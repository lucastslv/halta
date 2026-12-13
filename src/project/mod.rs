//! Unified project persistence supporting both native `.halta` (JSON v1) and `.jff` (JFLAP XML).

pub mod error;
pub mod halta_codec;
pub mod model;

use std::fs;
use std::path::Path;

use crate::jff;

pub use crate::project::error::ProjectError;
pub use crate::project::halta_codec::{HALTA_FORMAT_VERSION, parse_halta_str, to_halta_string};
pub use crate::project::model::{
    CanvasView, ExpectedOutcome, HaltaProject, JFLAP_MAX_TAPES, JffExportWarning, ProjectFormat,
    ProjectMeta, TestCase,
};

/// Loads a `.halta` or `.jff` project from disk, auto-detecting its format.
pub fn load_file(path: impl AsRef<Path>) -> Result<(HaltaProject, ProjectFormat), ProjectError> {
    let path = path.as_ref();
    let content = fs::read_to_string(path)?;
    load_str(&content, Some(path))
}

/// Parses a `.halta` or `.jff` project from an in-memory string, auto-detecting its format.
pub fn load_str(
    content: &str,
    hint_path: Option<&Path>,
) -> Result<(HaltaProject, ProjectFormat), ProjectError> {
    let format = ProjectFormat::detect(content, hint_path)?;
    let project = match format {
        ProjectFormat::Halta => parse_halta_str(content)?,
        ProjectFormat::Jff => HaltaProject::from_machine(jff::parse_str(content)?),
    };
    Ok((project, format))
}

/// Serializes a [`HaltaProject`] to either `.halta` JSON or `.jff` XML.
pub fn to_string(project: &HaltaProject, format: ProjectFormat) -> Result<String, ProjectError> {
    match format {
        ProjectFormat::Halta => to_halta_string(project),
        ProjectFormat::Jff => Ok(jff::to_xml_string(&project.machine)?),
    }
}

/// Writes a [`HaltaProject`] to disk in the specified [`ProjectFormat`].
pub fn save_file(
    project: &HaltaProject,
    path: impl AsRef<Path>,
    format: ProjectFormat,
) -> Result<(), ProjectError> {
    let serialized = to_string(project, format)?;
    fs::write(path, serialized)?;
    Ok(())
}
