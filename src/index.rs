//! Positional inverted index with BM25 scoring and compact binary persistence.

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::io::{self, Read, Write};
use std::path::Path;

use crate::text::analyze;

pub type DocId = u32;

#[derive(Debug, Clone, PartialEq)]
pub struct Document {
    pub id: DocId,
    pub title: String,
    pub body: String,
    pub len: u32, // number of indexed terms, for BM25 length normalization
}

/// One document's occurrences of a term.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Posting {
    pub doc: DocId,
    pub positions: Vec<u32>,
}

/// BM25 parameters: k1 controls term-frequency saturation, b length normalization.
#[derive(Debug, Clone, Copy)]
pub struct Bm25 {
    pub k1: f64,
    pub b: f64,
}

impl Default for Bm25 {
    fn default() -> Self {
        Bm25 { k1: 1.2, b: 0.75 }
    }
}

#[derive(Debug, Default)]
pub struct Index {
    pub docs: Vec<Document>,
    /// Sorted term dictionary (BTreeMap gives cheap prefix scans for `term*`).
    pub postings: BTreeMap<String, Vec<Posting>>,
    total_len: u64,
    pub bm25: Bm25,
}

impl Index {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a document. Titles are indexed twice to weight them more heavily.
    pub fn add(&mut self, title: &str, body: &str) -> DocId {
        let id = self.docs.len() as DocId;
        // Fields are separated by a position gap so a phrase can't span the
        // end of the title and the start of the body.
        const FIELD_GAP: u32 = 16;
        let mut terms = Vec::new();
        let mut base = 0u32;
        for field in [title, title, body] {
            let analyzed = analyze(field);
            let span = crate::text::words(field).len() as u32;
            terms.extend(analyzed.into_iter().map(|(t, p)| (t, p + base)));
            base += span + FIELD_GAP;
        }
        let mut per_term: HashMap<String, Vec<u32>> = HashMap::new();
        for (term, pos) in &terms {
            per_term.entry(term.clone()).or_default().push(*pos);
        }
        for (term, positions) in per_term {
            self.postings
                .entry(term)
                .or_default()
                .push(Posting { doc: id, positions });
        }
        self.total_len += terms.len() as u64;
        self.docs.push(Document {
            id,
            title: title.to_string(),
            body: body.to_string(),
            len: terms.len() as u32,
        });
        id
    }

    pub fn len(&self) -> usize {
        self.docs.len()
    }

    pub fn is_empty(&self) -> bool {
        self.docs.is_empty()
    }

    pub fn avg_len(&self) -> f64 {
        if self.docs.is_empty() {
            0.0
        } else {
            self.total_len as f64 / self.docs.len() as f64
        }
    }

    pub fn postings(&self, term: &str) -> &[Posting] {
        self.postings.get(term).map(|v| v.as_slice()).unwrap_or(&[])
    }

    /// Terms starting with `prefix` (for wildcard queries).
    pub fn expand_prefix(&self, prefix: &str) -> Vec<String> {
        self.postings
            .range(prefix.to_string()..)
            .take_while(|(t, _)| t.starts_with(prefix))
            .map(|(t, _)| t.clone())
            .collect()
    }

    /// Inverse document frequency (BM25 variant, always positive).
    pub fn idf(&self, term: &str) -> f64 {
        let n = self.docs.len() as f64;
        let df = self.postings(term).len() as f64;
        ((n - df + 0.5) / (df + 0.5) + 1.0).ln()
    }

    /// BM25 contribution of `tf` occurrences of a term with weight `idf` in `doc`.
    pub fn bm25_term(&self, idf: f64, tf: usize, doc: DocId) -> f64 {
        let Bm25 { k1, b } = self.bm25;
        let tf = tf as f64;
        let dl = self.docs[doc as usize].len as f64;
        let norm = 1.0 - b + b * dl / self.avg_len().max(1.0);
        idf * tf * (k1 + 1.0) / (tf + k1 * norm)
    }

    // ---- persistence ------------------------------------------------------------
    // Format: magic, version, then varint-encoded documents and postings.
    // Doc ids and positions are delta-encoded, so most numbers fit in one byte.

    const MAGIC: &'static [u8; 4] = b"RSIX";
    const VERSION: u8 = 1;

