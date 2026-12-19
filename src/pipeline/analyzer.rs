/*!
 * Analyzer stage:
 * Validate a MeasureProject, emitting sorted NoteEvents.
 *
 * tempo, time, and key come from `main` and apply from the start of
 * their enclosing measure onward.
 * Part commands advance a beat cursor, resolve pitch against the active key,
 * and track dynamics, articulation, and sustain.
 */

use std::path::Path;

use crate::types::command::{
    Articulation, Command, Dynamic, Modifier, SustainAction
};
use crate::types::error::ScoreError;
use crate::types::event::{EventProject, NoteEvent};
use crate::types::project::{Measure, MeasureKind, MeasureProject};

use super::analyzer_conversions::{
    beats_to_secs, dynamic_to_velocity, frac_to_beats, lerp, measure_beats, pitch_to_midi,
    resolve_modifier, KeyState
};
use super::instrument_params::{grace_secs, roll_secs};

const DEFAULT_BPM: f64 = 120.0;
const DEFAULT_TIME_NUM: u32 = 4;
const DEFAULT_TIME_DENOM: u32 = 4;

/**
 * Convert a MeasureProject into note events sorted by start time.
 */
pub fn analyze(project: MeasureProject) -> Result<EventProject, ScoreError> {
    let MeasureProject {
        root,
        main,
        parts
    } = project;

    let timeline = build_timeline(&main)?;
    let mut events = Vec::new();

    for part in parts {
        let mut part_events = analyze_part(
            &part.path,
            &part.instrument,
            &part.measures,
            &timeline
        )?;
        mark_legato_joins(&mut part_events);
        events.extend(part_events);
    }

    events.sort_by(|a, b| {
        a.start
            .partial_cmp(&b.start)
            .unwrap_or(std::cmp::Ordering::Equal)
            .then_with(|| a.instrument.cmp(&b.instrument))
            .then_with(|| a.midi.cmp(&b.midi))
    });

    let duration = timeline
        .last()
        .map(|m| m.start_secs + beats_to_secs(m.beats, m.bpm))
        .unwrap_or(0.0);

    Ok(EventProject {
        root,
        duration,
        events
    })
}

struct MeasureMeta {
    bpm: f64,
    time_num: u32,
    time_denom: u32,
    key: KeyState,
    /** Absolute start time of this measure in seconds. */
    start_secs: f64,
    /** Cumulative quarter-note beat at measure start. */
    start_beat: f64,
    /** Measure length in quarter-note beats. */
    beats: f64
}

/**
 * Build a timeline for `main`.
 */
