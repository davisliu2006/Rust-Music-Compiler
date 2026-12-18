# Rust-Music-Compiler

This project aims to compile a text-based music definition format into a playable file and pdf scores.

### Goals

- Use a minimum sound library. Formant-preserving pitch-shifts are used to account for sparse pitch samples. Articulation changes are simulated by applying transforms.
- The language is imperative and linear (avoids nesting) to facilitate ease of parsing.

## Language

[Language Documentation](docs/language.md)

[PDF Compilation](docs/pdf-compliation.md)

## Installation

1. `git clone` this repository into a directory `<repo-root>` and `cd <repo-root>`.
1. Run `python3 scripts/pull_assets.py` to bundle the default sound library.
1. Run `cargo install -path <repo-root>` to install the binary.
1. Run `musc --setup` to install the `.md` documentation to `<USER_DATA_DIR>/musc/docs`.

## Usage

Initialize `<dir>` with project boilerplate:

```
musc --init <dir>
```

Compile project in `<dir>` to `<dir>/out.wav`:

```
musc <dir>
```

### Options

- `--init <dir>` writes the starter files from `examples/init` into `<dir>`.
- `--bank <dir_dir>` specifies sample bank. Defaults to `assets/filtered`.
- `--pdf` writes writes PDF instead of WAV using LilyPond (must be installed seperately).

### Sound Library

The library directory should contain subdirectories of each instrument name. Each subdirectory should contain `flac` note samples in the form of `<octave><degree><accidental?>.flac`. The samples may be sparse.

Pull the default sound library using:

```sh
python3 scripts/pull_assets.py
```