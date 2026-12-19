/*!
 * Convert an unexpanded MeasureProject into a ferraus Score.
 */

use std::collections::HashMap;
use std::path::Path;

use ferraus_score::model::{
    Clef, Event, KeySig, Measure as FMeasure, Note, Part, Pitch as FPitch, Score, Staff,
    TempoMark, TimeSig, Tuplet, Voice
};
use ferraus_score::model::{Mode as FMode};

use crate::pdf_gen::conversions::{
    apply_frac_type, beats_to_divisions, dynamic_name, frac_to_divisions, hairpin_suffix,
    is_triplet_dur, key_eq, key_fifths, spell_pitch, WrittenPitch, QUARTER_NOTE_DIVISIONS
};
use crate::pipeline::analyzer_conversions::{frac_to_beats, measure_beats, KeyState};
use crate::types::command::{Articulation, Command, Dynamic, Frac, Mode, NotePitch};
use crate::types::error::ScoreError;
use crate::types::project::{Measure, MeasureKind, MeasurePart, MeasureProject};
use crate::types::score_config::{ScoreConfig, ScoreOutput, ScorePartRef};

const DEFAULT_BPM: f64 = 120.0;
const DEFAULT_TIME_NUM: u32 = 4;
const DEFAULT_TIME_DENOM: u32 = 4;
const MIDDLE_C_MIDI: u8 = 60;

struct MeasureMeta {
    bpm: f64,
    time_num: u32,
    time_denom: u32,
    key: KeyState,
    beats: f64,
    /** Target measure index of a repeat command, if one exists. */
    repeat_to: Option<usize>
}

/**
 * Build one ferraus Score from an unexpanded MeasureProject.
 */
pub fn to_ferraus(
    project: &MeasureProject,
    config: &ScoreConfig,
    output: &ScoreOutput
) -> Result<Score, ScoreError> {
    let timeline = build_timeline(&project.main)?;
    let ordered = resolve_parts(&project.parts, &output.parts, &project.root)?;
    let mut parts = Vec::with_capacity(ordered.len());

    for (part_index, (part, name)) in ordered.into_iter().enumerate() {
        if part.measures.len() != timeline.len() {
            return Err(ScoreError::new(
                Some(&part.path),
                None,
                format!(
                    "part has {} measures but main timeline has {}",
                    part.measures.len(),
                    timeline.len()
                )
            ));
        }

        let clef = choose_clef(&part.measures, &timeline, &part.path)?;
        let measures = convert_part_measures(
            &part.path,
            &part.measures,
            &timeline,
            clef
        )?;

        parts.push(Part {
            id: format!("P{}", part_index + 1),
            name,
            abbreviation: None,
            program: None,
            channel: None,
            percussion: false,
            staves: vec![Staff {
                number: 1,
                measures
            }]
        });
    }

    Ok(Score {
        version: ferraus_score::model::SCORE_JSON_VERSION,
        title: config.title.clone(),
        composer: config.author.clone(),
        divisions: QUARTER_NOTE_DIVISIONS,
        parts,
        low_confidence: Vec::new()
    })
}

/**
 * Select and order parts based on the config.
 */
fn resolve_parts<'a>(
    parts: &'a [MeasurePart],
    refs: &[ScorePartRef],
    root: &Path
) -> Result<Vec<(&'a MeasurePart, String)>, ScoreError> {
    let by_stem: HashMap<_, _> = parts
        .iter()
        .map(|part| (file_stem(&part.path), part))
        .collect();

    refs.iter()
        .map(|part_ref| {
            let part = by_stem.get(part_ref.id.as_str()).copied().ok_or_else(|| {
                ScoreError::new(
                    Some(root),
                    None,
                    format!("scores part id `{}` does not match any part file", part_ref.id)
                )
            })?;
            let name = part_ref
                .title
                .clone()
                .unwrap_or_else(|| part.instrument.clone());
            Ok((part, name))
        })
        .collect()
}

/**
 * Filename without extension.
 */
