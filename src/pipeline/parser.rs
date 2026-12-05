/*!
 * Parser stage:
 * Transforms score text to flat list of commands.
 */

use crate::types::command::{
    Articulation, Command, Dynamic, Frac, KeyLetter, Mode, Modifier, Pitch, SpannedCommand,
    SustainAction
};
use crate::types::error::ScoreError;

/**
 * Parse a score text into a flat list of commands.
 * Commands are separated by newlines or semicolons.
 */
pub fn parse_str(source: &str) -> Result<Vec<SpannedCommand>, ScoreError> {
    fn strip_comment(line: &str) -> &str {
        match line.find("//") {
            Some(i) => &line[..i],
            None => line
        }
    }

    let mut commands = Vec::new();

    for (idx, raw_line) in source.lines().enumerate() {
        let line = idx + 1;
        let content = strip_comment(raw_line);

        for segment in content.split(';') {
            let segment = segment.trim();
            if segment.is_empty() {
                continue;
            }

            let tokens: Vec<&str> = segment.split_whitespace().collect();
            let command = parse_command(line, &tokens)?;
            commands.push(SpannedCommand { line, command });
        }
    }

    Ok(commands)
}

fn parse_command(line: usize, tokens: &[&str]) -> Result<Command, ScoreError> {
    let (keyword, args) = tokens
        .split_first()
        .ok_or_else(|| err(line, "expected a command"))?;

    match *keyword {
        "instrument" => parse_instrument(line, args),
        "measure" => parse_measure(line, args),
        "tempo" => parse_tempo(line, args),
        "time" => parse_time(line, args),
        "key" => parse_key(line, args),
        "note" => parse_note(line, args),
        "snote" => parse_snote(line, args),
        "tie" => parse_tie(line, args),
        "rest" => parse_rest(line, args),
        "dynamic" => parse_dynamic(line, args),
        "sustain" => parse_sustain(line, args),
        "repeat" => parse_repeat(line, args),
        other => Err(err(line, format!("unknown command `{other}`")))
    }
}

fn parse_instrument(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    match args {
        [name] => Ok(Command::Instrument {
            name: (*name).to_string()
        }),
        _ => Err(err(line, "usage: instrument <name>"))
    }
}

fn parse_measure(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    match args {
        [] => Ok(Command::Measure { label: None }),
        [label] if is_measure_label(label) => Ok(Command::Measure {
            label: Some((*label).to_string())
        }),
        [_] => Err(err(
            line,
            "measure label must be alphanumeric, `_`, or `-`"
        )),
        _ => Err(err(line, "usage: measure [label]"))
    }
}

fn parse_tempo(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    match args {
        [bpm] => {
            let bpm: f64 = bpm
                .parse()
                .map_err(|_| err(line, format!("invalid tempo `{bpm}`")))?;
            if !bpm.is_finite() || bpm <= 0.0 {
                return Err(err(line, "tempo must be a positive number"));
            }
            Ok(Command::Tempo { bpm })
        }
        _ => Err(err(line, "usage: tempo <bpm>"))
    }
}

fn parse_time(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    match args {
        [num, denom] => {
            let num: u32 = num
                .parse()
                .map_err(|_| err(line, format!("invalid time numerator `{num}`")))?;
            let denom: u32 = denom
                .parse()
                .map_err(|_| err(line, format!("invalid time denominator `{denom}`")))?;
            if num == 0 || denom == 0 {
                return Err(err(line, "time signature values must be positive"));
            }
            Ok(Command::Time { num, denom })
        }
        _ => Err(err(line, "usage: time <num> <denom>"))
    }
}

fn parse_key(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    match args {
        [tonic, mode] => Ok(Command::Key {
            tonic: parse_key_letter(line, tonic)?,
            modifier: None,
            mode: parse_mode(line, mode)?
        }),
        [tonic, modifier, mode] => Ok(Command::Key {
            tonic: parse_key_letter(line, tonic)?,
            modifier: Some(parse_modifier(line, modifier)?),
            mode: parse_mode(line, mode)?
        }),
        _ => Err(err(
            line,
            "usage: key <letter> <mode> or key <letter> <modifier> <mode>"
        ))
    }
}

