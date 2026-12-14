use rsearch::index::{put_varint, Reader};
use rsearch::{parse, search, snippet, Index};

fn corpus() -> Index {
    let mut idx = Index::new();
    idx.add(
        "Rust ownership",
        "Rust manages memory with ownership and the borrow checker, without a garbage collector.",
    );
    idx.add(
        "Garbage collection",
        "A garbage collector reclaims memory automatically. Java and Go use garbage collection.",
    );
    idx.add(
        "Memory safety",
        "Memory safety bugs cause vulnerabilities. The borrow checker in Rust prevents them.",
    );
    idx.add(
        "Cooking pasta",
        "Boil water, add salt, cook the pasta until al dente. Checker tablecloth optional.",
    );
    idx.add(
        "Checker borrow",
        "A board game where you may borrow a checker from your opponent.",
    );
    idx
}

fn titles(idx: &Index, q: &str) -> Vec<String> {
    search(idx, &parse(q), 10)
        .into_iter()
        .map(|h| idx.docs[h.doc as usize].title.clone())
        .collect()
}

#[test]
fn single_term_matches_stemmed_forms() {
    let idx = corpus();
    // "collected" and "collection" both stem to "collect" ("collector" stays "collector").
    assert_eq!(titles(&idx, "collected"), vec!["Garbage collection"]);
    assert_eq!(titles(&idx, "collectors").len(), 2);
}

#[test]
fn required_and_excluded_terms() {
    let idx = corpus();
    let t = titles(&idx, "+memory +rust");
    assert!(
        t.contains(&"Rust ownership".to_string())
            && t.contains(&"Memory safety".to_string())
            && t.len() == 2
    );
    assert_eq!(titles(&idx, "memory -garbage"), vec!["Memory safety"]);
    assert!(
        titles(&idx, "-memory").is_empty(),
        "pure negative query matches nothing"
    );
}

#[test]
fn phrase_queries_respect_word_order() {
    let idx = corpus();
    let t = titles(&idx, "\"borrow checker\"");
    assert_eq!(t.len(), 2);
    assert!(
        !t.contains(&"Checker borrow".to_string()),
        "reversed words must not match the phrase"
    );
    assert!(
        titles(&idx, "borrow checker").contains(&"Checker borrow".to_string()),
        "but plain terms do"
    );
    // Stop words inside a phrase keep their gap: "memory with ownership" needs exactly one word between.
    assert_eq!(
        titles(&idx, "\"memory with ownership\""),
        vec!["Rust ownership"]
    );
    assert!(titles(&idx, "\"memory ownership\"").is_empty());
    // A phrase can't span the boundary between the title and the body.
    assert!(titles(&idx, "\"safety memory\"").is_empty());
}

#[test]
fn prefix_queries_expand_terms() {
    let idx = corpus();
    assert_eq!(idx.expand_prefix("garb"), vec!["garbag"]);
    let t = titles(&idx, "vulner*");
    assert_eq!(t, vec!["Memory safety"]);
}

#[test]
fn bm25_properties() {
    let mut idx = Index::new();
    idx.add("a", "apple banana");
    idx.add(
        "b",
        "apple apple apple apple apple apple apple apple cherry",
    );
    idx.add(
        "c",
        "apple banana cherry date elderberry fig grape honeydew kiwi lemon mango",
    );
    idx.add("d", "banana");
    // Rare terms carry more weight than common ones.
    assert!(idx.idf("cherri") > idx.idf("appl"));
    // Term frequency saturates: 8 occurrences score far less than 8x one occurrence.
    let one = idx.bm25_term(1.0, 1, 0);
    let eight = idx.bm25_term(1.0, 8, 0);
    assert!(eight > one && eight < 3.0 * one);
    // Longer documents are penalised for the same term frequency.
    assert!(idx.bm25_term(1.0, 1, 0) > idx.bm25_term(1.0, 1, 2));
}

#[test]
fn ranking_prefers_title_matches_and_is_stable() {
    let idx = corpus();
    let hits = search(&idx, &parse("memory"), 10);
    assert_eq!(idx.docs[hits[0].doc as usize].title, "Memory safety");
    assert!(hits.windows(2).all(|w| w[0].score >= w[1].score));
}

#[test]
fn persistence_roundtrip_gives_identical_results() {
    let idx = corpus();
    let path = std::env::temp_dir().join(format!("rsearch-test-{}.rsx", std::process::id()));
    idx.save(&path).unwrap();
    let loaded = Index::load(&path).unwrap();
    for q in ["memory", "\"borrow checker\"", "+rust -garbage", "coll*"] {
        assert_eq!(
            search(&idx, &parse(q), 10),
            search(&loaded, &parse(q), 10),
            "query {q}"
        );
    }
    assert_eq!(loaded.docs, idx.docs);

    // Corruption is detected instead of panicking.
    let mut bytes = std::fs::read(&path).unwrap();
    bytes.truncate(bytes.len() - 3);
    std::fs::write(&path, &bytes).unwrap();
    assert!(Index::load(&path).is_err());
    std::fs::write(&path, b"nope").unwrap();
    assert!(Index::load(&path).is_err());
    std::fs::remove_file(&path).ok();
}

#[test]
fn varint_roundtrip() {
    for v in [
        0u64,
        1,
        127,
        128,
        300,
        16_383,
        16_384,
        u32::MAX as u64,
        u64::MAX,
    ] {
        let mut buf = Vec::new();
        put_varint(&mut buf, v);
        let mut r = Reader { data: &buf, pos: 0 };
        assert_eq!(r.varint().unwrap(), v);
        assert_eq!(r.pos, buf.len());
    }
}

#[test]
fn snippets_highlight_the_best_window() {
    let body = "Intro words here. Much later the borrow checker and the borrow rules appear together. The end.";
    let s = snippet(body, &["borrow".into(), "checker".into()], 8, "<b>", "</b>");
    assert!(s.contains("<b>borrow</b> <b>checker</b>"), "{s}");
    assert!(s.starts_with('…'), "window should skip the intro: {s}");
}