fn file_stem(path: &Path) -> String {
    path.file_stem()
        .and_then(|s| s.to_str())
        .unwrap_or("")
        .to_string()
}

/**
 * Build a MeasureMeta timeline.
 */
fn build_timeline(main: &[Measure]) -> Result<Vec<MeasureMeta>, ScoreError> {
    let mut bpm = DEFAULT_BPM;
    let mut time_num = DEFAULT_TIME_NUM;
    let mut time_denom = DEFAULT_TIME_DENOM;
    let mut key = KeyState::default();
    let mut timeline = Vec::with_capacity(main.len());

    for (index, measure) in main.iter().enumerate() {
        let mut repeat_to = None;
        for spanned in &measure.commands {
            match &spanned.command {
                Command::Tempo { bpm: next } => bpm = *next,
                Command::Time { num, denom } => {
                    time_num = *num;
                    time_denom = *denom;
                }
                Command::Key {
                    tonic,
                    modifier,
                    mode
                } => {
                    key = KeyState {
                        tonic: *tonic,
                        tonic_modifier: *modifier,
                        mode: *mode
                    };
                }
                Command::Repeat { label } => {
                    if repeat_to.is_some() {
                        return Err(ScoreError::new(
                            None,
                            Some(spanned.line),
                            "measure may contain at most one `repeat`"
                        ));
                    }
                    let target = main
                        .iter()
                        .position(|m| m.label == *label)
                        .ok_or_else(|| {
                            ScoreError::new(
                                None,
                                Some(spanned.line),
                                format!("repeat target `{label}` does not exist")
                            )
                        })?;
                    if target > index {
                        return Err(ScoreError::new(
                            None,
                            Some(spanned.line),
                            format!("repeat target `{label}` must precede the `repeat`")
                        ));
                    }
                    repeat_to = Some(target);
                }
                other => {
                    return Err(ScoreError::new(
                        None,
                        Some(spanned.line),
                        format!(
                            "unexpected `{}` in main measure `{}`",
                            other.keyword(),
                            measure.label
                        )
                    ));
                }
            }
        }

        timeline.push(MeasureMeta {
            bpm,
            time_num,
            time_denom,
            key,
            beats: measure_beats(time_num, time_denom),
            repeat_to
        });
    }

    Ok(timeline)
}

/**
 * Auto-choose clef based on enclosed pitches.
 */
fn choose_clef(
    measures: &[Measure],
    timeline: &[MeasureMeta],
    path: &std::path::Path
) -> Result<Clef, ScoreError> {
    let mut sum: u32 = 0;
    let mut count: u32 = 0;
    for (measure, meta) in measures.iter().zip(timeline) {
        if measure.kind == MeasureKind::WholeRest {
            continue;
        }
        for spanned in &measure.commands {
            match &spanned.command {
                Command::Note { pitches, .. } => {
                    for note_pitch in pitches {
                        let written = spell_note(path, spanned.line, note_pitch, meta.key)?;
                        sum += u32::from(written.midi);
                        count += 1;
                    }
                }
                Command::Gnote { pitches } => {
                    for pitch in pitches {
                        let written = spell_note(path, spanned.line, pitch, meta.key)?;
                        sum += u32::from(written.midi);
                        count += 1;
                    }
                }
                _ => {}
            }
        }
    }

    if count == 0 || (sum / count) < u32::from(MIDDLE_C_MIDI) {
        Ok(Clef::bass())
    } else {
        Ok(Clef::treble())
    }
}

/** Pending dynamic to attach to the next note. */
enum PendingDynamic {
    /** Absolute mark without fade. */
    Mark(Dynamic),
    /** Absolute mark with fade. */
    FadeFrom { level: Dynamic, line: usize }
}

/** Start of an open dynamic hairpin, patched when the next dynamic arrives. */
struct OpenHairpin {
    measure_idx: usize,
    event_idx: usize,
    from: Dynamic,
    line: usize
}

