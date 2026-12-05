/*!
 * Linker stage:
 * Converts a CommandProject to a MeasureProject.
 * Derives a unique block order from all score files, and builds
 * aligned per-file measure arrays.
 * Expands repeats into a linear timeline.
 *
 * A block consists of a labeled measure followed by any number of unlabeled
 * measures. Measure order is derived from the relative order of blocks
 * within each file using topological sort.
 * Errors are thrown on cycles or ambiguity.
 */

use std::collections::{HashMap, HashSet};
use std::path::Path;

use crate::pipeline::linker_helpers::{
    check_duplicate_labels, link_err, measure_label, LabelRef, MeasureBlock, MeasureInBlock,
    MeasurePosition, PartBlocks
};
use crate::types::command::{Command, SpannedCommand};
use crate::types::error::ScoreError;
use crate::types::project::{
    CommandProject, Measure, MeasureKind, MeasurePart, MeasureProject
};

/**
 * Link a loaded CommandProject into a MeasureProject.
 * Consumes the CommandProject: measure bodies are moved rather than cloned.
 */
pub fn link(project: CommandProject) -> Result<MeasureProject, ScoreError> {
    let CommandProject {
        root,
        main,
        parts: part_files
    } = project;
    let main_path = root.join("main.score");

    // split into labeled blocks
    let main_blocks = split_blocks(main, Some(main_path.as_path()))?;
    check_duplicate_labels(&main_blocks, Some(main_path.as_path()))?;

    let mut parts = Vec::with_capacity(part_files.len());
    for part in part_files {
        // loader already stripped instrument into part.instrument
        let blocks = split_blocks(part.commands, Some(&part.path))?;
        check_duplicate_labels(&blocks, Some(&part.path))?;
        parts.push(PartBlocks {
            path: part.path,
            instrument: part.instrument,
            blocks
        });
    }

    // derive block order
    let block_order = derive_block_order(&main_path, &main_blocks, &parts)?;
    let timeline = expand_timeline(&block_order, &main_blocks, &parts);

    // align measures
    let main = align_measures(&timeline, main_blocks, MeasureKind::EmptyMain);
    let parts = parts
        .into_iter()
        .map(|part| MeasurePart {
            path: part.path,
            instrument: part.instrument,
            measures: align_measures(&timeline, part.blocks, MeasureKind::WholeRest)
        })
        .collect();

    expand_repeats(
        &main_path,
        MeasureProject {
            root,
            main,
            parts
        }
    )
}

/**
 * Expand repeats into a linear timeline.
 */
