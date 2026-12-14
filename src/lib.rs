//! rsearch: a full-text search engine with a positional inverted index, BM25
//! ranking, boolean/phrase/prefix queries and highlighted snippets.

pub mod index;
pub mod query;
pub mod stem;
pub mod text;

pub use index::{Document, Index};
pub use query::{parse, search, Hit};

use std::collections::HashSet;

/// Builds a short excerpt around the densest cluster of matching words,
/// wrapping matches in `open`/`close` markers.
pub fn snippet(
    body: &str,
    matched: &[String],
    max_words: usize,
    open: &str,
    close: &str,
) -> String {
    let toks = text::words(body);
    if toks.is_empty() {
        return String::new();
    }
    let wanted: HashSet<&str> = matched.iter().map(String::as_str).collect();
    let is_hit: Vec<bool> = toks
        .iter()
        .map(|t| text::normalize(&t.term).is_some_and(|n| wanted.contains(n.as_str())))
        .collect();

    // Sliding window: pick the start with the most hits.
    let window = max_words.min(toks.len());
    let mut count = is_hit[..window].iter().filter(|&&h| h).count();
    let mut best = (count, 0usize); // (hits in window, window start)
    for start in 1..=toks.len() - window {
        count += is_hit[start + window - 1] as usize;
        count -= is_hit[start - 1] as usize;
        if count > best.0 {
            best = (count, start);
        }
    }
    let start = best.1;
    let end = start + window;

    let mut out = String::new();
    if start > 0 {
        out.push('…');
    }
    let mut cursor = toks[start].start;
    for (i, t) in toks[start..end].iter().enumerate() {
        out.push_str(&body[cursor..t.start]);
        if is_hit[start + i] {
            out.push_str(open);
            out.push_str(&body[t.start..t.end]);
            out.push_str(close);
        } else {
            out.push_str(&body[t.start..t.end]);
        }
        cursor = t.end;
    }
    if end < toks.len() {
        out.push('…');
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ")
}