struct DynamicState {
    pending: Option<PendingDynamic>,
    open: Option<OpenHairpin>
}

/**
 * Convert a part's measures to ferraus measures.
 * Clef is calculated once per part.
 * Emits tempo, time, and key only when they change.
 */
fn convert_part_measures(
    path: &std::path::Path,
    measures: &[Measure],
    timeline: &[MeasureMeta],
    clef: Clef
) -> Result<Vec<FMeasure>, ScoreError> {
    let mut out = Vec::with_capacity(measures.len());
    let mut prev_time: Option<(u32, u32)> = None;
    let mut prev_key: Option<KeyState> = None;
    let mut prev_bpm: Option<f64> = None;
    let mut dynamics = DynamicState {
        pending: None,
        open: None
    };

    let repeat_starts: Vec<bool> = {
        let mut flags = vec![false; timeline.len()];
        for meta in timeline {
            if let Some(target) = meta.repeat_to {
                flags[target] = true;
            }
        }
        flags
    };

    for (index, (measure, meta)) in measures.iter().zip(timeline).enumerate() {
        let mut fmeasure = FMeasure {
            number: (index as u32) + 1,
            ..FMeasure::default()
        };

        if index == 0 {
            fmeasure.clef = Some(clef.clone());
        }
        if prev_time != Some((meta.time_num, meta.time_denom)) {
            fmeasure.time = Some(TimeSig::new(meta.time_num, meta.time_denom));
            prev_time = Some((meta.time_num, meta.time_denom));
        }
        if prev_key.as_ref().map(|k| key_eq(k, &meta.key)) != Some(true) {
            fmeasure.key = Some(KeySig {
                fifths: key_fifths(meta.key),
                mode: match meta.key.mode {
                    Mode::Major => FMode::Major,
                    Mode::Minor => FMode::Minor
                }
            });
            prev_key = Some(meta.key);
        }
        if prev_bpm != Some(meta.bpm) {
            fmeasure.tempo = vec![TempoMark {
                offset: 0,
                bpm: meta.bpm,
                text: None
            }];
            prev_bpm = Some(meta.bpm);
        }

        fmeasure.repeat_start = repeat_starts[index];
        if meta.repeat_to.is_some() {
            fmeasure.repeat_end = Some(2);
        }

        let events = if measure.kind == MeasureKind::WholeRest {
            vec![Event {
                duration: beats_to_divisions(meta.beats),
                measure_rest: true,
                ..Event::rest(beats_to_divisions(meta.beats))
            }]
        } else {
            convert_measure_events(path, measure, meta, index, &mut out, &mut dynamics)?
        };

        fmeasure.voices = vec![Voice {
            number: 1,
            events
        }];
        out.push(fmeasure);
    }

    if let Some(PendingDynamic::FadeFrom { line, .. }) = dynamics.pending {
        return Err(ScoreError::new(
            Some(path),
            Some(line),
            "`dynamic` with `fade` cannot be the last dynamic command"
        ));
    }
    if let Some(open) = dynamics.open {
        return Err(ScoreError::new(
            Some(path),
            Some(open.line),
            "`dynamic` with `fade` cannot be the last dynamic command"
        ));
    }

    Ok(out)
}

/**
 * Convert a measure's commands to ferraus events.
 */
