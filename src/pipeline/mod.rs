/*!
 * Compiler pipeline stages.
 */

pub mod analyzer;
mod analyzer_conversions;
pub mod linker;
mod linker_helpers;
pub mod loader;
pub mod parser;

pub use analyzer::analyze;
pub use linker::link;
pub use loader::load;
pub use parser::parse_str;
