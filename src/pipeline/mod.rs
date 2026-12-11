/*!
 * Compiler pipeline stages.
 */

pub mod analyzer;
pub(crate) mod analyzer_conversions;
pub mod expand_repeats;
pub mod instrument_params;
pub mod linker;
mod linker_helpers;
pub mod loader;
pub mod parser;

pub use analyzer::analyze;
pub use expand_repeats::expand_repeats;
pub use linker::link;
pub use loader::load;
pub use parser::parse_str;
