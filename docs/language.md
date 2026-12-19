# Language Definition

1. [Overview](#overview)
1. [Types and Enums](#types-and-enums)
1. [Commands](#commands-1)
1. [Example](#example)

## Overview

### Files

- Each file is made up of imperative commands.
- Shared timeline commands reside in `main.score`. One such file must exist.
- Different instrument parts reside in other `*.score` files.

### Commands

- Commands are separated by newlines and semicolons.
- Each command is a keyword followed by some number of space-separated arguments.
- Commands either alter state or emit an event.

### Other

- Indentation is decorational.
- `//` creates a single-line comment that persists until the next newline.

## Types and Enums

**Key:** Represents a key degree. May be `a`, `b`, `c`, `d`, `e`, `f`, or `g`.

**Mode:** May be `major` or `minor`

**Note:** Represents a note relative to the key. Expressed as `<octave><degree>` where `octave` is an integer from $1$ to $8$ and `degree` is an integer from $1$ to $7$. `41` is C4 in C major and A4 in A minor. Notes automatically have `Modifier`'s applied to them based on the key. Also supports the relative form `+<x>` or `-<x>` where `x` is a degree shift from the last `Note`.

**Modifier:** Accidental for a `Note` or a `Key`. May be `nat` (natural), `sharp`, or `flat`.

**Frac:** Represents a fractional note duration. May be `1` (whole), `2` (half), `4` (quarter), `8` (eighth), `12` (eighth-note triplet), or `16` (sixteenth), optionally followed by `.` to multiply the duration by $1.5$.

**Dynamic:** Represents the velocity a note is played at. May be `pp`, `p`, `mp`, `mf`, `f`, or `ff`.

**Articulation:** May be `default`, `stacc` (staccato), `leg` (legato), `roll` (rolled chord), or `acc` (accent). Uses `default` when unspecified.

## Commands

> `<param: T>` denotes a parameter of type `T`. `<param?: T>` denotes an optional parameter of type `T`.

### Shared Commands

The following commands can be used in `main.score` and instrument parts.

#### `measure <label?: string>`

- Define a measure. `<label>` is a name consisting of alphanumeric characters, `_`, and `-`.
- An unlabeled measure follows immediately after the previous measure in the file. It cannot be the first measure in a file.
- Any file may omit measures. Consecutive labeled measures within a file are relative ordering constraints. Conflicting or ambiguous orders throw errors.
- Each block of a labeled measure followed by unlabeled measures expands to the maximum number of unlabeled measures across files.
- If a measure is missing for a part, it is filled as a full-measure rest. Missing measures in `main.score` invoke no shared commands.
- Measures must be consistent with the length defined by the time signature.
- Measures in `main.score` contain metadata commands only and cannot contain notes.

### Metadata Commands

The following commands can only be used in `main.score`.

#### `tempo <bpm: float>`

- Sets the current tempo to `<bpm>` bpm. Takes effect from the beginning of its enclosing measure onward.

#### `time <num: int> <denom: int>`

- Sets the current time signature to `<num>/<denom>`. Takes effect from the beginning of its enclosing measure onward.

#### `key <k: Key> <mod?: Modifier> <mode: Mode>`

- Sets the concert-pitch key. Takes effect from the beginning of its enclosing measure onward.

#### `repeat <label: string>`

- After the enclosing measure plays, jump back to the labeled measure `<label>` once. The same `repeat` is ignored on later visits.
- `<label>` must name an earlier labeled measure.
- A measure may contain at most one `repeat`.

### Part Commands

The following commands can only be used in instrument parts.

#### `instrument <inst: string>`

- Sets the instrument of the file. Must exist as the first command and can only appear once per file.

#### `note <dur: Frac> (<note: Note> <mod?: Modifier>)+ <a?: Articulation>`

- Plays one or more notes together for `<dur>`.
- The first numeric argument is the duration. The one or more later numeric arguments are notes.
- Each `<mod>` applies only to its note and does not carry over.

#### `notelist <dur: Frac> (<note: Note> <mod?: Modifier>)+ <a?: Articulation>`

- Syntactic shortcut for multiple `note`'s of the same `<dur>` in succession. Expands directly to successive `note`'s on parsing.

#### `gnote (<note: Note> <mod?: Modifier>)+`

- Plays one or more successive acciaccaturas (short grace notes) immediately before the next `note` or `gnote`. Does not advance beat time.
- Must be immediately followed by `note` or `gnote`.

#### `tie <dur: Frac>`

- `tie` ties into the previous `note` (all of its pitches).
- Can only exist after a `note`.

#### `rest <dur: Frac>`

- Rests for the duration specified by `<dur>`.

#### `dynamic <d: Dynamic> <"fade"?>`

- Sets the dynamic to `d` and optionally fades into the next dynamic command.
- `fade` cannot be used on the last dynamic command.

#### `autodynamic <d: Dynamic> <percent?: int>`

- Sets the written dynamic to `d` and applies approximate dynamic changes to the following region based on pitch. Maps the lowest and highest pitches to ±`<percent>`% change (default `20`).
- Ends an open `fade`. Ends at the next `dynamic` or `autodynamic` command.

#### `sustain begin`

- Begins sustain pedal. No-op on unsupported instruments.

#### `sustain reset`

- Resets sustain pedal. Equivalent to an `end` followed by a `begin`.

#### `sustain end`

- Ends sustain pedal. No-op on unsupported instruments.

## Example

`main.score`

```jsonc
measure start
tempo 120
time 4 4  // 4:4
key c minor  // auto key signiature

measure a-1
// goes back to start once after a-1
repeat start
```

`piano-right.score`

```jsonc
instrument piano

measure start
dynamic p fade  // cresc into dynamic f
note 4 41 43 45
note 8 42
note 8 43
note 4. 37 nat 42 45
note 8 37 nat stacc

measure a-1
dynamic f  // end cresc
note 2. 41 43 45
rest 4
```