//! Query language and evaluation.
//!
//! ```text
//! rust memory            both terms ranked by BM25 (OR semantics, more matches score higher)
//! +rust +safety          required terms (AND)
//! rust -garbage          exclude documents containing "garbage"
//! "borrow checker"       exact phrase, using term positions
//! optim*                 prefix wildcard: optimize, optimization, optimal...
//! title:rust             (any word:term is treated as the term)
//! ```

use std::collections::{HashMap, HashSet};

use crate::index::{DocId, Index};
use crate::text::{normalize, words};

#[derive(Debug, Clone, PartialEq)]
pub enum Clause {
    Term(String),
    Prefix(String),
    Phrase(Vec<Option<String>>), // None = stop word gap
}

#[derive(Debug, Clone, PartialEq)]
pub enum Occur {
    Should,
    Must,
    MustNot,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Query {
    pub clauses: Vec<(Occur, Clause)>,
}

/// Parses the query syntax above.
pub fn parse(input: &str) -> Query {
    let mut clauses = Vec::new();
    let mut chars = input.char_indices().peekable();
    while let Some(&(i, c)) = chars.peek() {
        if c.is_whitespace() {
            chars.next();
            continue;
        }
        let occur = match c {
            '+' => {
                chars.next();
                Occur::Must
            }
            '-' => {
                chars.next();
                Occur::MustNot
            }
            _ => Occur::Should,
        };
        let start = chars.peek().map(|&(j, _)| j).unwrap_or(i);
        if input[start..].starts_with('"') {
            chars.next();
            let body_start = start + 1;
            let mut end = input.len();
            for (j, ch) in chars.by_ref() {
                if ch == '"' {
                    end = j;
                    break;
                }
            }
            let terms: Vec<Option<String>> = words(&input[body_start..end])
                .iter()
                .map(|t| normalize(&t.term))
                .collect();
            match terms.iter().flatten().count() {
                0 => {}
                1 => clauses.push((
                    occur,
                    Clause::Term(terms.into_iter().flatten().next().unwrap()),
                )),
                _ => clauses.push((occur, Clause::Phrase(terms))),
            }
            continue;
        }
        let mut end = input.len();
        while let Some(&(j, ch)) = chars.peek() {
            if ch.is_whitespace() {
                end = j;
                break;
            }
            chars.next();
        }
        let mut raw = &input[start..end];
        if let Some(colon) = raw.find(':') {
            raw = &raw[colon + 1..]; // ignore field prefixes
        }
        if let Some(prefix) = raw.strip_suffix('*') {
            let p = prefix.to_lowercase();
            if !p.is_empty() {
                clauses.push((occur, Clause::Prefix(p)));
            }
            continue;
        }
        // A single "word" may contain punctuation (e.g. x86-64): split it.
        for t in words(raw) {
            if let Some(term) = normalize(&t.term) {
                clauses.push((occur.clone(), Clause::Term(term)));
            }
        }
    }
    Query { clauses }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Hit {
    pub doc: DocId,
    pub score: f64,
    /// Index terms that matched (used to highlight snippets).
    pub matched: Vec<String>,
}

/// Scores of one clause: doc -> (score, matched terms).
fn eval_clause(index: &Index, clause: &Clause) -> HashMap<DocId, (f64, Vec<String>)> {
    let mut out: HashMap<DocId, (f64, Vec<String>)> = HashMap::new();
    match clause {
        Clause::Term(t) => {
            let idf = index.idf(t);
            for p in index.postings(t) {
                out.insert(
                    p.doc,
                    (
                        index.bm25_term(idf, p.positions.len(), p.doc),
                        vec![t.clone()],
                    ),
                );
            }
        }
        Clause::Prefix(prefix) => {
            for t in index.expand_prefix(prefix) {
                let idf = index.idf(&t);
                for p in index.postings(&t) {
                    let e = out.entry(p.doc).or_insert((0.0, vec![]));
                    e.0 = e.0.max(index.bm25_term(idf, p.positions.len(), p.doc)); // best expansion
                    e.1.push(t.clone());
                }
            }
        }
        Clause::Phrase(terms) => {
            // (term, offset within the phrase), skipping stop-word gaps.
            let parts: Vec<(&String, u32)> = terms
                .iter()
                .enumerate()
                .filter_map(|(i, t)| t.as_ref().map(|t| (t, i as u32)))
                .collect();
            let (first, first_off) = parts[0];
            let idf_sum: f64 = parts.iter().map(|(t, _)| index.idf(t)).sum();
            // Position sets for every other phrase term, per document.
            let others: Vec<HashMap<DocId, HashSet<u32>>> = parts[1..]
                .iter()
                .map(|(t, _)| {
                    index
                        .postings(t)
                        .iter()
                        .map(|p| (p.doc, p.positions.iter().copied().collect()))
                        .collect()
                })
                .collect();
            for p in index.postings(first) {
                let mut count = 0;
                for &pos in &p.positions {
                    let base = pos as i64 - first_off as i64;
                    let ok = parts[1..].iter().zip(&others).all(|((_, off), map)| {
                        map.get(&p.doc)
                            .is_some_and(|set| set.contains(&((base + *off as i64) as u32)))
                    });
                    if ok {
                        count += 1;
                    }
                }
                if count > 0 {
                    let words: Vec<String> = parts.iter().map(|(t, _)| (*t).clone()).collect();
                    out.insert(p.doc, (index.bm25_term(idf_sum, count, p.doc), words));
                }
            }
        }
    }
    out
}

/// Runs a query and returns the top `limit` hits, best first.
pub fn search(index: &Index, query: &Query, limit: usize) -> Vec<Hit> {
    let mut scores: HashMap<DocId, (f64, Vec<String>)> = HashMap::new();
    let mut required: Option<HashSet<DocId>> = None;
    let mut excluded: HashSet<DocId> = HashSet::new();
    let has_positive = query.clauses.iter().any(|(o, _)| *o != Occur::MustNot);

    for (occur, clause) in &query.clauses {
        let res = eval_clause(index, clause);
        match occur {
            Occur::MustNot => excluded.extend(res.keys()),
            Occur::Must | Occur::Should => {
                if *occur == Occur::Must {
                    let docs: HashSet<DocId> = res.keys().copied().collect();
                    required = Some(match required {
                        None => docs,
                        Some(r) => r.intersection(&docs).copied().collect(),
                    });
                }
                for (doc, (s, m)) in res {
                    let e = scores.entry(doc).or_insert((0.0, vec![]));
                    e.0 += s;
                    e.1.extend(m);
                }
            }
        }
    }
    if !has_positive {
        return Vec::new(); // a query of only exclusions matches nothing
    }
    let mut hits: Vec<Hit> = scores
        .into_iter()
        .filter(|(d, _)| !excluded.contains(d) && required.as_ref().is_none_or(|r| r.contains(d)))
        .map(|(doc, (score, mut matched))| {
            matched.sort();
            matched.dedup();
            Hit {
                doc,
                score,
                matched,
            }
        })
        .collect();
    // Highest score first; ties broken by doc id for stable output.
    hits.sort_by(|a, b| {
        b.score
            .partial_cmp(&a.score)
            .unwrap()
            .then(a.doc.cmp(&b.doc))
    });
    hits.truncate(limit);
    hits
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_operators_phrases_and_prefixes() {
        let q = parse(r#"+Rust -garbage "the borrow checker" optim* title:Memory"#);
        assert_eq!(
            q.clauses,
            vec![
                (Occur::Must, Clause::Term("rust".into())),
                (Occur::MustNot, Clause::Term("garbag".into())),
                (
                    Occur::Should,
                    Clause::Phrase(vec![None, Some("borrow".into()), Some("checker".into())])
                ),
                (Occur::Should, Clause::Prefix("optim".into())),
                (Occur::Should, Clause::Term("memori".into())),
            ]
        );
    }

    #[test]
    fn stop_word_only_queries_are_empty() {
        assert!(parse("the and of").clauses.is_empty());
    }
}
