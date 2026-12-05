/*!
 * Loader stage:
 * Reads files in a directory, parses, and converts to a CommandProject.
 */

use std::fs;
use std::path::{Path, PathBuf};

use crate::pipeline::parser::parse_str;
use crate::types::command::{Command, SpannedCommand};
use crate::types::error::ScoreError;
use crate::types::project::{CommandProject, CommandPart};

/**
 * Load a score directory into a CommandProject.
 * Expects exactly one `main.score` and zero or more other `*.score` part files.
 */
pub fn load(root: &Path) -> Result<CommandProject, ScoreError> {
    if !root.is_dir() {
        return Err(ScoreError::new(
            Some(root),
            None,
            "expected a score directory"
        ));
    }

    let (main_path, part_paths) = discover(root)?;

    let main = parse_score_file(&main_path)?;
    validate_main(&main_path, &main)?;

    let mut parts = Vec::new();
    for path in part_paths {
        let mut commands = parse_score_file(&path)?;
        let instrument = take_instrument(&path, &mut commands)?;
        parts.push(CommandPart {
            path,
            instrument,
            commands
        });
    }

    Ok(CommandProject {
        root: root.to_path_buf(),
        main,
        parts
    })
}

fn discover(root: &Path) -> Result<(PathBuf, Vec<PathBuf>), ScoreError> {
    let mut main_path: Option<PathBuf> = None;
    let mut part_paths = Vec::new();

    let entries = fs::read_dir(root).map_err(|err| {
        ScoreError::new(Some(root), None, format!("failed to read directory: {err}"))
    })?;

    for entry in entries {
        let entry = entry.map_err(|err| {
            ScoreError::new(
                Some(root),
                None,
                format!("failed to read directory entry: {err}")
            )
        })?;
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        if !name.ends_with(".score") {
            continue;
        }

        if name == "main.score" {
            if main_path.is_some() {
                return Err(ScoreError::new(
                    Some(&path),
                    None,
                    "duplicate main.score"
                ));
            }
            main_path = Some(path);
        } else {
            part_paths.push(path);
        }
    }

    let Some(main_path) = main_path else {
        return Err(ScoreError::new(
            Some(root),
            None,
            "missing main.score"
        ));
    };

    part_paths.sort();
    Ok((main_path, part_paths))
}

fn parse_score_file(path: &Path) -> Result<Vec<SpannedCommand>, ScoreError> {
    let source = fs::read_to_string(path).map_err(|err| {
        ScoreError::new(Some(path), None, format!("failed to read file: {err}"))
    })?;

    parse_str(&source).map_err(|mut err| {
        err.path = Some(path.to_path_buf());
        err
    })
}

fn validate_main(path: &Path, commands: &[SpannedCommand]) -> Result<(), ScoreError> {
    for spanned in commands {
        match &spanned.command {
            Command::Instrument { .. }
            | Command::Note { .. }
            | Command::SNote { .. }
            | Command::Rest { .. }
            | Command::Tie { .. }
            | Command::Dynamic { .. }
            | Command::Sustain { .. } => {
                return Err(ScoreError::new(
                    Some(path),
                    Some(spanned.line),
                    format!(
                        "`main.score` cannot contain {}",
                        spanned.command.keyword()
                    )
                ));
            }
            Command::Measure { .. }
            | Command::Tempo { .. }
            | Command::Time { .. }
            | Command::Key { .. }
            | Command::Repeat { .. } => {}
        }
    }
    Ok(())
}

/**
 * Require a leading instrument, move its name out, and strip that command
 * so part commands are measure content only.
 */
