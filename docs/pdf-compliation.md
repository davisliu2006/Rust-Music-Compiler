# PDF Compilation

1. [Prerequisites](#prerequisites)
1. [Configuration](#configuration)
1. [Example](#example)

## Prerequisites

- `lilypond` must be installed for pdf generation and be availible on `PATH`. Install from: https://lilypond.org

## Configuration

Put the pdf configuration in `score.jsonc`.

### Fields

| Field | Type | Required | Description |
| - | - | - | - |
| `title` | string | no | Score title on the PDF |
| `author` | string | no | Shown as composer name on the PDF |
| `scores` | object | yes | Map of output stem to part layout |

### `scores`

Maps output file stem to part layout.

```jsonc
{
  "scores": {
    "<output-stem>": {
      "parts": [
        { "id": "<input-stem>", "title": "title" }
      ]
    }
  }
}
```

- `id` must match a part file stem (eg. `violin-1` for `violin-1.score`)
- Parts are listed top-to-bottom on the staff system
- `title` optionally overrides the staff label and falls back to the instrument name if omitted

One project may define multiple PDF outputs (for example a full `master` score and a separate `piano` reduction).

## Example

`score.jsonc`

```jsonc
{
  "title": "Title",
  "author": "Composer",
  "scores": {
    "master": {
      "parts": [
        { "id": "violin-1", "title": "Voilin I" },
        { "id": "violin-2", "title": "Voilin II" },
        { "id": "viola", "title": "Viola" },
        { "id": "cello", "title": "Cello" }
      ]
    }
  }
}
```