fn convert_measure_events(
    path: &std::path::Path,
    measure: &Measure,
    meta: &MeasureMeta,
    measure_idx: usize,
    prior: &mut [FMeasure],
    dynamics: &mut DynamicState
) -> Result<Vec<Event>, ScoreError> {
    let mut events = Vec::new();
    let mut open_pitches: Option<Vec<WrittenPitch>> = None;
    let mut beat = 0.0;

    for spanned in &measure.commands {
        match &spanned.command {
            Command::Dynamic {
                level: next,
                fade
            } => {
                if let Some(open) = dynamics.open.take() {
                    patch_hairpin(prior, &mut events, measure_idx, open, *next);
                }
                dynamics.pending = Some(if *fade {
                    PendingDynamic::FadeFrom {
                        level: *next,
                        line: spanned.line
                    }
                } else {
                    PendingDynamic::Mark(*next)
                });
            }
            Command::AutoDynamic { level: next, .. } => {
                if let Some(open) = dynamics.open.take() {
                    patch_hairpin(prior, &mut events, measure_idx, open, *next);
                }
                dynamics.pending = Some(PendingDynamic::Mark(*next));
            }
            Command::Sustain { .. } => {}
            // Audio-only for now: ferraus LilyPond export does not emit `\grace`.
            Command::Gnote { .. } => {}
            Command::Rest { dur } => {
                open_pitches = None;
                let mut event = Event::rest(frac_to_divisions(*dur)?);
                apply_frac_type(&mut event, *dur);
                events.push(event);
                beat += frac_to_beats(*dur);
            }
            Command::Tie { dur } => {
                let Some(pitches) = open_pitches.as_ref() else {
                    return Err(ScoreError::new(
                        Some(path),
                        Some(spanned.line),
                        "tie has no preceding note"
                    ));
                };
                if let Some(prev) = events.last_mut() {
                    for note in &mut prev.notes {
                        note.tie_start = true;
                    }
                }
                let mut event = notes_event(pitches, *dur, Articulation::Default, None)?;
                for note in &mut event.notes {
                    note.tie_stop = true;
                }
                events.push(event);
                beat += frac_to_beats(*dur);
            }
            Command::Note {
                pitches,
                dur,
                articulation
            } => {
                let mut written = Vec::with_capacity(pitches.len());
                for note_pitch in pitches {
                    written.push(spell_note(path, spanned.line, note_pitch, meta.key)?);
                }
                let dynamic = match dynamics.pending.take() {
                    Some(PendingDynamic::Mark(level)) => Some(dynamic_name(level)),
                    Some(PendingDynamic::FadeFrom { level, line }) => {
                        let event_idx = events.len();
                        dynamics.open = Some(OpenHairpin {
                            measure_idx,
                            event_idx,
                            from: level,
                            line
                        });
                        Some(dynamic_name(level))
                    }
                    None => None
                };
                let event = notes_event(&written, *dur, *articulation, dynamic)?;
                open_pitches = Some(written);
                events.push(event);
                beat += frac_to_beats(*dur);
            }
            other => {
                return Err(ScoreError::new(
                    Some(path),
                    Some(spanned.line),
                    format!(
                        "unexpected `{}` in part measure `{}`",
                        other.keyword(),
                        measure.label
                    )
                ));
            }
        }
    }

    if (beat - meta.beats).abs() > 1e-9 {
        return Err(ScoreError::new(
            Some(path),
            measure_line(measure),
            format!(
                "measure `{}` lasts {beat} beats but time signature {}/{} requires {} beats",
                measure.label,
                meta.time_num,
                meta.time_denom,
                meta.beats
            )
        ));
    }

    mark_tuplets(&mut events);
    Ok(events)
}

/**
 * Append `\<` or `\>` to the hairpin start note once the end level is known.
 */
fn patch_hairpin(
    prior: &mut [FMeasure],
    current: &mut [Event],
    current_measure_idx: usize,
    open: OpenHairpin,
    to: Dynamic
) {
    let Some(suffix) = hairpin_suffix(open.from, to) else {
        return;
    };
    let dynamic = if open.measure_idx == current_measure_idx {
        current
            .get_mut(open.event_idx)
            .map(|event| &mut event.dynamic)
    } else {
        prior
            .get_mut(open.measure_idx)
            .and_then(|measure| measure.voices.first_mut())
            .and_then(|voice| voice.events.get_mut(open.event_idx))
            .map(|event| &mut event.dynamic)
    };
    if let Some(Some(text)) = dynamic {
        text.push_str(suffix);
    }
}

/**
 * Build a ferraus Event for a note stroke.
 */