    pub fn save(&self, path: impl AsRef<Path>) -> io::Result<()> {
        let mut buf = Vec::new();
        buf.extend_from_slice(Self::MAGIC);
        buf.push(Self::VERSION);
        put_varint(&mut buf, self.docs.len() as u64);
        for d in &self.docs {
            put_str(&mut buf, &d.title);
            put_str(&mut buf, &d.body);
            put_varint(&mut buf, d.len as u64);
        }
        put_varint(&mut buf, self.postings.len() as u64);
        for (term, list) in &self.postings {
            put_str(&mut buf, term);
            put_varint(&mut buf, list.len() as u64);
            let mut prev_doc = 0;
            for p in list {
                put_varint(&mut buf, (p.doc - prev_doc) as u64);
                prev_doc = p.doc;
                put_varint(&mut buf, p.positions.len() as u64);
                let mut prev = 0;
                for &pos in &p.positions {
                    put_varint(&mut buf, (pos - prev) as u64);
                    prev = pos;
                }
            }
        }
        let tmp = path.as_ref().with_extension("tmp");
        let mut f = fs::File::create(&tmp)?;
        f.write_all(&buf)?;
        f.sync_all()?;
        fs::rename(tmp, path)
    }

    pub fn load(path: impl AsRef<Path>) -> io::Result<Self> {
        let mut data = Vec::new();
        fs::File::open(path)?.read_to_end(&mut data)?;
        let mut r = Reader {
            data: &data,
            pos: 0,
        };
        if r.bytes(4)? != Self::MAGIC {
            return Err(invalid("not an rsearch index file"));
        }
        if r.byte()? != Self::VERSION {
            return Err(invalid("unsupported index version"));
        }
        let mut idx = Index::new();
        let ndocs = r.varint()? as usize;
        for id in 0..ndocs {
            let title = r.string()?;
            let body = r.string()?;
            let len = r.varint()? as u32;
            idx.total_len += len as u64;
            idx.docs.push(Document {
                id: id as DocId,
                title,
                body,
                len,
            });
        }
        let nterms = r.varint()? as usize;
        for _ in 0..nterms {
            let term = r.string()?;
            let n = r.varint()? as usize;
            let mut list = Vec::with_capacity(n);
            let mut doc = 0u32;
            for _ in 0..n {
                doc += r.varint()? as u32;
                if doc as usize >= ndocs {
                    return Err(invalid("posting refers to a missing document"));
                }
                let np = r.varint()? as usize;
                let mut positions = Vec::with_capacity(np);
                let mut pos = 0u32;
                for _ in 0..np {
                    pos += r.varint()? as u32;
                    positions.push(pos);
                }
                list.push(Posting { doc, positions });
            }
            idx.postings.insert(term, list);
        }
        if r.pos != data.len() {
            return Err(invalid("trailing bytes in index file"));
        }
        Ok(idx)
    }
}

fn invalid(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

/// LEB128 variable-length unsigned integer.
pub fn put_varint(buf: &mut Vec<u8>, mut v: u64) {
    while v >= 0x80 {
        buf.push((v as u8) | 0x80);
        v >>= 7;
    }
    buf.push(v as u8);
}

fn put_str(buf: &mut Vec<u8>, s: &str) {
    put_varint(buf, s.len() as u64);
    buf.extend_from_slice(s.as_bytes());
}

pub struct Reader<'a> {
    pub data: &'a [u8],
    pub pos: usize,
}

impl<'a> Reader<'a> {
    fn byte(&mut self) -> io::Result<u8> {
        let b = *self
            .data
            .get(self.pos)
            .ok_or_else(|| invalid("unexpected end of index file"))?;
        self.pos += 1;
        Ok(b)
    }

    fn bytes(&mut self, n: usize) -> io::Result<&'a [u8]> {
        if self.pos + n > self.data.len() {
            return Err(invalid("unexpected end of index file"));
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    pub fn varint(&mut self) -> io::Result<u64> {
        let mut v = 0u64;
        for shift in (0..64).step_by(7) {
            let b = self.byte()?;
            v |= ((b & 0x7f) as u64) << shift;
            if b & 0x80 == 0 {
                return Ok(v);
            }
        }
        Err(invalid("varint too long"))
    }

    fn string(&mut self) -> io::Result<String> {
        let n = self.varint()? as usize;
        String::from_utf8(self.bytes(n)?.to_vec()).map_err(|_| invalid("invalid UTF-8"))
    }
}
