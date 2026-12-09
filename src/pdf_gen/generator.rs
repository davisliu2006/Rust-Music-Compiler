/*!
 * Emit LilyPond / PDF from a linked MeasureProject.
 */

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::types::error::ScoreError;
use crate::types::project::MeasureProject;
use crate::types::score_config::{load_score_config, ScoreConfig, ScoreOutput};

use super::to_ferraus::to_ferraus;

/**
 * Convert a MeasureProject to LilyPond source for one configured score output.
 */
pub fn generate_lilypond(
    project: &MeasureProject,
    config: &ScoreConfig,
    output: &ScoreOutput
) -> Result<String, ScoreError> {
    let score = to_ferraus(project, config, output)?;
    let mut source = ferraus_score::lily::write(&score);
    if all_titles_empty(output) {
        source = apply_zero_indent(source);
    }
    Ok(source)
}

/**
 * True when every part explicitly sets `title` to "".
 */
fn all_titles_empty(output: &ScoreOutput) -> bool {
    !output.parts.is_empty()
        && output
            .parts
            .iter()
            .all(|part| part.title.as_deref() == Some(""))
}

/**
 * Replace ferraus's empty `\layout { }` with zero indent.
 */
fn apply_zero_indent(source: String) -> String {
    source.replacen(
        "\\layout { }",
        "\\layout {\n    indent = 0\n    short-indent = 0\n  }",
        1
    )
}

/**
 * Write LilyPond source for one configured score output.
 */
pub fn write_lilypond(
    project: &MeasureProject,
    config: &ScoreConfig,
    output: &ScoreOutput,
    path: &Path
) -> Result<(), ScoreError> {
    let source = generate_lilypond(project, config, output)?;
    fs::write(path, source).map_err(|err| {
        ScoreError::new(Some(path), None, format!("failed to write LilyPond: {err}"))
    })
}

/**
 * Write every score listed in `score.jsonc` as `<root>/<stem>.pdf`.
 */
pub fn write_pdf(project: &MeasureProject) -> Result<Vec<PathBuf>, ScoreError> {
    let config = load_score_config(&project.root)?;
    let scores = config.scores.as_ref().ok_or_else(|| {
        ScoreError::new(
            Some(&project.root.join("score.jsonc")),
            None,
            "score.jsonc must define a non-empty `scores` map for PDF output".to_string()
        )
    })?;
    if scores.is_empty() {
        return Err(ScoreError::new(
            Some(&project.root.join("score.jsonc")),
            None,
            "score.jsonc must define a non-empty `scores` map for PDF output".to_string()
        ));
    }

    let mut written = Vec::with_capacity(scores.len());
    for (stem, output) in scores {
        let pdf_path = project.root.join(format!("{stem}.pdf"));
        let ly_path = pdf_path.with_extension("ly");
        write_lilypond(project, &config, output, &ly_path)?;
        run_lilypond(&ly_path, &output_stem(&pdf_path))?;
        written.push(pdf_path);
    }
    Ok(written)
}

/**
 * Output path without extension.
 */
fn output_stem(pdf_path: &Path) -> PathBuf {
    let parent = pdf_path.parent().unwrap_or_else(|| Path::new("."));
    let stem = pdf_path
        .file_stem()
        .unwrap_or_else(|| std::ffi::OsStr::new("out"));
    parent.join(stem)
}

/**
 * Run `lilypond` command to produce a PDF.
 */
fn run_lilypond(ly_path: &Path, output_stem: &Path) -> Result<(), ScoreError> {
    let output = Command::new("lilypond")
        .arg("--pdf")
        .arg("-o")
        .arg(output_stem)
        .arg(ly_path)
        .output()
        .map_err(|err| {
            ScoreError::new(
                Some(ly_path),
                None,
                format!("failed to run lilypond (is it installed?): {err}")
            )
        })?;

    if output.status.success() {
        return Ok(());
    }

    let stderr = String::from_utf8_lossy(&output.stderr);
    let stdout = String::from_utf8_lossy(&output.stdout);
    let detail = if !stderr.trim().is_empty() {
        stderr.trim().to_string()
    } else if !stdout.trim().is_empty() {
        stdout.trim().to_string()
    } else {
        format!("lilypond exited with {}", output.status)
    };
    Err(ScoreError::new(
        Some(ly_path),
        None,
        format!("lilypond failed: {detail}")
    ))
}

#[cfg(test)]
mod tests {
    use super::{all_titles_empty, apply_zero_indent};
    use crate::types::score_config::{ScoreOutput, ScorePartRef};

    fn output(titles: &[Option<&str>]) -> ScoreOutput {
        ScoreOutput {
            parts: titles
                .iter()
                .enumerate()
                .map(|(i, title)| ScorePartRef {
                    id: format!("p{i}"),
                    title: title.map(str::to_string)
                })
                .collect()
        }
    }

    #[test]
    fn all_titles_empty_requires_explicit_empty_strings() {
        assert!(all_titles_empty(&output(&[Some(""), Some("")])));
        assert!(!all_titles_empty(&output(&[Some(""), None])));
        assert!(!all_titles_empty(&output(&[None])));
        assert!(!all_titles_empty(&output(&[Some("Piano")])));
        assert!(!all_titles_empty(&output(&[])));
    }

    #[test]
    fn apply_zero_indent_rewrites_layout_block() {
        let source = "\\score {\n  <<\n  >>\n  \\layout { }\n}\n";
        let rewritten = apply_zero_indent(source.into());
        assert!(rewritten.contains("indent = 0"));
        assert!(rewritten.contains("short-indent = 0"));
        assert!(!rewritten.contains("\\layout { }"));
    }
}