fn notes_event(
    pitches: &[WrittenPitch],
    dur: Frac,
    articulation: Articulation,
    dynamic: Option<String>
) -> Result<Event, ScoreError> {
    let notes = pitches
        .iter()
        .map(|p| {
            Note::new(FPitch {
                step: p.step,
                alter: p.alter,
                octave: p.octave
            })
        })
        .collect();
    let mut event = Event::notes(frac_to_divisions(dur)?, notes);
    apply_frac_type(&mut event, dur);
    match articulation {
        Articulation::Default => {}
        Articulation::Staccato => event.articulations.push("staccato".into()),
        Articulation::Legato => event.articulations.push("legato".into()),
        Articulation::Accent => event.articulations.push("accent".into()),
        Articulation::Roll if pitches.len() > 1 => {
            event.articulations.push("arpeggio".into());
        }
        Articulation::Roll => {}
    }
    event.dynamic = dynamic;
    Ok(event)
}

/**
 * Mark tuplets (eg. triplets) in a list of events.
 */
fn mark_tuplets(events: &mut [Event]) {
    let mut i = 0;
    while i < events.len() {
        if !is_triplet_dur(events[i].duration) || events[i].dots != 0 {
            i += 1;
            continue;
        }
        let start = i;
        while i < events.len()
            && is_triplet_dur(events[i].duration)
            && events[i].dots == 0
        {
            i += 1;
        }
        let end = i;
        for (offset, event) in events[start..end].iter_mut().enumerate() {
            event.tuplet = Some(Tuplet {
                actual: 3,
                normal: 2,
                start: offset == 0,
                stop: offset+1 == end-start
            });
        }
    }
}

/**
 * Call spell_pitch with error handling.
 */
fn spell_note(
    path: &std::path::Path,
    line: usize,
    note_pitch: &NotePitch,
    key: KeyState
) -> Result<WrittenPitch, ScoreError> {
    spell_pitch(note_pitch.pitch, note_pitch.modifier, key).ok_or_else(|| {
        ScoreError::new(
            Some(path),
            Some(line),
            format!(
                "MIDI value out of range for pitch {}{}",
                note_pitch.pitch.octave, note_pitch.pitch.degree
            )
        )
    })
}

/**
 * Return the line number of a measure, if it has one.
 */
fn measure_line(measure: &Measure) -> Option<usize> {
    match measure.kind {
        MeasureKind::Source { line } => Some(line),
        MeasureKind::WholeRest | MeasureKind::EmptyMain => None
    }
}

// TESTS

#[cfg(test)]
mod tests {
    use super::{resolve_parts, to_ferraus, QUARTER_NOTE_DIVISIONS};
    use crate::test_helpers::{
        frac, measure, measure_part, measure_project, note, pitch, rest, spanned
    };
    use crate::types::command::{Articulation, Command, Dynamic, KeyLetter, Mode};
    use crate::types::project::MeasurePart;
    use crate::types::score_config::{ScoreConfig, ScoreOutput, ScorePartRef};
    use ferraus_score::model::{Mode as FMode, Pitch as FPitch, Tuplet};
    use std::path::{Path, PathBuf};

    fn part(stem: &str, instrument: &str) -> MeasurePart {
        MeasurePart {
            path: PathBuf::from(format!("/score/{stem}.score")),
            instrument: instrument.into(),
            measures: Vec::new()
        }
    }

    fn part_ref(id: &str, title: Option<&str>) -> ScorePartRef {
        ScorePartRef {
            id: id.into(),
            title: title.map(str::to_string)
        }
    }

    fn note_pitch(event: &ferraus_score::model::Event) -> FPitch {
        event.notes[0].pitch
    }

