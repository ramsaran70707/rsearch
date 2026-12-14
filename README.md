# rsearch

A full-text search engine in Rust, with **no dependencies**. It builds a **positional inverted index**, ranks results with **BM25** (the default ranking in Elasticsearch, OpenSearch and Lucene), supports **boolean, phrase and prefix queries**, and returns **highlighted snippets**. Indexes are saved in a compact binary format using delta-encoded variable-length integers.

```
$ rsearch index examples/docs
indexed 12 documents, 298 terms -> index.rsx (7 KB) in 881µs

$ rsearch search rust memory -n 3
3 result(s) in 18.64µs

1. Ownership and Borrowing in Rust  (score 2.805)
   Rust manages memory through ownership. Every value has a single owner, and when the owner goes out of scope…

2. Memory Safety Without Compromise  (score 2.703)
   Memory safety bugs such as use-after-free, double free and buffer overflows cause a large share of security…

3. Fearless Concurrency  (score 2.139)
   Writing concurrent programs is hard because threads that share mutable state can race. Rust's type system…
```

(In a terminal, matched words are highlighted in color.)

## Query syntax

| Query | Meaning |
|---|---|
| `rust memory` | Either term; documents matching more terms rank higher |
| `+rust +safety` | Both terms are required (AND) |
| `memory -garbage` | Excludes documents containing "garbage" |
| `"borrow checker"` | Exact phrase, checked with word positions |
| `optim*` | Prefix wildcard: optimize, optimizing, optimal… |
| `title:rust` | Field prefixes are accepted (and searched across all text) |

## How it works

**1. Text analysis** (`text.rs`, `stem.rs`)
Text is split into Unicode words with byte offsets kept for snippets, then lowercased. Stop words are removed, and the rest are stemmed with a from-scratch implementation of the **Porter stemming algorithm**, so "connected", "connecting" and "connections" all index as `connect`. Positions still count stop words, so phrases like `"memory with ownership"` keep their spacing.

**2. Positional inverted index** (`index.rs`)
A sorted map from each term to its postings list: `[(doc, [positions…]), …]`. The sorted dictionary (`BTreeMap`) turns prefix queries into a cheap range scan. Titles are indexed twice to boost them, and fields are separated by a position gap so a phrase can't straddle the title and the body.

**3. BM25 ranking**

```
score(D, Q) = Σ  IDF(t) · tf·(k1 + 1) / (tf + k1·(1 − b + b·|D|/avgdl))
            t∈Q
```

- **IDF** rewards rare terms: `ln((N − df + 0.5)/(df + 0.5) + 1)`
- **Term-frequency saturation** (`k1 = 1.2`): the 8th occurrence adds far less than the 1st
- **Length normalization** (`b = 0.75`): a match in a short document counts for more than the same match in a long one

**4. Query evaluation** (`query.rs`)
Each clause produces per-document scores. Required clauses are intersected, excluded clauses are subtracted, and scores are summed. Phrase matching checks that each term appears at the expected position offset from the first term.

**5. Snippets** (`lib.rs`)
A sliding window finds the stretch of text with the most matching words, and matches are wrapped in highlight markers.

**6. Binary index format**

```
"RSIX" | version | docs: (title, body, length)* | terms: (term, postings)*
postings: (doc_id_delta, n_positions, position_deltas...)*   all as LEB128 varints
```

Because doc ids and positions are sorted, storing the *gaps* between them keeps most numbers in a single byte. Loading validates every field, so a truncated or corrupt file returns an error instead of panicking.

## Build

```bash
cargo build --release
./target/release/rsearch index examples/docs        # .txt and .md files; first line = title
./target/release/rsearch search '"borrow checker"'
./target/release/rsearch shell                       # interactive
```

## Tests

```bash
cargo test
cargo clippy --all-targets -- -D warnings
```

- **The Porter stemmer is checked against 77 reference word pairs** from Porter's published vocabulary
- Tokenizer offsets and Unicode handling; query parsing of every operator
- Search semantics: stemmed matching, AND/NOT, pure-negative queries, phrase order, stop-word gaps inside phrases, field boundaries, and prefix expansion
- **BM25 properties**: rare terms outweigh common ones, term frequency saturates, longer documents are penalised
- Save/load round-trips produce *identical* search results, corrupt files are rejected, varints round-trip at every byte boundary up to `u64::MAX`, and snippets pick the best window

## Ideas for extension

Skip lists or block-max WAND for faster top-k retrieval, a segment-based incremental index, fuzzy matching with Levenshtein automata, and an HTTP API.

## License

MIT