fn parse_note(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    if args.is_empty() {
        return Err(err(
            line,
            "usage: note <pitch> [modifier] <duration> [articulation]"
        ));
    }

    let mut i = 0;
    let pitch = parse_pitch(line, args[i])?;
    i += 1;

    let modifier = if i < args.len() && is_modifier(args[i]) {
        let m = parse_modifier(line, args[i])?;
        i += 1;
        Some(m)
    } else {
        None
    };

    if i >= args.len() {
        return Err(err(line, "note is missing a duration"));
    }
    let dur = parse_frac(line, args[i])?;
    i += 1;

    let articulation = if i < args.len() {
        let a = parse_articulation(line, args[i])?;
        i += 1;
        a
    } else {
        Articulation::Default
    };

    if i != args.len() {
        return Err(err(
            line,
            "usage: note <pitch> [modifier] <duration> [articulation]"
        ));
    }

    Ok(Command::Note {
        pitch,
        modifier,
        dur,
        articulation
    })
}

fn parse_snote(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    if args.is_empty() {
        return Err(err(
            line,
            "usage: snote <pitch> [modifier]"
        ));
    }

    let mut i = 0;
    let pitch = parse_pitch(line, args[i])?;
    i += 1;

    let modifier = if i < args.len() && is_modifier(args[i]) {
        let m = parse_modifier(line, args[i])?;
        i += 1;
        Some(m)
    } else {
        None
    };

    if i != args.len() {
        return Err(err(line, "usage: snote <pitch> [modifier]"));
    }

    Ok(Command::SNote { pitch, modifier })
}

fn parse_tie(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    match args {
        [dur] => Ok(Command::Tie {
            dur: parse_frac(line, dur)?
        }),
        _ => Err(err(line, "usage: tie <duration>"))
    }
}

fn parse_rest(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    match args {
        [dur] => Ok(Command::Rest {
            dur: parse_frac(line, dur)?
        }),
        _ => Err(err(line, "usage: rest <duration>"))
    }
}

fn parse_dynamic(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    match args {
        [level] => Ok(Command::Dynamic {
            level: parse_dynamic_level(line, level)?,
            fade: false
        }),
        [level, "fade"] => Ok(Command::Dynamic {
            level: parse_dynamic_level(line, level)?,
            fade: true
        }),
        _ => Err(err(line, "usage: dynamic <level> [fade]"))
    }
}

fn parse_sustain(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    match args {
        ["begin"] => Ok(Command::Sustain {
            action: SustainAction::Begin
        }),
        ["reset"] => Ok(Command::Sustain {
            action: SustainAction::Reset
        }),
        ["end"] => Ok(Command::Sustain {
            action: SustainAction::End
        }),
        _ => Err(err(line, "usage: sustain <begin|reset|end>"))
    }
}

fn parse_repeat(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    match args {
        [label] if is_measure_label(label) => Ok(Command::Repeat {
            label: (*label).to_string()
        }),
        [_] => Err(err(
            line,
            "repeat label must be alphanumeric, `_`, or `-`"
        )),
        _ => Err(err(line, "usage: repeat <label>"))
    }
}

fn parse_pitch(line: usize, token: &str) -> Result<Pitch, ScoreError> {
    if token.len() != 2 || !token.chars().all(|c| c.is_ascii_digit()) {
        return Err(err(
            line,
            format!("invalid pitch `{token}` (expected two digits, e.g. 41)")
        ));
    }
    let bytes = token.as_bytes();
    let octave = bytes[0] - b'0';
    let degree = bytes[1] - b'0';
    if !(1..=8).contains(&octave) {
        return Err(err(line, format!("octave must be 1–8, got {octave}")));
    }
    if !(1..=7).contains(&degree) {
        return Err(err(line, format!("scale degree must be 1–7, got {degree}")));
    }
    Ok(Pitch { octave, degree })
}

fn parse_frac(line: usize, token: &str) -> Result<Frac, ScoreError> {
    let (number, dotted) = match token.strip_suffix('.') {
        Some(number) => (number, true),
        None => (token, false)
    };

    let value: u8 = number
        .parse()
        .map_err(|_| err(line, format!("invalid duration `{token}`")))?;

    match value {
        1 | 2 | 4 | 8 | 12 | 16 => Ok(Frac { value, dotted }),
        _ => Err(err(
            line,
            format!("duration must be one of 1, 2, 4, 8, 12, 16 (got {value})")
        ))
    }
}

