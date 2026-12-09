/*!
 * Optional score metadata loaded from `score.jsonc`.
 */

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use serde::Deserialize;

use crate::types::error::ScoreError;

/**
 * Score metadata (title, author, later layout knobs).
 * `scores` maps output file stems to part selections for PDF layout.
 */
#[derive(Debug, Clone, PartialEq, Eq, Default, Deserialize)]
pub struct ScoreConfig {
    pub title: Option<String>,
    pub author: Option<String>,
    pub scores: Option<BTreeMap<String, ScoreOutput>>
}

/**
 * One PDF/LilyPond output: ordered parts top-to-bottom.
 */
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ScoreOutput {
    pub parts: Vec<ScorePartRef>
}

/**
 * Reference to a part file by stem, with an optional staff label.
 */
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct ScorePartRef {
    pub id: String,
    pub title: Option<String>
}

/**
 * Load optional `score.jsonc` from a score directory.
 */
pub fn load_score_config(root: &Path) -> Result<ScoreConfig, ScoreError> {
    let path = root.join("score.jsonc");
    if !path.is_file() {
        return Ok(ScoreConfig::default());
    }

    let source = fs::read_to_string(&path).map_err(|err| {
        ScoreError::new(Some(&path), None, format!("failed to read file: {err}"))
    })?;
    let json = strip_jsonc(&source);
    serde_json::from_str(&json).map_err(|err| {
        ScoreError::new(Some(&path), None, format!("invalid score.jsonc: {err}"))
    })
}

/**
 * Convert JSONC into JSON.
 * Removes comments and trailing commas.
 */
fn strip_jsonc(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
    let mut out = String::with_capacity(input.len());
    let mut i = 0;

    while i < chars.len() {
        let c = chars[i];

        if c == '"' {
            out.push('"');
            i += 1;
            while i < chars.len() {
                let ch = chars[i];
                out.push(ch);
                i += 1;
                if ch == '\\' && i < chars.len() {
                    out.push(chars[i]);
                    i += 1;
                } else if ch == '"' {
                    break;
                }
            }
            continue;
        }

        if c == '/' && i+1 < chars.len() {
            match chars[i+1] {
                '/' => {
                    i += 2;
                    while i < chars.len() && chars[i] != '\n' {
                        i += 1;
                    }
                    continue;
                }
                '*' => {
                    i += 2;
                    while i+1 < chars.len() && !(chars[i] == '*' && chars[i+1] == '/') {
                        i += 1;
                    }
                    i = (i+2).min(chars.len());
                    continue;
                }
                _ => {}
            }
        }

        if c == ',' {
            let mut j = i+1;
            while j < chars.len() && chars[j].is_whitespace() {
                j += 1;
            }
            if j < chars.len() && (chars[j] == '}' || chars[j] == ']') {
                i += 1;
                continue;
            }
        }

        out.push(c);
        i += 1;
    }

    out
}

#[cfg(test)]
mod tests {
    use super::{load_score_config, strip_jsonc, ScoreConfig};
    use crate::test_helpers::{temp_root, write};
    use std::fs;

    #[test]
    fn strips_line_and_block_comments() {
        let input = r#"{
            // title line
            "title": "A", /* author */
            "author": "B"
        }"#;
        let cleaned = strip_jsonc(input);
        assert!(!cleaned.contains("//"));
        assert!(!cleaned.contains("/*"));
        assert!(cleaned.contains(r#""title": "A""#));
        assert!(cleaned.contains(r#""author": "B""#));
    }

    #[test]
    fn strips_trailing_commas() {
        let cleaned = strip_jsonc(r#"{ "title": "A", "author": "B", }"#);
        assert_eq!(cleaned, r#"{ "title": "A", "author": "B" }"#);
    }

    #[test]
    fn preserves_slashes_inside_strings() {
        let cleaned = strip_jsonc(r#"{ "title": "a//b/*c*/" }"#);
        assert_eq!(cleaned, r#"{ "title": "a//b/*c*/" }"#);
    }

    #[test]
    fn missing_file_is_default() {
        let root = temp_root("no_score_jsonc");
        assert_eq!(load_score_config(&root).unwrap(), ScoreConfig::default());
        fs::remove_dir_all(&root).unwrap();
    }

    #[test]
    fn loads_jsonc_with_comments() {
        let root = temp_root("score_jsonc");
        write(
            &root,
            "score.jsonc",
            r#"{
              // metadata
              "title": "Demo",
              "author": "Tester",
              "scores": {
                "out": {
                  "parts": [
                    { "id": "violin" },
                    { "id": "piano", "title": "Piano" },
                  ],
                },
              },
            }"#
        );
        let config = load_score_config(&root).unwrap();
        assert_eq!(config.title.as_deref(), Some("Demo"));
        assert_eq!(config.author.as_deref(), Some("Tester"));
        let scores = config.scores.as_ref().unwrap();
        let out = scores.get("out").unwrap();
        assert_eq!(out.parts.len(), 2);
        assert_eq!(out.parts[0].id, "violin");
        assert_eq!(out.parts[0].title, None);
        assert_eq!(out.parts[1].id, "piano");
        assert_eq!(out.parts[1].title.as_deref(), Some("Piano"));
        fs::remove_dir_all(&root).unwrap();
    }
}