fn take_instrument(path: &Path, commands: &mut Vec<SpannedCommand>) -> Result<String, ScoreError> {
    let Some(first) = commands.first() else {
        return Err(ScoreError::new(Some(path), None, "part file is empty"));
    };

    if !matches!(first.command, Command::Instrument { .. }) {
        return Err(ScoreError::new(
            Some(path),
            Some(first.line),
            "part file must start with `instrument`"
        ));
    }

    let header = commands.remove(0);
    let Command::Instrument { name: instrument } = header.command else {
        unreachable!("checked Instrument above")
    };

    for spanned in commands.iter() {
        if matches!(spanned.command, Command::Instrument { .. }) {
            return Err(ScoreError::new(
                Some(path),
                Some(spanned.line),
                "part file may only declare `instrument` once"
            ));
        }
        if matches!(
            spanned.command,
            Command::Tempo { .. }
                | Command::Time { .. }
                | Command::Key { .. }
                | Command::Repeat { .. }
        ) {
            return Err(ScoreError::new(
                Some(path),
                Some(spanned.line),
                format!(
                    "part file cannot contain {} (belongs in main.score)",
                    spanned.command.keyword()
                )
            ));
        }
    }

    Ok(instrument)
}

// TESTS

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{SystemTime, UNIX_EPOCH};

    fn temp_root(name: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_nanos();
        let root = std::env::temp_dir().join(format!("music_compiler_{name}_{nanos}"));
        fs::create_dir_all(&root).unwrap();
        root
    }

    fn write(root: &Path, name: &str, contents: &str) {
        fs::write(root.join(name), contents).unwrap();
    }

    #[test]
    fn loads_main_and_parts() {
        let root = temp_root("ok");
        write(
            &root,
            "main.score",
            "\
measure 1
    tempo 100
    time 3 4
    key c minor
"
        );
        write(
            &root,
            "piano.score",
            "\
instrument piano
measure 1
    note 41 4
    rest 2
"
        );
        write(
            &root,
            "violin.score",
            "\
instrument violin
measure 1
    note 15 4
"
        );

        let project = load(&root).unwrap();
        assert_eq!(project.parts.len(), 2);
        assert_eq!(project.parts[0].instrument, "piano");
        assert_eq!(project.parts[1].instrument, "violin");
        assert_eq!(project.main.len(), 4);

        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn requires_main_score() {
        let root = temp_root("no_main");
        write(&root, "piano.score", "instrument piano\nmeasure 1\nrest 4\n");
        let err = load(&root).unwrap_err();
        assert!(err.message.contains("missing main.score"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejects_notes_in_main() {
        let root = temp_root("main_notes");
        write(
            &root,
            "main.score",
            "\
measure 1
    note 41 4
"
        );
        write(&root, "piano.score", "instrument piano\nmeasure 1\nrest 4\n");
        let err = load(&root).unwrap_err();
        assert!(err.message.contains("cannot contain note"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejects_part_without_instrument_first() {
        let root = temp_root("bad_part");
        write(&root, "main.score", "measure 1\ntempo 120\ntime 4 4\nkey c major\n");
        write(&root, "piano.score", "measure 1\nrest 4\n");
        let err = load(&root).unwrap_err();
        assert!(err.message.contains("must start with `instrument`"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn rejects_repeat_in_part() {
        let root = temp_root("part_repeat");
        write(&root, "main.score", "measure 1\ntempo 120\ntime 4 4\nkey c major\n");
        write(
            &root,
            "piano.score",
            "\
instrument piano
measure 1
    repeat 1
    rest 4
"
        );
        let err = load(&root).unwrap_err();
        assert!(err.message.contains("cannot contain repeat"));
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn allows_repeat_in_main() {
        let root = temp_root("main_repeat");
        write(
            &root,
            "main.score",
            "\
measure 1
    tempo 120
    time 4 4
    key c major
measure 2
    repeat 1
"
        );
        write(&root, "piano.score", "instrument piano\nmeasure 1\nrest 1\nmeasure 2\nrest 1\n");
        let project = load(&root).unwrap();
        assert!(project.main.iter().any(|c| matches!(
            c.command,
            Command::Repeat { .. }
        )));
        fs::remove_dir_all(&root).unwrap();
    }
}