fn parse_key_letter(line: usize, token: &str) -> Result<KeyLetter, ScoreError> {
    match token {
        "a" => Ok(KeyLetter::A),
        "b" => Ok(KeyLetter::B),
        "c" => Ok(KeyLetter::C),
        "d" => Ok(KeyLetter::D),
        "e" => Ok(KeyLetter::E),
        "f" => Ok(KeyLetter::F),
        "g" => Ok(KeyLetter::G),
        _ => Err(err(line, format!("invalid key letter `{token}`")))
    }
}

fn parse_mode(line: usize, token: &str) -> Result<Mode, ScoreError> {
    match token {
        "major" => Ok(Mode::Major),
        "minor" => Ok(Mode::Minor),
        _ => Err(err(line, format!("invalid mode `{token}`")))
    }
}

fn is_modifier(token: &str) -> bool {
    matches!(token, "nat" | "sharp" | "flat")
}

fn parse_modifier(line: usize, token: &str) -> Result<Modifier, ScoreError> {
    match token {
        "nat" => Ok(Modifier::Nat),
        "sharp" => Ok(Modifier::Sharp),
        "flat" => Ok(Modifier::Flat),
        _ => Err(err(line, format!("invalid modifier `{token}`")))
    }
}

fn parse_articulation(line: usize, token: &str) -> Result<Articulation, ScoreError> {
    match token {
        "default" => Ok(Articulation::Default),
        "staccato" => Ok(Articulation::Staccato),
        "legato" => Ok(Articulation::Legato),
        _ => Err(err(line, format!("invalid articulation `{token}`")))
    }
}

fn parse_dynamic_level(line: usize, token: &str) -> Result<Dynamic, ScoreError> {
    match token {
        "pp" => Ok(Dynamic::Pp),
        "p" => Ok(Dynamic::P),
        "mp" => Ok(Dynamic::Mp),
        "mf" => Ok(Dynamic::Mf),
        "f" => Ok(Dynamic::F),
        "ff" => Ok(Dynamic::Ff),
        _ => Err(err(line, format!("invalid dynamic `{token}`")))
    }
}

fn is_measure_label(s: &str) -> bool {
    !s.is_empty()
        && s.chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
}

fn err(line: usize, message: impl Into<String>) -> ScoreError {
    ScoreError::at_line(line, message)
}