    #[test]
    fn converts_notes_with_mixed_durations() {
        let project = measure_project(
            vec![
                measure(
                    "1",
                    1,
                    vec![spanned(
                        1,
                        Command::Key {
                            tonic: KeyLetter::C,
                            modifier: None,
                            mode: Mode::Minor
                        }
                    )]
                ),
                measure("2", 2, vec![])
            ],
            vec![measure_part(
                "piano",
                vec![
                    measure(
                        "1",
                        1,
                        vec![
                            spanned(
                                2,
                                note(
                                    vec![pitch(4, 1, None)],
                                    frac(4, false),
                                    Articulation::Default
                                )
                            ),
                            spanned(
                                3,
                                note(
                                    vec![pitch(4, 2, None)],
                                    frac(8, false),
                                    Articulation::Default
                                )
                            ),
                            spanned(
                                4,
                                note(
                                    vec![pitch(4, 3, None)],
                                    frac(8, false),
                                    Articulation::Default
                                )
                            ),
                            spanned(
                                5,
                                note(
                                    vec![pitch(4, 4, None)],
                                    frac(2, false),
                                    Articulation::Default
                                )
                            )
                        ]
                    ),
                    measure(
                        "2",
                        6,
                        vec![
                            spanned(
                                7,
                                note(
                                    vec![pitch(4, 5, None)],
                                    frac(4, true),
                                    Articulation::Default
                                )
                            ),
                            spanned(
                                8,
                                note(
                                    vec![pitch(4, 6, None)],
                                    frac(8, false),
                                    Articulation::Default
                                )
                            ),
                            spanned(
                                9,
                                note(
                                    vec![pitch(4, 7, None)],
                                    frac(4, false),
                                    Articulation::Default
                                )
                            ),
                            spanned(10, rest(frac(4, false)))
                        ]
                    )
                ]
            )]
        );
        let config = ScoreConfig {
            title: Some("Duration test".into()),
            author: Some("Tester".into()),
            scores: None
        };
        let output = ScoreOutput {
            parts: vec![part_ref("piano", None)]
        };

        let score = to_ferraus(&project, &config, &output).unwrap();
        assert_eq!(score.title.as_deref(), Some("Duration test"));
        assert_eq!(score.composer.as_deref(), Some("Tester"));
        assert_eq!(score.divisions, QUARTER_NOTE_DIVISIONS);
        assert_eq!(score.parts.len(), 1);

        let measures = &score.parts[0].staves[0].measures;
        assert_eq!(measures.len(), 2);
        let key = measures[0].key.as_ref().unwrap();
        assert_eq!(key.fifths, -3);
        assert_eq!(key.mode, FMode::Minor);
        assert!(measures[1].key.is_none());

        let m1 = &measures[0].voices[0].events;
        assert_eq!(m1.len(), 4);
        assert_eq!(m1[0].duration, 48);
        assert_eq!(m1[0].note_type.as_deref(), Some("quarter"));
        assert_eq!(m1[0].dots, 0);
        assert_eq!(note_pitch(&m1[0]), FPitch { step: 'C', alter: 0, octave: 4 });

        assert_eq!(m1[1].duration, 24);
        assert_eq!(m1[1].note_type.as_deref(), Some("eighth"));
        assert_eq!(note_pitch(&m1[1]), FPitch { step: 'D', alter: 0, octave: 4 });

        assert_eq!(m1[2].duration, 24);
        assert_eq!(m1[2].note_type.as_deref(), Some("eighth"));
        assert_eq!(note_pitch(&m1[2]), FPitch { step: 'E', alter: -1, octave: 4 });

        assert_eq!(m1[3].duration, 96);
        assert_eq!(m1[3].note_type.as_deref(), Some("half"));
        assert_eq!(note_pitch(&m1[3]), FPitch { step: 'F', alter: 0, octave: 4 });

        let m2 = &measures[1].voices[0].events;
        assert_eq!(m2.len(), 4);
        assert_eq!(m2[0].duration, 72);
        assert_eq!(m2[0].note_type.as_deref(), Some("quarter"));
        assert_eq!(m2[0].dots, 1);
        assert_eq!(note_pitch(&m2[0]), FPitch { step: 'G', alter: 0, octave: 4 });

        assert_eq!(m2[1].duration, 24);
        assert_eq!(m2[1].note_type.as_deref(), Some("eighth"));
        assert_eq!(note_pitch(&m2[1]), FPitch { step: 'A', alter: -1, octave: 4 });

        assert_eq!(m2[2].duration, 48);
        assert_eq!(m2[2].note_type.as_deref(), Some("quarter"));
        assert_eq!(note_pitch(&m2[2]), FPitch { step: 'B', alter: -1, octave: 4 });

        assert!(m2[3].rest);
        assert_eq!(m2[3].duration, 48);
        assert_eq!(m2[3].note_type.as_deref(), Some("quarter"));
    }