fn expand_repeats(
    main_path: &Path,
    mut project: MeasureProject
) -> Result<MeasureProject, ScoreError> {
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
                    return Err(link_err(
                        Some(main_path),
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
                return Err(link_err(
                    Some(main_path),
                    Some(line),
                    format!("repeat target `{label}` does not exist")
                ));
            };
            if target > index {
                return Err(link_err(
                    Some(main_path),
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
    let mut i = 0usize;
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

/**
 * Build a unique total order of blocks using BFS toposort.
 * Labels are interned to dense indices for the graph.
 * Errors on cycles or ambiguity.
 */
fn derive_block_order(
    main_path: &Path,
    main_blocks: &[MeasureBlock],
    parts: &[PartBlocks]
) -> Result<Vec<String>, ScoreError> {
    // convert block labels to dense indices
    let mut labels: Vec<String> = Vec::new();
    let mut index_of: HashMap<String, usize> = HashMap::new();
    let mut first_seen: Vec<LabelRef> = Vec::new();
    {
        let mut intern = |label: &str, path: &Path, line: usize| -> usize {
            if let Some(&index) = index_of.get(label) {
                return index;
            }
            let index = labels.len();
            labels.push(label.to_string());
            index_of.insert(label.to_string(), index);
            first_seen.push(LabelRef {
                path: path.to_path_buf(),
                line
            });
            index
        };

        for block in main_blocks {
            intern(&block.label, main_path, block.line);
        }
        for part in parts {
            for block in &part.blocks {
                intern(&block.label, &part.path, block.line);
            }
        }
    }
    let n = labels.len();
    if n == 0 {
        return Err(link_err(
            Some(main_path),
            None,
            "project must define at least one measure"
        ));
    }

    // construct dependency graph
    let mut adj: Vec<HashSet<usize>> = vec![HashSet::new(); n];
    let mut indegree = vec![0usize; n];
    {
        let mut add_edge = |from: usize, to: usize| {
            if adj[from].insert(to) {
                indegree[to] += 1;
            }
        };

        let mut add_sequence_edges = |blocks: &[MeasureBlock]| {
            for pair in blocks.windows(2) {
                let from = index_of[&pair[0].label];
                let to = index_of[&pair[1].label];
                add_edge(from, to);
            }
        };

        add_sequence_edges(main_blocks);
        for part in parts {
            add_sequence_edges(&part.blocks);
        }
    }

    // get initial 0-dependency nodes
    let mut zeros: Vec<usize> = (0..n).filter(|&i| indegree[i] == 0).collect();
    if zeros.len() > 1 {
        zeros.sort_unstable();
        let names: Vec<&str> = zeros.iter().map(|&i| labels[i].as_str()).collect();
        return Err(link_err(
            None,
            None,
            format!(
                "ambiguous measure order: {{{}}} have no unique ordering",
                names.join(", ")
            )
        ));
    }

    // topological sort
    let mut ready = zeros.into_iter().next();
    let mut order = Vec::with_capacity(n);
    let mut placed = vec![false; n];

    while let Some(index) = ready.take() {
        order.push(index);
        placed[index] = true;

        let mut newly_ready: Option<usize> = None;
        for &next in &adj[index] {
            indegree[next] -= 1;
            if indegree[next] == 0 {
                if let Some(prev) = newly_ready {
                    let mut names: Vec<&str> =
                        vec![labels[prev].as_str(), labels[next].as_str()];
                    names.sort_unstable();
                    return Err(link_err(
                        None,
                        None,
                        format!(
                            "ambiguous measure order: {{{}}} have no unique ordering",
                            names.join(", ")
                        )
                    ));
                }
                newly_ready = Some(next);
            }
        }
        ready = newly_ready;
    }

    if order.len() != n {
        let mut remaining: Vec<usize> = (0..n).filter(|&i| !placed[i]).collect();
        remaining.sort_unstable();
        let hint = &first_seen[remaining[0]];
        let names: Vec<&str> = remaining.iter().map(|&i| labels[i].as_str()).collect();
        return Err(link_err(
            Some(&hint.path),
            Some(hint.line),
            format!(
                "conflicting measure order (cycle involving {{{}}})",
                names.join(", ")
            )
        ));
    }

    Ok(order.into_iter().map(|i| labels[i].clone()).collect())
}

/**
 * Expand the timeline to include all measures across all blocks.
 * Each block expands to the max measure count across files.
 */
fn expand_timeline(
    block_order: &[String],
    main_blocks: &[MeasureBlock],
    parts: &[PartBlocks]
) -> Vec<MeasurePosition> {
    let mut widths = HashMap::new();
    let mut consider = |blocks: &[MeasureBlock]| {
        for block in blocks {
            let entry = widths.entry(block.label.clone()).or_insert(0);
            *entry = (*entry).max(block.measures.len());
        }
    };
    consider(main_blocks);
    for part in parts {
        consider(&part.blocks);
    }

    let mut timeline = Vec::new();
    for label in block_order {
        let width = widths[label];
        for index in 0..width {
            timeline.push(MeasurePosition {
                label: label.clone(),
                index
            });
        }
    }
    timeline
}

/**
 * Align measures to the full timeline.
 */
fn align_measures(
    timeline: &[MeasurePosition],
    blocks: Vec<MeasureBlock>,
    missing_kind: MeasureKind
) -> Vec<Measure> {
    let mut by_label: HashMap<String, MeasureBlock> = blocks
        .into_iter()
        .map(|block| (block.label.clone(), block))
        .collect();

    timeline
        .iter()
        .map(|position| {
            let label = measure_label(&position.label, position.index);
            if let Some(block) = by_label.get_mut(&position.label) {
                if position.index < block.measures.len() {
                    let measure = std::mem::take(&mut block.measures[position.index]);
                    return Measure {
                        label,
                        kind: MeasureKind::Source {
                            line: measure.line
                        },
                        commands: measure.body
                    };
                }
            }
            Measure {
                label,
                kind: missing_kind,
                commands: Vec::new()
            }
        })
        .collect()
}

/**
 * Group commands into labeled blocks.
 * A labeled measure starts a block. An unlabeled measure appends to
 * a block.
 */
fn split_blocks(
    commands: Vec<SpannedCommand>,
    path: Option<&Path>
) -> Result<Vec<MeasureBlock>, ScoreError> {
    let mut blocks = Vec::new();
    let mut current: Option<MeasureBlock> = None;

    for spanned in commands {
        match spanned.command {
            Command::Measure {
                label: Some(label)
            } => {
                if let Some(block) = current.take() {
                    blocks.push(block);
                }
                current = Some(MeasureBlock {
                    label,
                    line: spanned.line,
                    measures: vec![MeasureInBlock {
                        line: spanned.line,
                        body: Vec::new()
                    }]
                });
            }
            Command::Measure { label: None } => {
                let Some(block) = current.as_mut() else {
                    return Err(link_err(
                        path,
                        Some(spanned.line),
                        "unlabeled `measure` has no preceding labeled measure"
                    ));
                };
                block.measures.push(MeasureInBlock {
                    line: spanned.line,
                    body: Vec::new()
                });
            }
            other => {
                let Some(block) = current.as_mut() else {
                    return Err(link_err(
                        path,
                        Some(spanned.line),
                        format!(
                            "command `{}` appears before any measure",
                            other.keyword()
                        )
                    ));
                };
                let measure = block
                    .measures
                    .last_mut()
                    .expect("labeled block always has at least one measure");
                measure.body.push(SpannedCommand {
                    line: spanned.line,
                    command: other
                });
            }
        }
    }

    if let Some(block) = current {
        blocks.push(block);
    }

    Ok(blocks)
}

// TESTS

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::command::{Articulation, Frac, Pitch};
    use crate::types::project::CommandPart;
    use std::path::PathBuf;

    fn spanned(line: usize, command: Command) -> SpannedCommand {
        SpannedCommand { line, command }
    }

    fn project_with(main: Vec<SpannedCommand>, parts: Vec<CommandPart>) -> CommandProject {
        CommandProject {
            root: PathBuf::from("/score"),
            main,
            parts
        }
    }

    fn part(name: &str, commands: Vec<SpannedCommand>) -> CommandPart {
        CommandPart {
            path: PathBuf::from(format!("/score/{name}.score")),
            instrument: name.into(),
            commands
        }
    }

    fn labeled(line: usize, label: &str) -> SpannedCommand {
        spanned(
            line,
            Command::Measure {
                label: Some(label.into())
            }
        )
    }

    fn unlabeled(line: usize) -> SpannedCommand {
        spanned(line, Command::Measure { label: None })
    }

    fn note(line: usize) -> SpannedCommand {
        spanned(
            line,
            Command::Note {
                pitch: Pitch {
                    octave: 4,
                    degree: 1
                },
                modifier: None,
                dur: Frac {
                    value: 4,
                    dotted: false
                },
                articulation: Articulation::Default
            }
        )
    }

    fn rest(line: usize) -> SpannedCommand {
        spanned(
            line,
            Command::Rest {
                dur: Frac {
                    value: 4,
                    dotted: false
                }
            }
        )
    }

    #[test]
    fn pads_missing_part_measures_as_whole_rest() {
        let main = vec![
            labeled(1, "1"),
            spanned(2, Command::Tempo { bpm: 120.0 }),
            spanned(3, Command::Time { num: 4, denom: 4 }),
            labeled(4, "2"),
            labeled(5, "3")
        ];
        let piano = part(
            "piano",
            vec![labeled(2, "1"), note(3), labeled(4, "3"), rest(5)]
        );

        let linked = link(project_with(main, vec![piano])).unwrap();
        let measures = &linked.parts[0].measures;

        assert_eq!(measures.len(), 3);
        assert_eq!(measures[0].label, "1");
        assert_eq!(measures[0].commands, vec![note(3)]);
        assert_eq!(measures[0].kind, MeasureKind::Source { line: 2 });

        assert_eq!(measures[1].label, "2");
        assert!(measures[1].commands.is_empty());
        assert_eq!(measures[1].kind, MeasureKind::WholeRest);

        assert_eq!(measures[2].label, "3");
        assert_eq!(measures[2].commands, vec![rest(5)]);
        assert_eq!(measures[2].kind, MeasureKind::Source { line: 4 });
    }

    #[test]
    fn pads_sparse_main_with_empty_measures() {
        let main = vec![
            labeled(1, "1"),
            spanned(2, Command::Tempo { bpm: 100.0 }),
            labeled(3, "3")
        ];
        let piano = part(
            "piano",
            vec![
                labeled(2, "1"),
                note(3),
                labeled(4, "2"),
                note(5),
                labeled(6, "3"),
                rest(7)
            ]
        );

        let linked = link(project_with(main, vec![piano])).unwrap();
        assert_eq!(
            linked.main,
            vec![
                Measure {
                    label: "1".into(),
                    kind: MeasureKind::Source { line: 1 },
                    commands: vec![spanned(2, Command::Tempo { bpm: 100.0 })]
                },
                Measure {
                    label: "2".into(),
                    kind: MeasureKind::EmptyMain,
                    commands: vec![]
                },
                Measure {
                    label: "3".into(),
                    kind: MeasureKind::Source { line: 3 },
                    commands: vec![]
                }
            ]
        );
    }

    #[test]
    fn derives_order_across_sparse_files() {
        let main = vec![labeled(1, "1"), labeled(2, "3")];
        let piano = part(
            "piano",
            vec![labeled(2, "1"), note(3), labeled(4, "2"), note(5)]
        );
        let violin = part(
            "violin",
            vec![labeled(2, "2"), note(3), labeled(4, "3"), rest(5)]
        );

        let linked = link(project_with(main, vec![piano, violin])).unwrap();
        let labels: Vec<_> = linked.main.iter().map(|m| m.label.as_str()).collect();
        assert_eq!(labels, vec!["1", "2", "3"]);
        assert_eq!(linked.parts[0].measures.len(), 3);
        assert_eq!(linked.parts[1].measures.len(), 3);
    }

    #[test]
    fn expands_unlabeled_measures_to_max_block_width() {
        // main has a, unlabeled, then b. piano has a then b.
        // Block a has width 2, so piano pads the unlabeled measure.
        let main = vec![
            labeled(1, "a"),
            unlabeled(2),
            labeled(3, "b")
        ];
        let piano = part(
            "piano",
            vec![labeled(1, "a"), note(2), labeled(3, "b"), rest(4)]
        );

        let linked = link(project_with(main, vec![piano])).unwrap();
        assert_eq!(linked.main.len(), 3);
        assert_eq!(linked.main[0].label, "a");
        assert_eq!(linked.main[1].label, "");
        assert_eq!(linked.main[1].kind, MeasureKind::Source { line: 2 });
        assert_eq!(linked.main[2].label, "b");

        let piano_ms = &linked.parts[0].measures;
        assert_eq!(piano_ms.len(), 3);
        assert_eq!(piano_ms[0].commands, vec![note(2)]);
        assert_eq!(piano_ms[1].kind, MeasureKind::WholeRest);
        assert_eq!(piano_ms[1].label, "");
        assert_eq!(piano_ms[2].commands, vec![rest(4)]);
    }

    #[test]
    fn aligns_unlabeled_measures_across_parts() {
        let main = vec![labeled(1, "a"), labeled(2, "b")];
        let piano = part(
            "piano",
            vec![
                labeled(1, "a"),
                note(2),
                unlabeled(3),
                note(4),
                labeled(5, "b"),
                rest(6)
            ]
        );
        let violin = part(
            "violin",
            vec![
                labeled(1, "a"),
                note(2),
                unlabeled(3),
                rest(4),
                labeled(5, "b"),
                note(6)
            ]
        );

        let linked = link(project_with(main, vec![piano, violin])).unwrap();
        assert_eq!(linked.main.len(), 3);
        assert_eq!(linked.main[0].label, "a");
        assert_eq!(linked.main[1].label, "");
        assert_eq!(linked.main[1].kind, MeasureKind::EmptyMain);
        assert_eq!(linked.main[2].label, "b");

        assert_eq!(linked.parts[0].measures[1].commands, vec![note(4)]);
        assert_eq!(linked.parts[1].measures[1].commands, vec![rest(4)]);
    }

    #[test]
    fn rejects_unlabeled_measure_without_labeled_predecessor() {
        let main = vec![unlabeled(1)];
        let err = link(project_with(main, vec![])).unwrap_err();
        assert!(err.message.contains("no preceding labeled measure"));
    }

    #[test]
    fn rejects_ambiguous_measure_order() {
        let main = vec![labeled(1, "1")];
        let piano = part("piano", vec![labeled(2, "2")]);

        let err = link(project_with(main, vec![piano])).unwrap_err();
        assert!(err.message.contains("ambiguous measure order"));
    }

    #[test]
    fn rejects_conflicting_measure_order() {
        let main = vec![labeled(1, "1"), labeled(2, "2")];
        let piano = part("piano", vec![labeled(2, "2"), labeled(3, "1")]);

        let err = link(project_with(main, vec![piano])).unwrap_err();
        assert!(err.message.contains("conflicting measure order"));
    }

    #[test]
    fn rejects_duplicate_measure_in_main() {
        let main = vec![labeled(1, "1"), labeled(2, "1")];
        let err = link(project_with(main, vec![])).unwrap_err();
        assert!(err.message.contains("duplicate measure label"));
    }

    #[test]
    fn rejects_metadata_before_measure_in_main() {
        let main = vec![
            spanned(1, Command::Tempo { bpm: 120.0 }),
            labeled(2, "1")
        ];
        let err = link(project_with(main, vec![])).unwrap_err();
        assert!(err.message.contains("before any measure"));
    }

    #[test]
    fn rejects_empty_project_measures() {
        let err = link(project_with(vec![], vec![])).unwrap_err();
        assert!(err.message.contains("at least one measure"));
    }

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
        let main = vec![
            labeled(1, "a"),
            labeled(2, "b"),
            repeat(3, "a"),
            labeled(4, "c")
        ];
        let piano = part(
            "piano",
            vec![
                labeled(1, "a"),
                note(2),
                labeled(3, "b"),
                rest(4),
                labeled(5, "c"),
                note(6)
            ]
        );

        let linked = link(project_with(main, vec![piano])).unwrap();
        let labels: Vec<_> = linked.main.iter().map(|m| m.label.as_str()).collect();
        assert_eq!(labels, vec!["a", "b", "a", "b", "c"]);
        assert!(linked
            .main
            .iter()
            .all(|m| m
                .commands
                .iter()
                .all(|c| !matches!(c.command, Command::Repeat { .. }))));

        let piano_ms = &linked.parts[0].measures;
        assert_eq!(piano_ms.len(), 5);
        assert_eq!(piano_ms[0].commands, vec![note(2)]);
        assert_eq!(piano_ms[1].commands, vec![rest(4)]);
        assert_eq!(piano_ms[2].commands, vec![note(2)]);
        assert_eq!(piano_ms[3].commands, vec![rest(4)]);
        assert_eq!(piano_ms[4].commands, vec![note(6)]);
    }

    #[test]
    fn rejects_unknown_repeat_target() {
        let main = vec![labeled(1, "a"), labeled(2, "b"), repeat(3, "missing")];
        let err = link(project_with(main, vec![])).unwrap_err();
        assert!(err.message.contains("does not exist"));
    }

    #[test]
    fn rejects_forward_repeat_target() {
        let main = vec![labeled(1, "a"), repeat(2, "b"), labeled(3, "b")];
        let err = link(project_with(main, vec![])).unwrap_err();
        assert!(err.message.contains("must precede"));
    }

    #[test]
    fn rejects_multiple_repeats_in_one_measure() {
        let main = vec![
            labeled(1, "a"),
            labeled(2, "b"),
            repeat(3, "a"),
            repeat(4, "a")
        ];
        let err = link(project_with(main, vec![])).unwrap_err();
        assert!(err.message.contains("at most one"));
    }
}
