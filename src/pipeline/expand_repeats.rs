/*!
 * Expand-repeats stage:
 * Expands repeats into a linear timeline.
 */

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::types::command::Command;
use crate::types::error::ScoreError;
use crate::types::project::{Measure, MeasureProject};

/**
 * Expand repeats into a linear timeline.
 */
pub fn expand_repeats(mut project: MeasureProject) -> Result<MeasureProject, ScoreError> {
    let main_path = project.root.join("main.score");
    let n = project.main.len();
    if n == 0 {
        return Ok(project);
    }

    // build label to index map
    let mut label_index: HashMap<&str, usize> = HashMap::new();
    for (index, measure) in project.main.iter().enumerate() {
        if !measure.label.is_empty() {
            label_index.entry(measure.label.as_str()).or_insert(index);
        }
    }

    let mut repeat_at: Vec<Option<(usize, usize)>> = vec![None; n];
    let mut has_repeat = false;
    for (index, measure) in project.main.iter().enumerate() {
        // scan for repeats
        let mut found: Option<(String, usize)> = None;
        for spanned in &measure.commands {
            if let Command::Repeat { label } = &spanned.command {
                if found.is_some() {
                    return Err(expand_err(
                        &main_path,
                        Some(spanned.line),
                        "measure may contain at most one `repeat`"
                    ));
                }
                found = Some((label.clone(), spanned.line));
            }
        }
        // resolve repeat
        if let Some((label, line)) = found {
            has_repeat = true;
            let Some(&target) = label_index.get(label.as_str()) else {
                return Err(expand_err(
                    &main_path,
                    Some(line),
                    format!("repeat target `{label}` does not exist")
                ));
            };
            if target > index {
                return Err(expand_err(
                    &main_path,
                    Some(line),
                    format!("repeat target `{label}` must precede the `repeat`")
                ));
            }
            repeat_at[index] = Some((target, line));
        }
    }

    // no repeats, return project as is
    if !has_repeat {
        return Ok(project);
    }

    // construct timeline with expanded repeats
    let mut playback = Vec::new();
    let mut taken: HashSet<usize> = HashSet::new();
    let mut i: usize = 0;
    while i < n {
        playback.push(i);
        if let Some((target, _)) = repeat_at[i] {
            if taken.insert(i) {
                i = target;
                continue;
            }
        }
        i += 1;
    }
    // convert timeline to measures
    let splice = |measures: &[Measure]| -> Vec<Measure> {
        playback.iter().map(|&idx| measures[idx].clone()).collect()
    };
    project.main = splice(&project.main);
    for part in &mut project.parts {
        part.measures = splice(&part.measures);
    }
    // remove repeats from main
    for measure in &mut project.main {
        measure
            .commands
            .retain(|spanned| !matches!(spanned.command, Command::Repeat { .. }));
    }

    Ok(project)
}

fn expand_err(
    path: &Path,
    line: Option<usize>,
    message: impl Into<String>
) -> ScoreError {
    ScoreError::new(Some(path), line, message)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::{
        default_note, measure as labeled_measure, measure_part as part, measure_project as project,
        default_rest, spanned
    };
    use crate::types::command::SpannedCommand;

    fn repeat(line: usize, label: &str) -> SpannedCommand {
        spanned(
            line,
            Command::Repeat {
                label: label.into()
            }
        )
    }

    #[test]
    fn expands_repeat_once_then_continues() {
        // Timeline a, b(repeat a), c → a, b, a, b, c
        let linked = project(
            vec![
                labeled_measure("a", 1, vec![]),
                labeled_measure("b", 2, vec![repeat(3, "a")]),
                labeled_measure("c", 4, vec![])
            ],
            vec![part(
                "piano",
                vec![
                    labeled_measure("a", 1, vec![default_note(2)]),
                    labeled_measure("b", 3, vec![default_rest(4)]),
                    labeled_measure("c", 5, vec![default_note(6)])
                ]
            )]
        );

        let expanded = expand_repeats(linked).unwrap();
        let labels: Vec<_> = expanded.main.iter().map(|m| m.label.as_str()).collect();
        assert_eq!(labels, vec!["a", "b", "a", "b", "c"]);
        assert!(expanded
            .main
            .iter()
            .all(|m| m
                .commands
                .iter()
                .all(|c| !matches!(c.command, Command::Repeat { .. }))));

        let piano_ms = &expanded.parts[0].measures;
        assert_eq!(piano_ms.len(), 5);
        assert_eq!(piano_ms[0].commands, vec![default_note(2)]);
        assert_eq!(piano_ms[1].commands, vec![default_rest(4)]);
        assert_eq!(piano_ms[2].commands, vec![default_note(2)]);
        assert_eq!(piano_ms[3].commands, vec![default_rest(4)]);
        assert_eq!(piano_ms[4].commands, vec![default_note(6)]);
    }

    #[test]
    fn leaves_project_unchanged_without_repeats() {
        let linked = project(
            vec![
                labeled_measure("a", 1, vec![]),
                labeled_measure("b", 2, vec![])
            ],
            vec![part(
                "piano",
                vec![
                    labeled_measure("a", 1, vec![default_note(2)]),
                    labeled_measure("b", 3, vec![default_rest(4)])
                ]
            )]
        );

        let expanded = expand_repeats(linked.clone()).unwrap();
        assert_eq!(expanded, linked);
    }

    #[test]
    fn rejects_unknown_repeat_target() {
        let linked = project(
            vec![
                labeled_measure("a", 1, vec![]),
                labeled_measure("b", 2, vec![repeat(3, "missing")])
            ],
            vec![]
        );
        let err = expand_repeats(linked).unwrap_err();
        assert!(err.message.contains("does not exist"));
    }

    #[test]
    fn rejects_forward_repeat_target() {
        let linked = project(
            vec![
                labeled_measure("a", 1, vec![repeat(2, "b")]),
                labeled_measure("b", 3, vec![])
            ],
            vec![]
        );
        let err = expand_repeats(linked).unwrap_err();
        assert!(err.message.contains("must precede"));
    }

    #[test]
    fn rejects_multiple_repeats_in_one_measure() {
        let linked = project(
            vec![
                labeled_measure("a", 1, vec![]),
                labeled_measure(
                    "b",
                    2,
                    vec![repeat(3, "a"), repeat(4, "a")]
                )
            ],
            vec![]
        );
        let err = expand_repeats(linked).unwrap_err();
        assert!(err.message.contains("at most one"));
    }
}