    #[test]
    fn marks_eighth_triplets() {
        let project = measure_project(
            vec![measure("1", 1, vec![])],
            vec![measure_part(
                "piano",
                vec![measure(
                    "1",
                    1,
                    vec![
                        spanned(
                            2,
                            note(
                                vec![pitch(4, 1, None)],
                                frac(4, false),
                                Articulation::Default
                            )
                        ),
                        spanned(
                            3,
                            note(
                                vec![pitch(4, 2, None)],
                                frac(12, false),
                                Articulation::Default
                            )
                        ),
                        spanned(
                            4,
                            note(
                                vec![pitch(4, 3, None)],
                                frac(12, false),
                                Articulation::Default
                            )
                        ),
                        spanned(
                            5,
                            note(
                                vec![pitch(4, 4, None)],
                                frac(12, false),
                                Articulation::Default
                            )
                        ),
                        spanned(
                            6,
                            note(
                                vec![pitch(4, 5, None)],
                                frac(2, false),
                                Articulation::Default
                            )
                        )
                    ]
                )]
            )]
        );
        let config = ScoreConfig::default();
        let output = ScoreOutput {
            parts: vec![part_ref("piano", None)]
        };

        let score = to_ferraus(&project, &config, &output).unwrap();
        let events = &score.parts[0].staves[0].measures[0].voices[0].events;
        assert_eq!(events.len(), 5);

        assert_eq!(events[0].duration, 48);
        assert!(events[0].tuplet.is_none());

        assert_eq!(events[1].duration, 16);
        assert_eq!(
            events[1].tuplet,
            Some(Tuplet {
                actual: 3,
                normal: 2,
                start: true,
                stop: false
            })
        );
        assert_eq!(
            events[2].tuplet,
            Some(Tuplet {
                actual: 3,
                normal: 2,
                start: false,
                stop: false
            })
        );
        assert_eq!(
            events[3].tuplet,
            Some(Tuplet {
                actual: 3,
                normal: 2,
                start: false,
                stop: true
            })
        );

        assert_eq!(events[4].duration, 96);
        assert!(events[4].tuplet.is_none());
    }

    #[test]
    fn marks_roll_as_arpeggio_articulation() {
        let project = measure_project(
            vec![measure("1", 1, vec![])],
            vec![measure_part(
                "piano",
                vec![measure(
                    "1",
                    1,
                    vec![
                        spanned(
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
                        )
                    ]
                )]
            )]
        );
        let config = ScoreConfig::default();
        let output = ScoreOutput {
            parts: vec![part_ref("piano", None)]
        };
        let score = to_ferraus(&project, &config, &output).unwrap();
        let event = &score.parts[0].staves[0].measures[0].voices[0].events[0];
        assert!(event.articulations.iter().any(|a| a == "arpeggio"));
        assert!(event.dynamic.is_none());
    }

