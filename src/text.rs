//! Text analysis: tokenizing, normalizing, stop-word removal and stemming.

use crate::stem::stem;

const STOP_WORDS: &[&str] = &[
    "a", "an", "and", "are", "as", "at", "be", "but", "by", "for", "if", "in", "into", "is", "it",
    "no", "not", "of", "on", "or", "such", "that", "the", "their", "then", "there", "these",
    "they", "this", "to", "was", "will", "with", "we", "you", "he", "she", "his", "her", "its",
    "our", "from", "has", "have", "had", "were",
];

pub fn is_stop_word(w: &str) -> bool {
    STOP_WORDS.contains(&w)
}

/// A token with its byte span in the original text (used for snippets).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Token {
    pub term: String,
    pub start: usize,
    pub end: usize,
}

/// Splits on anything that isn't alphanumeric, lowercases, and records byte offsets.
pub fn words(text: &str) -> Vec<Token> {
    let mut out = Vec::new();
    let mut start: Option<usize> = None;
    for (i, ch) in text.char_indices() {
        if ch.is_alphanumeric() {
            start.get_or_insert(i);
        } else if let Some(s) = start.take() {
            out.push(Token {
                term: text[s..i].to_lowercase(),
                start: s,
                end: i,
            });
        }
    }
    if let Some(s) = start {
        out.push(Token {
            term: text[s..].to_lowercase(),
            start: s,
            end: text.len(),
        });
    }
    out
}

/// Normalize one already-lowercased word into an index term (None for stop words).
pub fn normalize(word: &str) -> Option<String> {
    if word.is_empty() || is_stop_word(word) {
        return None;
    }
    Some(stem(word))
}

/// Full analysis pipeline. Returns (term, position) pairs; positions count every
/// word (including stop words) so phrase queries keep their spacing.
pub fn analyze(text: &str) -> Vec<(String, u32)> {
    words(text)
        .into_iter()
        .enumerate()
        .filter_map(|(pos, t)| normalize(&t.term).map(|term| (term, pos as u32)))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokenizes_with_offsets_and_unicode() {
        let toks = words("Héllo, wörld! x86-64");
        let terms: Vec<_> = toks.iter().map(|t| t.term.as_str()).collect();
        assert_eq!(terms, ["héllo", "wörld", "x86", "64"]);
        assert_eq!(&"Héllo, wörld! x86-64"[toks[1].start..toks[1].end], "wörld");
    }

    #[test]
    fn analyze_drops_stop_words_but_keeps_positions() {
        let a = analyze("The cats are running in the garden");
        assert_eq!(
            a,
            vec![("cat".into(), 1), ("run".into(), 3), ("garden".into(), 6)]
        );
    }
}
