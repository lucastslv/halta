//! XML `.jff` parser and serializer for Turing Machines.

pub mod error;
pub mod parser;
pub mod serializer;

pub use error::JffError;
pub use parser::{parse_file, parse_str};
pub use serializer::{to_xml_string, write_file};
