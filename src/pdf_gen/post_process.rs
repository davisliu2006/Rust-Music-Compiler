/*!
 * LilyPond export post-processing.
 */

use ferraus_score::model::Score;

use crate::types::score_config::ScoreOutput;

/**
 * Applied after to_ferraus and before .ly write.
 */
pub fn apply_post_ferraus(score: &mut Score) {
    transform_arpeggios(score);
}

/**
 * Applied after .ly write.
 */
pub fn apply_post_write(source: String, output: &ScoreOutput) -> String {
    if all_titles_empty(output) {
        apply_zero_indent(source)
    } else {
        source
    }
}

/**
 * Attatch arpeggio articulations to dynamic as `\arpeggio` (hack).
 */
fn transform_arpeggios(score: &mut Score) {
    for part in &mut score.parts {
        for staff in &mut part.staves {
            for measure in &mut staff.measures {
                for voice in &mut measure.voices {
                    for event in &mut voice.events {
                        let Some(idx) =
                            event.articulations.iter().position(|a| a == "arpeggio")
                        else {
                            continue;
                        };
                        event.articulations.remove(idx);
                        event.dynamic = Some(match event.dynamic.take() {
                            Some(d) => format!("{d}\\arpeggio"),
                            None => "arpeggio".into()
                        });
                    }
                }
            }
        }
    }
}

/**
 * True when every part has "" title.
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

#[cfg(test)]
mod tests {
    use super::{
        all_titles_empty, apply_post_write, apply_zero_indent, transform_arpeggios
    };
    use crate::test_helpers::{
        frac, measure, measure_part, measure_project, note, pitch, spanned
    };
    use crate::types::command::Articulation;
    use crate::types::score_config::{ScoreConfig, ScoreOutput, ScorePartRef};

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

    #[test]
    fn apply_post_write_applies_zero_indent_when_titles_empty() {
        let source = "\\score {\n  <<\n  >>\n  \\layout { }\n}\n";
        let rewritten = apply_post_write(source.into(), &output(&[Some(""), Some("")]));
        assert!(rewritten.contains("indent = 0"));
    }

    #[test]
    fn transform_arpeggios_appends_after_existing_dynamic() {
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
                            vec![pitch(4, 1, None), pitch(4, 3, None)],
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
        let mut score =
            crate::pdf_gen::to_ferraus::to_ferraus(&project, &config, &output).unwrap();
        score.parts[0].staves[0].measures[0].voices[0].events[0].dynamic =
            Some("mf".into());
        transform_arpeggios(&mut score);
        let event = &score.parts[0].staves[0].measures[0].voices[0].events[0];
        assert_eq!(event.dynamic.as_deref(), Some("mf\\arpeggio"));
        assert!(!event.articulations.iter().any(|a| a == "arpeggio"));
    }
}