fn build_timeline(main: &[Measure]) -> Result<Vec<MeasureMeta>, ScoreError> {
    let mut bpm = DEFAULT_BPM;
    let mut time_num = DEFAULT_TIME_NUM;
    let mut time_denom = DEFAULT_TIME_DENOM;
    let mut key = KeyState::default();
    let mut cursor_secs = 0.0;
    let mut cursor_beat = 0.0;
    let mut timeline = Vec::with_capacity(main.len());

    for measure in main {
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
                other => {
                    return Err(analyze_err(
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

        let beats = measure_beats(time_num, time_denom);
        timeline.push(MeasureMeta {
            bpm,
            time_num,
            time_denom,
            key,
            start_secs: cursor_secs,
            start_beat: cursor_beat,
            beats
        });
        cursor_secs += beats_to_secs(beats, bpm);
        cursor_beat += beats;
    }

    Ok(timeline)
}

/**
 * Analyze an instrument part.
 */
fn analyze_part(
    path: &Path,
    instrument: &str,
    measures: &[Measure],
    timeline: &[MeasureMeta]
) -> Result<Vec<NoteEvent>, ScoreError> {
    let mut events = Vec::new();
    let mut level = Dynamic::Mf;
    let mut fade: Option<OpenFade> = None;
    let mut auto: Option<OpenAuto> = None;
    let mut pedal = PedalTracker::default();
    let mut last_dynamic_line: Option<usize> = None;

    for (index, measure) in measures.iter().enumerate() {
        let meta = &timeline[index];
        analyze_measure(
            path,
            instrument,
            measure,
            meta,
            &mut events,
            &mut level,
            &mut fade,
            &mut auto,
            &mut pedal,
            &mut last_dynamic_line
        )?;
    }

    if fade.is_some() {
        return Err(analyze_err(
            Some(path),
            last_dynamic_line,
            "`dynamic` with `fade` cannot be the last dynamic command"
        ));
    }
    if let Some(open_auto) = auto.take() {
        apply_autodynamic(&mut events, &open_auto);
    }
    apply_accent(&mut events);

    let piece_end = timeline
        .last()
        .map(|m| m.start_secs + beats_to_secs(m.beats, m.bpm))
        .unwrap_or(0.0);
    pedal.release(&mut events, piece_end);

    Ok(events)
}

struct FadeNoteRef {
    index: usize,
    onset_beat: f64,
    end_beat: f64
}

struct OpenFade {
    start_beat: f64,
    from: Dynamic,
    /** Notes emitted during the fade. */
    notes: Vec<FadeNoteRef>
}

struct AutoNoteRef {
    index: usize,
    midi: u8
}

struct OpenAuto {
    level: Dynamic,
    percent: u32,
    /** Notes emitted during the autodynamic region. */
    notes: Vec<AutoNoteRef>
}

struct PedalNote {
    index: usize,
    note_end_secs: f64
}

#[derive(Default)]
struct PedalTracker {
    down: bool,
    /** Notes struck while pedal is down. */
    open: Vec<PedalNote>
}

impl PedalTracker {
    fn apply(&mut self, action: SustainAction, events: &mut [NoteEvent], at_secs: f64) {
        match action {
            SustainAction::Begin => {
                self.down = true;
            }
            SustainAction::Reset => {
                self.release(events, at_secs);
                self.down = true;
            }
            SustainAction::End => {
                self.release(events, at_secs);
            }
        }
    }

    fn register(&mut self, index: usize, note_end_secs: f64) {
        if self.down {
            self.open.push(PedalNote {
                index,
                note_end_secs
            });
        }
    }

    fn release(&mut self, events: &mut [NoteEvent], at_secs: f64) {
        for note in self.open.drain(..) {
            events[note.index].sustain_len = (at_secs - note.note_end_secs).max(0.0);
        }
        self.down = false;
    }
}

struct OpenVoice {
    midi: u8,
    line: usize
}

struct OpenNote {
    instrument: String,
    voices: Vec<OpenVoice>,
    start: f64,
    duration_beats: f64,
    articulation: Articulation,
    onset_beat: f64
}

struct PendingGrace {
    midi: u8,
    line: usize
}

/**
 * Analyze a single measure.
 */
fn analyze_measure(
    path: &Path,
    instrument: &str,
    measure: &Measure,
    meta: &MeasureMeta,
    events: &mut Vec<NoteEvent>,
    level: &mut Dynamic,
    fade: &mut Option<OpenFade>,
    auto: &mut Option<OpenAuto>,
    pedal: &mut PedalTracker,
    last_dynamic_line: &mut Option<usize>
) -> Result<(), ScoreError> {
    let mut open: Option<OpenNote> = None;
    let mut pending_grace: Vec<PendingGrace> = Vec::new();
    let mut beat = 0.0;

    if measure.kind == MeasureKind::WholeRest {
        return Ok(());
    }

    for spanned in &measure.commands {
        match &spanned.command {
            Command::Dynamic {
                level: next,
                fade: is_fade
            } => {
                require_no_pending_grace(path, &pending_grace)?;
                flush_note(open.take(), events, *level, fade, auto, pedal, meta.bpm)?;
                *last_dynamic_line = Some(spanned.line);

                if let Some(open_fade) = fade.take() {
                    apply_fade(
                        events,
                        &open_fade,
                        meta.start_beat + beat,
                        *next
                    );
                }
                if let Some(open_auto) = auto.take() {
                    apply_autodynamic(events, &open_auto);
                }

                *level = *next;
                if *is_fade {
                    *fade = Some(OpenFade {
                        start_beat: meta.start_beat + beat,
                        from: *next,
                        notes: Vec::new()
                    });
                }
            }
            Command::AutoDynamic {
                level: next,
                percent
            } => {
                require_no_pending_grace(path, &pending_grace)?;
                flush_note(open.take(), events, *level, fade, auto, pedal, meta.bpm)?;
                *last_dynamic_line = Some(spanned.line);

                if let Some(open_fade) = fade.take() {
                    apply_fade(
                        events,
                        &open_fade,
                        meta.start_beat + beat,
                        *next
                    );
                }
                if let Some(open_auto) = auto.take() {
                    apply_autodynamic(events, &open_auto);
                }

                *level = *next;
                *auto = Some(OpenAuto {
                    level: *next,
                    percent: *percent,
                    notes: Vec::new()
                });
            }
            Command::Sustain { action } => {
                require_no_pending_grace(path, &pending_grace)?;
                flush_note(open.take(), events, *level, fade, auto, pedal, meta.bpm)?;
                let at_secs = meta.start_secs + beats_to_secs(beat, meta.bpm);
                pedal.apply(*action, events, at_secs);
            }
            Command::Rest { dur } => {
                require_no_pending_grace(path, &pending_grace)?;
                flush_note(open.take(), events, *level, fade, auto, pedal, meta.bpm)?;
                beat += frac_to_beats(*dur);
            }
            Command::Tie { dur } => {
                require_no_pending_grace(path, &pending_grace)?;
                let Some(note) = open.as_mut() else {
                    return Err(analyze_err(
                        Some(path),
                        Some(spanned.line),
                        "tie has no preceding note"
                    ));
                };
                note.duration_beats += frac_to_beats(*dur);
                beat += frac_to_beats(*dur);
            }
            Command::Gnote { pitches } => {
                for pitch in pitches {
                    let midi = resolve_midi(
                        path,
                        spanned.line,
                        pitch.pitch,
                        pitch.modifier,
                        meta.key
                    )?;
                    pending_grace.push(PendingGrace {
                        midi,
                        line: spanned.line
                    });
                }
            }
            Command::Note {
                pitches,
                dur,
                articulation
            } => {
                flush_note(open.take(), events, *level, fade, auto, pedal, meta.bpm)?;

                let principal_start = meta.start_secs + beats_to_secs(beat, meta.bpm);
                let onset_beat = meta.start_beat + beat;
                emit_pending_grace(
                    instrument,
                    &mut pending_grace,
                    principal_start,
                    onset_beat,
                    events,
                    *level,
                    fade,
                    auto,
                    pedal
                )?;

                let mut voices = Vec::with_capacity(pitches.len());
                for note_pitch in pitches {
                    let midi = resolve_midi(
                        path,
                        spanned.line,
                        note_pitch.pitch,
                        note_pitch.modifier,
                        meta.key
                    )?;
                    voices.push(OpenVoice {
                        midi,
                        line: spanned.line
                    });
                }
                let dur_beats = frac_to_beats(*dur);

                open = Some(OpenNote {
                    instrument: instrument.to_string(),
                    voices,
                    start: principal_start,
                    duration_beats: dur_beats,
                    articulation: *articulation,
                    onset_beat
                });
                beat += dur_beats;
            }
            other => {
                return Err(analyze_err(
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

    require_no_pending_grace(path, &pending_grace)?;
    flush_note(open.take(), events, *level, fade, auto, pedal, meta.bpm)?;

    if (beat - meta.beats).abs() > 1e-9 {
        return Err(analyze_err(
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

    Ok(())
}

fn require_no_pending_grace(
    path: &Path,
    pending: &[PendingGrace]
) -> Result<(), ScoreError> {
    if let Some(grace) = pending.first() {
        return Err(analyze_err(
            Some(path),
            Some(grace.line),
            "gnote must be immediately followed by a note or gnote"
        ));
    }
    Ok(())
}

/**
 * Emit pending grace notes ending at principal_start.
 */
fn emit_pending_grace(
    instrument: &str,
    pending: &mut Vec<PendingGrace>,
    principal_start: f64,
    onset_beat: f64,
    events: &mut Vec<NoteEvent>,
    level: Dynamic,
    fade: &mut Option<OpenFade>,
    auto: &mut Option<OpenAuto>,
    pedal: &mut PedalTracker
) -> Result<(), ScoreError> {
    if pending.is_empty() {
        return Ok(());
    }

    let grace_len = grace_secs(instrument);
    let count = pending.len();

    for (i, grace) in pending.drain(..).enumerate() {
        let _ = grace.line;
        let ideal_start = principal_start - grace_len * (count - i) as f64;
        let start = ideal_start.max(0.0);
        let end = if i + 1 == count {
            principal_start
        } else {
            (principal_start - grace_len * (count - i - 1) as f64).max(start)
        };
        let duration = (end - start).max(0.0);
        if duration <= 0.0 {
            continue;
        }

        let (velocity_start, velocity_end) = match fade.as_ref() {
            Some(open_fade) => {
                let v = dynamic_to_velocity(open_fade.from);
                (v, v)
            }
            None => {
                let v = dynamic_to_velocity(level);
                (v, v)
            }
        };

        let index = events.len();
        events.push(NoteEvent {
            instrument: instrument.to_string(),
            midi: grace.midi,
            start,
            duration,
            velocity_start,
            velocity_end,
            articulation: Articulation::Default,
            sustain_len: 0.0,
            legato_out: false,
            legato_in: false
        });
        pedal.register(index, start + duration);

        if let Some(open_fade) = fade.as_mut() {
            open_fade.notes.push(FadeNoteRef {
                index,
                onset_beat,
                end_beat: onset_beat
            });
        } else if let Some(open_auto) = auto.as_mut() {
            open_auto.notes.push(AutoNoteRef {
                index,
                midi: grace.midi
            });
        }
    }

    Ok(())
}

fn resolve_midi(
    path: &Path,
    line: usize,
    pitch: crate::types::command::Pitch,
    modifier: Option<Modifier>,
    key: KeyState
) -> Result<u8, ScoreError> {
    let applied = resolve_modifier(pitch, modifier, key);
    match pitch_to_midi(pitch, applied, key) {
        Some(midi) => Ok(midi),
        None => Err(analyze_err(
            Some(path),
            Some(line),
            format!(
                "MIDI value out of range for pitch {}{}",
                pitch.octave, pitch.degree
            )
        ))
    }
}

/**
 * Flushes an open note (and its simultaneous pitches) to the events list.
 * Fades are applied later.
 */
fn flush_note(
    open: Option<OpenNote>,
    events: &mut Vec<NoteEvent>,
    level: Dynamic,
    fade: &mut Option<OpenFade>,
    auto: &mut Option<OpenAuto>,
    pedal: &mut PedalTracker,
    bpm: f64
) -> Result<(), ScoreError> {
    let Some(note) = open else {
        return Ok(());
    };

    let duration = beats_to_secs(note.duration_beats, bpm);
    let end_beat = note.onset_beat + note.duration_beats;
    let note_end_secs = note.start + duration;
    let roll = note.articulation == Articulation::Roll;
    let stagger_secs = if roll {
        roll_secs(&note.instrument)
    } else {
        0.0
    };
    let (velocity_start, velocity_end) = match fade.as_ref() {
        // don't apply fade yet
        Some(open_fade) => {
            let v = dynamic_to_velocity(open_fade.from);
            (v, v)
        }
        None => {
            let v = dynamic_to_velocity(level);
            (v, v)
        }
    };

    for (i, voice) in note.voices.into_iter().enumerate() {
        let start = note.start + stagger_secs * i as f64;
        let voice_duration = duration - stagger_secs * i as f64;
        if voice_duration <= 0.0 {
            let _ = voice.line;
            continue;
        }

        let onset_beat = note.onset_beat
            + if roll {
                stagger_secs * i as f64 * bpm / 60.0
            } else {
                0.0
            };
        let index = events.len();
        events.push(NoteEvent {
            instrument: note.instrument.clone(),
            midi: voice.midi,
            start,
            duration: voice_duration,
            velocity_start,
            velocity_end,
            articulation: note.articulation,
            sustain_len: 0.0,
            legato_out: false,
            legato_in: false
        });
        pedal.register(index, note_end_secs);

        if let Some(open_fade) = fade.as_mut() {
            open_fade.notes.push(FadeNoteRef {
                index,
                onset_beat,
                end_beat
            });
        } else if let Some(open_auto) = auto.as_mut() {
            open_auto.notes.push(AutoNoteRef {
                index,
                midi: voice.midi
            });
        }

        let _ = voice.line;
    }

    Ok(())
}

/**
 * Mark legato joins on a single part.
 */
fn mark_legato_joins(events: &mut [NoteEvent]) {
    const EPS: f64 = 0.005;

    /* Index range [start, end) of one stroke (set of simultaneous notes). */
    let stroke_range = |events: &[NoteEvent], from: usize| -> Option<(usize, usize)> {
        let start = from;
        let event = events.get(start)?;
        let onset = event.start;
        let mut end = start + 1;
        while end < events.len() && (events[end].start - onset).abs() < 1e-9 {
            end += 1;
        }
        Some((start, end))
    };

    let mut i = 0;
    while let Some((a_start, a_end)) = stroke_range(events, i) {
        let Some((b_start, b_end)) = stroke_range(events, a_end) else {
            break;
        };

        let a_note_end = events[a_start].start + events[a_start].duration;
        let abuts = (events[b_start].start - a_note_end).abs() < EPS;
        let slurred = events[a_start].articulation == Articulation::Legato;

        if slurred && abuts {
            for event in &mut events[a_start..a_end] {
                event.legato_out = true;
            }
            for event in &mut events[b_start..b_end] {
                event.legato_in = true;
            }
        }

        i = b_start;
    }
}

/**
 * Applies an open fade to its enclosed notes.
 */
fn apply_fade(events: &mut [NoteEvent], fade: &OpenFade, end_beat: f64, to: Dynamic) {
    let span = (end_beat - fade.start_beat).max(1e-9);
    let v0 = dynamic_to_velocity(fade.from);
    let v1 = dynamic_to_velocity(to);

    for note in &fade.notes {
        let event = &mut events[note.index];
        let start_t = ((note.onset_beat - fade.start_beat) / span).clamp(0.0, 1.0);
        let end_t = ((note.end_beat - fade.start_beat) / span).clamp(0.0, 1.0);
        event.velocity_start = lerp(v0, v1, start_t);
        event.velocity_end = lerp(v0, v1, end_t);
    }
}

const ACCENT_VELOCITY_SCALE: f64 = 1.2;

/**
 * Boost accent note velocities after fade/autodynamic resolve.
 */
fn apply_accent(events: &mut [NoteEvent]) {
    for event in events {
        if event.articulation == Articulation::Accent {
            event.velocity_start =
                (event.velocity_start * ACCENT_VELOCITY_SCALE).clamp(0.0, 1.0);
            event.velocity_end = (event.velocity_end * ACCENT_VELOCITY_SCALE).clamp(0.0, 1.0);
        }
    }
}

/**
 * Applies pitch-based ±percent velocity across an autodynamic region.
 */
fn apply_autodynamic(events: &mut [NoteEvent], auto: &OpenAuto) {
    if auto.notes.is_empty() {
        return;
    }

    let min_midi = auto.notes.iter().map(|n| n.midi).min().unwrap();
    let max_midi = auto.notes.iter().map(|n| n.midi).max().unwrap();
    let center = dynamic_to_velocity(auto.level);
    let delta = center * f64::from(auto.percent)/100.0;
    let lo = center - delta;
    let hi = center + delta;

    for note in &auto.notes {
        let t = if max_midi == min_midi {
            0.5
        } else {
            f64::from(note.midi-min_midi) / f64::from(max_midi-min_midi)
        };
        let velocity = lerp(lo, hi, t).clamp(0.0, 1.0);
        let event = &mut events[note.index];
        event.velocity_start = velocity;
        event.velocity_end = velocity;
    }
}

/**
 * Source line of a measure if it came from the file.
 */
fn measure_line(measure: &Measure) -> Option<usize> {
    match measure.kind {
        MeasureKind::Source { line } => Some(line),
        _ => None
    }
}

/**
 * Build a ScoreError for the analyzer stage.
 */
fn analyze_err(
    path: Option<&Path>,
    line: Option<usize>,
    message: impl Into<String>
) -> ScoreError {
    ScoreError::new(path, line, message)
}

// TESTS

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_helpers::{
        approx_eq_time, default_note, default_rest, frac, gnote, measure,
        measure_part as part, measure_project as project, note, pitch, rest, spanned
    };
    use crate::types::command::{KeyLetter, Mode};

    #[test]
    fn analyzes_project() {
        let linked = project(
            vec![
                measure(
                    "1",
                    1,
                    vec![
                        spanned(2, Command::Tempo { bpm: 100.0 }),
                        spanned(3, Command::Time { num: 3, denom: 4 }),
                        spanned(
                            4,
                            Command::Key {
                                tonic: KeyLetter::C,
                                modifier: None,
                                mode: Mode::Minor
                            }
                        )
                    ]
                ),
                measure("2", 5, vec![])
            ],
            vec![part(
                "piano",
                vec![
                    measure(
                        "1",
                        2,
                        vec![
                            spanned(
                                3,
                                Command::Dynamic {
                                    level: Dynamic::P,
                                    fade: true
                                }
                            ),
                            spanned(
                                4,
                                note(
                                    vec![
                                        pitch(4, 1, None),
                                        pitch(4, 3, None),
                                        pitch(4, 5, None)
                                    ],
                                    frac(4, false),
                                    Articulation::Default
                                )
                            ),
                            spanned(
                                5,
                                note(
                                    vec![pitch(4, 2, None)],
                                    frac(8, false),
                                    Articulation::Staccato
                                )
                            ),
                            spanned(
                                6,
                                note(
                                    vec![pitch(4, 3, None)],
                                    frac(8, false),
                                    Articulation::Default
                                )
                            ),
                            spanned(
                                7,
                                note(
                                    vec![pitch(4, 3, Some(Modifier::Nat))],
                                    frac(4, false),
                                    Articulation::Default
                                )
                            )
                        ]
                    ),
                    measure(
                        "2",
                        8,
                        vec![
                            spanned(
                                9,
                                Command::Dynamic {
                                    level: Dynamic::F,
                                    fade: false
                                }
                            ),
                            spanned(
                                10,
                                note(
                                    vec![pitch(3, 1, Some(Modifier::Sharp))],
                                    frac(4, true),
                                    Articulation::Default
                                )
                            ),
                            spanned(
                                11,
                                note(
                                    vec![pitch(3, 1, None)],
                                    frac(8, false),
                                    Articulation::Default
                                )
                            ),
                            default_rest(12)
                        ]
                    )
                ]
            )]
        );
        let events = analyze(linked).unwrap();

        assert_eq!(events.events.len(), 8);
        // Measure 1 in C minor: C4 + Eb4 + G4, D4 staccato, Eb4, E4 nat
        assert_eq!(events.events[0].midi, 60);
        assert_eq!(events.events[1].midi, 63);
        assert_eq!(events.events[2].midi, 67);
        for event in &events.events[0..3] {
            assert!(approx_eq_time(event.start, 0.0));
            assert!(approx_eq_time(event.duration, 0.6)); // quarter at 100 bpm
        }
        assert_eq!(events.events[3].midi, 62);
        assert_eq!(events.events[3].articulation, Articulation::Staccato);
        assert_eq!(events.events[4].midi, 63);
        assert_eq!(events.events[5].midi, 64);
        // Measure 2: C#3 then C3 (no accidental carry)
        assert_eq!(events.events[6].midi, 49);
        assert_eq!(events.events[7].midi, 48);
        // 2× 3/4 at 100 bpm → 3.6s (includes trailing quarter rest)
        assert!(approx_eq_time(events.duration, 3.6));
    }

    #[test]
    fn sustain_len_rings_until_pedal_up() {
        // Quarter note (1s) under pedal, then quarter rest, then pedal end at beat 2.
        // Note ends at t=1. Pedal up at t=2 so sustain_len = 1s.
        let linked = project(
            vec![measure(
                "1",
                1,
                vec![
                    spanned(2, Command::Tempo { bpm: 60.0 }),
                    spanned(3, Command::Time { num: 4, denom: 4 }),
                    spanned(
                        4,
                        Command::Key {
                            tonic: KeyLetter::C,
                            modifier: None,
                            mode: Mode::Major
                        }
                    )
                ]
            )],
            vec![part(
                "piano",
                vec![measure(
                    "1",
                    2,
                    vec![
                        spanned(
                            3,
                            Command::Sustain {
                                action: SustainAction::Begin
                            }
                        ),
                        default_note(4),
                        default_rest(5),
                        spanned(
                            6,
                            Command::Sustain {
                                action: SustainAction::End
                            }
                        ),
                        spanned(7, rest(frac(2, false)))
                    ]
                )]
            )]
        );
        let events = analyze(linked).unwrap();

        assert_eq!(events.events.len(), 1);
        assert!(approx_eq_time(events.events[0].duration, 1.0));
        assert!(approx_eq_time(events.events[0].sustain_len, 1.0));
    }

    #[test]
    fn marks_legato_joins() {
        let linked = project(
            vec![measure(
                "1",
                1,
                vec![
                    spanned(2, Command::Tempo { bpm: 60.0 }),
                    spanned(3, Command::Time { num: 4, denom: 4 }),
                    spanned(
                        4,
                        Command::Key {
                            tonic: KeyLetter::C,
                            modifier: None,
                            mode: Mode::Major
                        }
                    )
                ]
            )],
            vec![part(
                "violin",
                vec![measure(
                    "1",
                    2,
                    vec![
                        spanned(
                            3,
                            note(
                                vec![pitch(4, 1, None), pitch(4, 3, None)],
                                frac(4, false),
                                Articulation::Legato
                            )
                        ),
                        spanned(
                            4,
                            note(
                                vec![pitch(4, 2, None)],
                                frac(4, false),
                                Articulation::Default
                            )
                        ),
                        spanned(5, rest(frac(2, false)))
                    ]
                )]
            )]
        );
        let events = analyze(linked).unwrap();
        assert_eq!(events.events.len(), 3);
        assert!(events.events[0].legato_out);
        assert!(events.events[1].legato_out);
        assert!(!events.events[0].legato_in);
        assert!(events.events[2].legato_in);
        assert!(!events.events[2].legato_out);
    }

    #[test]
    fn emits_gnote_before_principal() {
        // Piano grace notes are 0.0625s each, independent of tempo.
        let linked = project(
            vec![measure(
                "1",
                1,
                vec![
                    spanned(2, Command::Tempo { bpm: 60.0 }),
                    spanned(3, Command::Time { num: 4, denom: 4 }),
                    spanned(
                        4,
                        Command::Key {
                            tonic: KeyLetter::C,
                            modifier: None,
                            mode: Mode::Major
                        }
                    )
                ]
            )],
            vec![part(
                "piano",
                vec![measure(
                    "1",
                    2,
                    vec![
                        default_rest(3),
                        spanned(4, gnote(vec![pitch(4, 2, None)])),
                        spanned(5, gnote(vec![pitch(4, 3, None)])),
                        spanned(
                            6,
                            note(
                                vec![pitch(4, 1, None)],
                                frac(4, false),
                                Articulation::Default
                            )
                        ),
                        spanned(7, rest(frac(2, false)))
                    ]
                )]
            )]
        );
        let events = analyze(linked).unwrap();
        assert_eq!(events.events.len(), 3);

        let first = &events.events[0];
        let second = &events.events[1];
        let principal = &events.events[2];
        assert_eq!(first.midi, 62); // D4
        assert_eq!(second.midi, 64); // E4
        assert_eq!(principal.midi, 60); // C4
        assert!(approx_eq_time(first.start, 0.875));
        assert!(approx_eq_time(first.duration, 0.0625));
        assert!(approx_eq_time(second.start, 0.9375));
        assert!(approx_eq_time(second.duration, 0.0625));
        assert!(approx_eq_time(principal.start, 1.0));
        assert!(approx_eq_time(principal.duration, 1.0));
    }

    #[test]
    fn applies_accent_velocity_boost() {
        // mf = 0.65, accent +20% = 0.78
        let linked = project(
            vec![measure(
                "1",
                1,
                vec![
                    spanned(2, Command::Tempo { bpm: 60.0 }),
                    spanned(3, Command::Time { num: 4, denom: 4 }),
                    spanned(
                        4,
                        Command::Key {
                            tonic: KeyLetter::C,
                            modifier: None,
                            mode: Mode::Major
                        }
                    )
                ]
            )],
            vec![part(
                "piano",
                vec![measure(
                    "1",
                    2,
                    vec![
                        spanned(
                            3,
                            Command::Dynamic {
                                level: Dynamic::Mf,
                                fade: false
                            }
                        ),
                        spanned(
                            4,
                            note(
                                vec![pitch(4, 1, None)],
                                frac(4, false),
                                Articulation::Accent
                            )
                        ),
                        spanned(5, rest(frac(2, true)))
                    ]
                )]
            )]
        );
        let events = analyze(linked).unwrap();
        assert_eq!(events.events.len(), 1);
        assert!(approx_eq_time(events.events[0].velocity_start, 0.78));
        assert!(approx_eq_time(events.events[0].velocity_end, 0.78));
    }

    #[test]
    fn applies_autodynamic_by_register() {
        // mf = 0.65; ±20% → low 0.52, high 0.78
        let linked = project(
            vec![measure(
                "1",
                1,
                vec![
                    spanned(2, Command::Tempo { bpm: 60.0 }),
                    spanned(3, Command::Time { num: 4, denom: 4 }),
                    spanned(
                        4,
                        Command::Key {
                            tonic: KeyLetter::C,
                            modifier: None,
                            mode: Mode::Major
                        }
                    )
                ]
            )],
            vec![part(
                "piano",
                vec![measure(
                    "1",
                    2,
                    vec![
                        spanned(
                            3,
                            Command::AutoDynamic {
                                level: Dynamic::Mf,
                                percent: 20
                            }
                        ),
                        spanned(
                            4,
                            note(
                                vec![pitch(4, 1, None)],
                                frac(4, false),
                                Articulation::Default
                            )
                        ),
                        spanned(
                            5,
                            note(
                                vec![pitch(5, 1, None)],
                                frac(4, false),
                                Articulation::Default
                            )
                        ),
                        spanned(6, rest(frac(2, false)))
                    ]
                )]
            )]
        );
        let events = analyze(linked).unwrap();
        assert_eq!(events.events.len(), 2);
        assert_eq!(events.events[0].midi, 60);
        assert_eq!(events.events[1].midi, 72);
        assert!(approx_eq_time(events.events[0].velocity_start, 0.52));
        assert!(approx_eq_time(events.events[1].velocity_start, 0.78));
        assert_eq!(
            events.events[0].velocity_start,
            events.events[0].velocity_end
        );
        assert_eq!(
            events.events[1].velocity_start,
            events.events[1].velocity_end
        );
    }

    #[test]
    fn rejects_gnote_not_followed_by_note() {
        let linked = project(
            vec![measure(
                "1",
                1,
                vec![
                    spanned(2, Command::Tempo { bpm: 60.0 }),
                    spanned(3, Command::Time { num: 4, denom: 4 }),
                    spanned(
                        4,
                        Command::Key {
                            tonic: KeyLetter::C,
                            modifier: None,
                            mode: Mode::Major
                        }
                    )
                ]
            )],
            vec![part(
                "piano",
                vec![measure(
                    "1",
                    2,
                    vec![
                        spanned(3, gnote(vec![pitch(4, 2, None)])),
                        spanned(
                            4,
                            Command::Dynamic {
                                level: Dynamic::F,
                                fade: false
                            }
                        ),
                        default_note(5),
                        spanned(6, rest(frac(2, true)))
                    ]
                )]
            )]
        );
        let err = analyze(linked).unwrap_err();
        assert!(err.message.contains(
            "gnote must be immediately followed by a note or gnote"
        ));
    }
}
