/*!
 * Parser stage:
 * Transforms score text to flat list of commands.
 */

use crate::types::command::{
    Articulation, Command, Dynamic, Frac, KeyLetter, Mode, Modifier, NotePitch, Pitch,
    SpannedCommand, SustainAction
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
    let mut last_pitch: Option<Pitch> = None;

    for (idx, raw_line) in source.lines().enumerate() {
        let line = idx + 1;
        let content = strip_comment(raw_line);

        for segment in content.split(';') {
            let segment = segment.trim();
            if segment.is_empty() {
                continue;
            }

            let tokens: Vec<&str> = segment.split_whitespace().collect();
            match tokens.first() {
                Some(&"notelist") => {
                    for command in parse_notelist(line, &tokens[1..], &mut last_pitch)? {
                        commands.push(SpannedCommand { line, command });
                    }
                }
                _ => {
                    let command = parse_command(line, &tokens, &mut last_pitch)?;
                    commands.push(SpannedCommand { line, command });
                }
            }
        }
    }

    Ok(commands)
}

fn parse_command(
    line: usize,
    tokens: &[&str],
    last_pitch: &mut Option<Pitch>
) -> Result<Command, ScoreError> {
    let (keyword, args) = tokens
        .split_first()
        .ok_or_else(|| err(line, "expected a command"))?;

    match *keyword {
        "instrument" => parse_instrument(line, args),
        "measure" => parse_measure(line, args),
        "tempo" => parse_tempo(line, args),
        "time" => parse_time(line, args),
        "key" => parse_key(line, args),
        "note" => parse_note(line, args, last_pitch),
        "gnote" => parse_gnote(line, args, last_pitch),
        "tie" => parse_tie(line, args),
        "rest" => parse_rest(line, args),
        "dynamic" => parse_dynamic(line, args),
        "autodynamic" => parse_autodynamic(line, args),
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

fn parse_note(
    line: usize,
    args: &[&str],
    last_pitch: &mut Option<Pitch>
) -> Result<Command, ScoreError> {
    let usage = "usage: note <duration> (<pitch> [modifier])+ [articulation]";
    if args.is_empty() {
        return Err(err(line, usage));
    }

    let mut end = args.len();
    let articulation = if is_articulation(args[end-1]) {
        end -= 1;
        parse_articulation(line, args[end])?
    } else {
        Articulation::Default
    };

    if end == 0 {
        return Err(err(line, "note is missing a duration"));
    }
    let dur = parse_frac(line, args[0])?;

    if end == 1 {
        return Err(err(line, "note is missing a pitch"));
    }

    let pitches = parse_pitch_list(line, &args[1..end], last_pitch)?;
    Ok(Command::Note {
        pitches,
        dur,
        articulation
    })
}

/**
 * Expand notelist into successive note commands.
 */
fn parse_notelist(
    line: usize,
    args: &[&str],
    last_pitch: &mut Option<Pitch>
) -> Result<Vec<Command>, ScoreError> {
    let usage = "usage: notelist <duration> (<pitch> [modifier])+ [articulation]";
    if args.is_empty() {
        return Err(err(line, usage));
    }

    let mut end = args.len();
    let articulation = if is_articulation(args[end-1]) {
        end -= 1;
        parse_articulation(line, args[end])?
    } else {
        Articulation::Default
    };

    if end == 0 {
        return Err(err(line, "notelist is missing a duration"));
    }

    let dur = parse_frac(line, args[0])?;
    let pitches = parse_pitch_list(line, &args[1..end], last_pitch)?;

    Ok(pitches
        .into_iter()
        .map(|pitch| Command::Note {
            pitches: vec![pitch],
            dur,
            articulation
        })
        .collect())
}

fn parse_pitch_list(
    line: usize,
    args: &[&str],
    last_pitch: &mut Option<Pitch>
) -> Result<Vec<NotePitch>, ScoreError> {
    if args.is_empty() {
        return Err(err(line, "expected at least one pitch"));
    }

    let mut pitches = Vec::new();
    let mut i = 0;
    while i < args.len() {
        let pitch = parse_pitch_token(line, args[i], last_pitch)?;
        i += 1;
        let modifier = if i < args.len() && is_modifier(args[i]) {
            let m = parse_modifier(line, args[i])?;
            i += 1;
            Some(m)
        } else {
            None
        };
        pitches.push(NotePitch { pitch, modifier });
    }

    Ok(pitches)
}

fn parse_gnote(
    line: usize,
    args: &[&str],
    last_pitch: &mut Option<Pitch>
) -> Result<Command, ScoreError> {
    let usage = "usage: gnote (<pitch> [modifier])+";
    if args.is_empty() {
        return Err(err(line, usage));
    }

    Ok(Command::Gnote {
        pitches: parse_pitch_list(line, args, last_pitch)?
    })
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

fn parse_autodynamic(line: usize, args: &[&str]) -> Result<Command, ScoreError> {
    const DEFAULT_PERCENT: u32 = 20;
    match args {
        [level] => Ok(Command::AutoDynamic {
            level: parse_dynamic_level(line, level)?,
            percent: DEFAULT_PERCENT
        }),
        [level, percent] => {
            let percent: u32 = percent
                .parse()
                .map_err(|_| err(line, "autodynamic percent must be an integer 0..=100"))?;
            if percent > 100 {
                return Err(err(line, "autodynamic percent must be an integer 0..=100"));
            }
            Ok(Command::AutoDynamic {
                level: parse_dynamic_level(line, level)?,
                percent
            })
        }
        _ => Err(err(line, "usage: autodynamic <level> [percent]"))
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

/**
 * Parse an absolute or relative pitch token.
 * Relative pitches resolve against last_pitch.
 */
fn parse_pitch_token(
    line: usize,
    token: &str,
    last_pitch: &mut Option<Pitch>
) -> Result<Pitch, ScoreError> {
    let pitch = if token.starts_with('+') || token.starts_with('-') {
        let Some(base) = *last_pitch else {
            return Err(err(
                line,
                format!("relative pitch `{token}` has no preceding pitch")
            ));
        };
        let steps: i32 = token.parse().map_err(|_| {
            err(
                line,
                format!("invalid relative pitch `{token}` (expected +N or -N)")
            )
        })?;
        offset_pitch(line, base, steps)?
    } else {
        parse_absolute_pitch(line, token)?
    };
    *last_pitch = Some(pitch);
    Ok(pitch)
}

fn parse_absolute_pitch(line: usize, token: &str) -> Result<Pitch, ScoreError> {
    if token.len() != 2 || !token.chars().all(|c| c.is_ascii_digit()) {
        return Err(err(
            line,
            format!("invalid pitch `{token}` (expected two digits, e.g. 41, or relative +N/-N)")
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

/**
 * Shift a pitch by steps, wrapping degree and carrying octave.
 */
fn offset_pitch(line: usize, base: Pitch, steps: i32) -> Result<Pitch, ScoreError> {
    // convert pitch to single integer
    let linear = i32::from(base.octave-1)*7 + i32::from(base.degree-1) + steps;
    if linear < 0 || linear > 7*7+6 {
        return Err(err(
            line,
            format!(
                "relative offset from {}{} by {steps:+} is out of range",
                base.octave, base.degree
            )
        ));
    }
    Ok(Pitch {
        octave: (linear/7+1) as u8,
        degree: (linear%7+1) as u8
    })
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

fn is_articulation(token: &str) -> bool {
    matches!(token, "default" | "stacc" | "leg" | "roll" | "acc")
}

fn parse_articulation(line: usize, token: &str) -> Result<Articulation, ScoreError> {
    match token {
        "default" => Ok(Articulation::Default),
        "stacc" => Ok(Articulation::Staccato),
        "leg" => Ok(Articulation::Legato),
        "roll" => Ok(Articulation::Roll),
        "acc" => Ok(Articulation::Accent),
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
    use crate::test_helpers::{default_rest, frac, gnote, note, pitch, rest, spanned};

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
                spanned(
                    1,
                    Command::Measure {
                        label: Some("a-1".into())
                    }
                ),
                spanned(2, Command::Tempo { bpm: 100.0 }),
                spanned(3, Command::Time { num: 3, denom: 4 }),
                spanned(
                    4,
                    Command::Key {
                        tonic: KeyLetter::C,
                        modifier: None,
                        mode: Mode::Minor
                    }
                ),
                spanned(
                    5,
                    Command::Measure {
                        label: Some("b_2".into())
                    }
                ),
                spanned(6, Command::Time { num: 4, denom: 4 })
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
    note 4 41 43
    note 8 42 stacc
    note 8 43
    note 4 43 nat
measure
    dynamic f
    sustain reset
    note 4. 31 sharp
    note 8 31
    rest 4
    sustain end
";
        let commands = parse_str(source).unwrap();
        assert_eq!(
            commands,
            vec![
                spanned(
                    1,
                    Command::Instrument {
                        name: "piano".into()
                    }
                ),
                spanned(
                    2,
                    Command::Measure {
                        label: Some("a-1".into())
                    }
                ),
                spanned(
                    3,
                    Command::Dynamic {
                        level: Dynamic::P,
                        fade: true
                    }
                ),
                spanned(
                    4,
                    Command::Sustain {
                        action: SustainAction::Begin
                    }
                ),
                spanned(
                    5,
                    note(
                        vec![pitch(4, 1, None), pitch(4, 3, None)],
                        frac(4, false),
                        Articulation::Default
                    )
                ),
                spanned(
                    6,
                    note(
                        vec![pitch(4, 2, None)],
                        frac(8, false),
                        Articulation::Staccato
                    )
                ),
                spanned(
                    7,
                    note(
                        vec![pitch(4, 3, None)],
                        frac(8, false),
                        Articulation::Default
                    )
                ),
                spanned(
                    8,
                    note(
                        vec![pitch(4, 3, Some(Modifier::Nat))],
                        frac(4, false),
                        Articulation::Default
                    )
                ),
                spanned(9, Command::Measure { label: None }),
                spanned(
                    10,
                    Command::Dynamic {
                        level: Dynamic::F,
                        fade: false
                    }
                ),
                spanned(
                    11,
                    Command::Sustain {
                        action: SustainAction::Reset
                    }
                ),
                spanned(
                    12,
                    note(
                        vec![pitch(3, 1, Some(Modifier::Sharp))],
                        frac(4, true),
                        Articulation::Default
                    )
                ),
                spanned(
                    13,
                    note(
                        vec![pitch(3, 1, None)],
                        frac(8, false),
                        Articulation::Default
                    )
                ),
                default_rest(14),
                spanned(
                    15,
                    Command::Sustain {
                        action: SustainAction::End
                    }
                )
            ]
        );
    }

    #[test]
    fn parses_gnote() {
        let commands = parse_str("gnote 43 42\ngnote 43 sharp\n").unwrap();
        assert_eq!(
            commands,
            vec![
                spanned(
                    1,
                    gnote(vec![
                        pitch(4, 3, None),
                        pitch(4, 2, None)
                    ])
                ),
                spanned(2, gnote(vec![pitch(4, 3, Some(Modifier::Sharp))]))
            ]
        );
    }

    #[test]
    fn parses_notelist() {
        let commands = parse_str("notelist 8 41 42 sharp 43 stacc\n").unwrap();
        assert_eq!(
            commands,
            vec![
                spanned(
                    1,
                    note(
                        vec![pitch(4, 1, None)],
                        frac(8, false),
                        Articulation::Staccato
                    )
                ),
                spanned(
                    1,
                    note(
                        vec![pitch(4, 2, Some(Modifier::Sharp))],
                        frac(8, false),
                        Articulation::Staccato
                    )
                ),
                spanned(
                    1,
                    note(
                        vec![pitch(4, 3, None)],
                        frac(8, false),
                        Articulation::Staccato
                    )
                )
            ]
        );
    }

    #[test]
    fn rejects_invalid_notelist() {
        let err = parse_str("notelist 8\n").unwrap_err();
        assert!(err.message.contains("expected at least one pitch"));

        let err = parse_str("notelist stacc\n").unwrap_err();
        assert!(err.message.contains("notelist is missing a duration"));
    }

    #[test]
    fn parses_relative_pitches() {
        let commands = parse_str(
            "\
notelist 8 41 +3 +3
rest 4
note 4 +1
note 4 45 +3 -3
note 4 41 +2 +2
"
        )
        .unwrap();
        assert_eq!(
            commands,
            vec![
                spanned(
                    1,
                    note(
                        vec![pitch(4, 1, None)],
                        frac(8, false),
                        Articulation::Default
                    )
                ),
                spanned(
                    1,
                    note(
                        vec![pitch(4, 4, None)],
                        frac(8, false),
                        Articulation::Default
                    )
                ),
                spanned(
                    1,
                    note(
                        vec![pitch(4, 7, None)],
                        frac(8, false),
                        Articulation::Default
                    )
                ),
                spanned(2, rest(frac(4, false))),
                spanned(
                    3,
                    note(
                        vec![pitch(5, 1, None)],
                        frac(4, false),
                        Articulation::Default
                    )
                ),
                spanned(
                    4,
                    note(
                        vec![
                            pitch(4, 5, None),
                            pitch(5, 1, None),
                            pitch(4, 5, None)
                        ],
                        frac(4, false),
                        Articulation::Default
                    )
                ),
                spanned(
                    5,
                    note(
                        vec![
                            pitch(4, 1, None),
                            pitch(4, 3, None),
                            pitch(4, 5, None)
                        ],
                        frac(4, false),
                        Articulation::Default
                    )
                )
            ]
        );

    }

    #[test]
    fn rejects_invalid_relative_pitches() {
        let err = parse_str("note 4 +3\n").unwrap_err();
        assert!(err.message.contains("no preceding pitch"));

        let err = parse_str("note 4 87; note 4 +1\n").unwrap_err();
        assert!(err.message.contains("out of range"));
    }

    #[test]
    fn rejects_invalid_gnote() {
        let err = parse_str("gnote\n").unwrap_err();
        assert!(err.message.contains("usage: gnote"));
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
                spanned(
                    1,
                    Command::Measure {
                        label: Some("x".into())
                    }
                ),
                spanned(
                    2,
                    Command::Repeat {
                        label: "y".into()
                    }
                )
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
    fn parses_accent() {
        let commands = parse_str("note 4 41 acc\n").unwrap();
        assert_eq!(
            commands[0].command,
            note(
                vec![pitch(4, 1, None)],
                frac(4, false),
                Articulation::Accent
            )
        );
    }

    #[test]
    fn parses_autodynamic() {
        assert_eq!(
            parse_str("autodynamic mf 15\n").unwrap(),
            vec![spanned(
                1,
                Command::AutoDynamic {
                    level: Dynamic::Mf,
                    percent: 15
                }
            )]
        );
        assert_eq!(
            parse_str("autodynamic mf\n").unwrap(),
            vec![spanned(
                1,
                Command::AutoDynamic {
                    level: Dynamic::Mf,
                    percent: 20
                }
            )]
        );
    }

    #[test]
    fn parses_semicolon_separated_commands() {
        let source = "\
instrument piano
measure 1; dynamic p; note 4 41; note 8 42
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
        assert_eq!(commands[5].command, rest(frac(4, false)));
    }
}
