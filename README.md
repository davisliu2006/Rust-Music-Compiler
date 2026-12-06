# rust-music-compiler

This project aims to compile a text-based music definition format into a playable file.

### Goals

- Use a minimum sound library. Formant-preserving pitch-shifts are used to account for sparse pitch samples. Articulation changes are simulated by applying transforms.
- The language is imperative and linear (avoids nesting) to facilitate ease of parsing.