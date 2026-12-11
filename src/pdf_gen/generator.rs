/*!
 * Emit LilyPond and PDF from a linked MeasureProject.
 */

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::types::error::ScoreError;
use crate::types::project::MeasureProject;
use crate::types::score_config::{load_score_config, ScoreConfig, ScoreOutput};

use super::post_process::{apply_post_ferraus, apply_post_write};
use super::to_ferraus::to_ferraus;

/**
 * Convert a MeasureProject to LilyPond source for one configured score output.
 * Called by write_lilypond.
 */
pub fn generate_lilypond(
    project: &MeasureProject,
    config: &ScoreConfig,
    output: &ScoreOutput
) -> Result<String, ScoreError> {
    let mut score = to_ferraus(project, config, output)?;
    apply_post_ferraus(&mut score);
    let source = ferraus_score::lily::write(&score);
    Ok(apply_post_write(source, output))
}

/**
 * Write LilyPond source for one configured score output.
 * Called by write_pdf.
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
    use super::generate_lilypond;
    use crate::test_helpers::{
        frac, measure, measure_part, measure_project, note, pitch, spanned
    };
    use crate::types::command::Articulation;
    use crate::types::score_config::{ScoreConfig, ScoreOutput, ScorePartRef};

    #[test]
    fn lilypond_emits_arpeggio_for_roll() {
        let project = measure_project(
            vec![measure("1", 1, vec![])],
            vec![measure_part(
                "piano",
                vec![measure(
                    "1",
                    1,
                    vec![spanned(
                        2,
                        note(
                            vec![
                                pitch(4, 1, None),
                                pitch(4, 3, None),
                                pitch(4, 5, None)
                            ],
                            frac(1, false),
                            Articulation::Roll
                        )
                    )]
                )]
            )]
        );
        let config = ScoreConfig::default();
        let output = ScoreOutput {
            parts: vec![ScorePartRef {
                id: "piano".into(),
                title: None
            }]
        };
        let ly = generate_lilypond(&project, &config, &output).unwrap();
        assert!(ly.contains("\\arpeggio"), "{ly}");
    }
}