// TESTS

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_main() {
        let source = "\
measure a-1
    tempo 100
    time 3 4
    key c minor
measure b_2
    time 4 4
";
        let commands = parse_str(source).unwrap();
        assert_eq!(
            commands,
            vec![
                SpannedCommand {
                    line: 1,
                    command: Command::Measure {
                        label: Some("a-1".into())
                    }
                },
                SpannedCommand {
                    line: 2,
                    command: Command::Tempo { bpm: 100.0 }
                },
                SpannedCommand {
                    line: 3,
                    command: Command::Time { num: 3, denom: 4 }
                },
                SpannedCommand {
                    line: 4,
                    command: Command::Key {
                        tonic: KeyLetter::C,
                        modifier: None,
                        mode: Mode::Minor
                    }
                },
                SpannedCommand {
                    line: 5,
                    command: Command::Measure {
                        label: Some("b_2".into())
                    }
                },
                SpannedCommand {
                    line: 6,
                    command: Command::Time { num: 4, denom: 4 }
                }
            ]
        );
    }

    #[test]
    fn parses_part() {
        let source = "\
instrument piano
measure a-1
    dynamic p fade
    sustain begin
    note 41 4
    snote 43
    note 42 8 staccato
    note 43 8
    note 43 nat 4
measure
    dynamic f
    sustain reset
    note 31 sharp 4.
    note 31 8
    rest 4
    sustain end
";
        let commands = parse_str(source).unwrap();
        assert_eq!(
            commands,
            vec![
                SpannedCommand {
                    line: 1,
                    command: Command::Instrument {
                        name: "piano".into()
                    }
                },
                SpannedCommand {
                    line: 2,
                    command: Command::Measure {
                        label: Some("a-1".into())
                    }
                },
                SpannedCommand {
                    line: 3,
                    command: Command::Dynamic {
                        level: Dynamic::P,
                        fade: true
                    }
                },
                SpannedCommand {
                    line: 4,
                    command: Command::Sustain {
                        action: SustainAction::Begin
                    }
                },
                SpannedCommand {
                    line: 5,
                    command: Command::Note {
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
                },
                SpannedCommand {
                    line: 6,
                    command: Command::SNote {
                        pitch: Pitch {
                            octave: 4,
                            degree: 3
                        },
                        modifier: None
                    }
                },
                SpannedCommand {
                    line: 7,
                    command: Command::Note {
                        pitch: Pitch {
                            octave: 4,
                            degree: 2
                        },
                        modifier: None,
                        dur: Frac {
                            value: 8,
                            dotted: false
                        },
                        articulation: Articulation::Staccato
                    }
                },
                SpannedCommand {
                    line: 8,
                    command: Command::Note {
                        pitch: Pitch {
                            octave: 4,
                            degree: 3
                        },
                        modifier: None,
                        dur: Frac {
                            value: 8,
                            dotted: false
                        },
                        articulation: Articulation::Default
                    }
                },
                SpannedCommand {
                    line: 9,
                    command: Command::Note {
                        pitch: Pitch {
                            octave: 4,
                            degree: 3
                        },
                        modifier: Some(Modifier::Nat),
                        dur: Frac {
                            value: 4,
                            dotted: false
                        },
                        articulation: Articulation::Default
                    }
                },
                SpannedCommand {
                    line: 10,
                    command: Command::Measure { label: None }
                },
                SpannedCommand {
                    line: 11,
                    command: Command::Dynamic {
                        level: Dynamic::F,
                        fade: false
                    }
                },
                SpannedCommand {
                    line: 12,
                    command: Command::Sustain {
                        action: SustainAction::Reset
                    }
                },
                SpannedCommand {
                    line: 13,
                    command: Command::Note {
                        pitch: Pitch {
                            octave: 3,
                            degree: 1
                        },
                        modifier: Some(Modifier::Sharp),
                        dur: Frac {
                            value: 4,
                            dotted: true
                        },
                        articulation: Articulation::Default
                    }
                },
                SpannedCommand {
                    line: 14,
                    command: Command::Note {
                        pitch: Pitch {
                            octave: 3,
                            degree: 1
                        },
                        modifier: None,
                        dur: Frac {
                            value: 8,
                            dotted: false
                        },
                        articulation: Articulation::Default
                    }
                },
                SpannedCommand {
                    line: 15,
                    command: Command::Rest {
                        dur: Frac {
                            value: 4,
                            dotted: false
                        }
                    }
                },
                SpannedCommand {
                    line: 16,
                    command: Command::Sustain {
                        action: SustainAction::End
                    }
                }
            ]
        );
    }

    #[test]
    fn strips_comments_and_ignores_blank_lines() {
        let source = "\
// header
instrument piano // part

measure 1
";
        let commands = parse_str(source).unwrap();
        assert_eq!(commands.len(), 2);
        assert_eq!(commands[0].line, 2);
        assert_eq!(commands[1].line, 4);
    }

    #[test]
    fn parses_repeat() {
        let commands = parse_str("measure x\n    repeat y\n").unwrap();
        assert_eq!(
            commands,
            vec![
                SpannedCommand {
                    line: 1,
                    command: Command::Measure {
                        label: Some("x".into())
                    }
                },
                SpannedCommand {
                    line: 2,
                    command: Command::Repeat {
                        label: "y".into()
                    }
                }
            ]
        );
    }

    #[test]
    fn rejects_invalid_repeat_labels() {
        let err = parse_str("repeat verse.1\n").unwrap_err();
        assert!(err.message.contains("repeat label must be"));
    }

    #[test]
    fn rejects_invalid_measure_labels() {
        let err = parse_str("measure verse.1\n").unwrap_err();
        assert!(err.message.contains("measure label must be"));
    }

    #[test]
    fn parses_semicolon_separated_commands() {
        let source = "\
instrument piano
measure 1; dynamic p; note 41 4; note 42 8
rest 4;
";
        let commands = parse_str(source).unwrap();
        assert_eq!(commands.len(), 6);
        assert_eq!(commands[0].line, 1);
        assert_eq!(commands[1].line, 2);
        assert_eq!(commands[2].line, 2);
        assert_eq!(commands[3].line, 2);
        assert_eq!(commands[4].line, 2);
        assert_eq!(commands[5].line, 3);
        assert_eq!(
            commands[2].command,
            Command::Dynamic {
                level: Dynamic::P,
                fade: false
            }
        );
        assert_eq!(
            commands[5].command,
            Command::Rest {
                dur: Frac {
                    value: 4,
                    dotted: false
                }
            }
        );
    }
}