    #[test]
    fn emits_dynamics_and_hairpins() {
        let project = measure_project(
            vec![measure("1", 1, vec![]), measure("2", 2, vec![])],
            vec![measure_part(
                "piano",
                vec![
                    measure(
                        "1",
                        1,
                        vec![
                            spanned(
                                2,
                                Command::Dynamic {
                                    level: Dynamic::Mf,
                                    fade: false
                                }
                            ),
                            spanned(
                                3,
                                note(
                                    vec![pitch(4, 1, None)],
                                    frac(4, false),
                                    Articulation::Default
                                )
                            ),
                            spanned(
                                4,
                                Command::Dynamic {
                                    level: Dynamic::P,
                                    fade: true
                                }
                            ),
                            spanned(
                                5,
                                note(
                                    vec![pitch(4, 2, None)],
                                    frac(2, true),
                                    Articulation::Default
                                )
                            )
                        ]
                    ),
                    measure(
                        "2",
                        6,
                        vec![
                            spanned(
                                7,
                                Command::Dynamic {
                                    level: Dynamic::F,
                                    fade: false
                                }
                            ),
                            spanned(
                                8,
                                note(
                                    vec![pitch(4, 3, None)],
                                    frac(2, false),
                                    Articulation::Default
                                )
                            ),
                            spanned(
                                9,
                                Command::Dynamic {
                                    level: Dynamic::F,
                                    fade: true
                                }
                            ),
                            spanned(
                                10,
                                note(
                                    vec![pitch(4, 4, None)],
                                    frac(4, false),
                                    Articulation::Default
                                )
                            ),
                            spanned(
                                11,
                                Command::Dynamic {
                                    level: Dynamic::P,
                                    fade: false
                                }
                            ),
                            spanned(
                                12,
                                note(
                                    vec![pitch(4, 5, None)],
                                    frac(4, false),
                                    Articulation::Default
                                )
                            )
                        ]
                    )
                ]
            )]
        );
        let config = ScoreConfig::default();
        let output = ScoreOutput {
            parts: vec![part_ref("piano", None)]
        };

        let score = to_ferraus(&project, &config, &output).unwrap();
        let m1 = &score.parts[0].staves[0].measures[0].voices[0].events;
        let m2 = &score.parts[0].staves[0].measures[1].voices[0].events;

        assert_eq!(m1[0].dynamic.as_deref(), Some("mf"));
        assert_eq!(m1[1].dynamic.as_deref(), Some("p\\<"));

        assert_eq!(m2[0].dynamic.as_deref(), Some("f"));
        assert_eq!(m2[1].dynamic.as_deref(), Some("f\\>"));
        assert_eq!(m2[2].dynamic.as_deref(), Some("p"));
    }

    #[test]
    fn resolve_parts_orders_and_applies_title() {
        let parts = vec![
            part("piano-r", "piano"),
            part("piano-l", "piano"),
            part("violin", "violin"),
            part("clarinet", "clarinet")
        ];
        let refs = vec![
            part_ref("clarinet", Some("Clarinet I")),
            part_ref("violin", None),
            part_ref("piano-r", None),
            part_ref("piano-l", None)
        ];
        let ordered = resolve_parts(&parts, &refs, Path::new("/score")).unwrap();
        let resolved: Vec<_> = ordered
            .iter()
            .map(|(p, name)| (p.path.file_stem().unwrap().to_str().unwrap(), name.as_str()))
            .collect();
        assert_eq!(
            resolved,
            [
                ("clarinet", "Clarinet I"),
                ("violin", "violin"),
                ("piano-r", "piano"),
                ("piano-l", "piano")
            ]
        );
    }

    #[test]
    fn resolve_parts_excludes_unlisted() {
        let parts = vec![
            part("piano", "piano"),
            part("violin", "violin"),
            part("clarinet", "clarinet")
        ];
        let refs = vec![part_ref("violin", None)];
        let ordered = resolve_parts(&parts, &refs, Path::new("/score")).unwrap();
        let stems: Vec<_> = ordered
            .iter()
            .map(|(p, _)| p.path.file_stem().unwrap().to_str().unwrap())
            .collect();
        assert_eq!(stems, ["violin"]);
    }

    #[test]
    fn resolve_parts_rejects_unknown_id() {
        let parts = vec![part("piano", "piano")];
        let refs = vec![part_ref("violin", None)];
        let err = resolve_parts(&parts, &refs, Path::new("/score")).unwrap_err();
        assert!(err.message.contains("does not match"));
    }
}
