//! The Porter stemming algorithm (M.F. Porter, 1980), reducing English words to
//! a common root: "connected", "connecting", "connection" -> "connect".

fn is_consonant(w: &[u8], i: usize) -> bool {
    match w[i] {
        b'a' | b'e' | b'i' | b'o' | b'u' => false,
        b'y' => i == 0 || !is_consonant(w, i - 1),
        _ => true,
    }
}

/// m() = number of VC sequences in w[..len] ("measure" of the stem).
fn measure(w: &[u8], len: usize) -> usize {
    let mut n = 0;
    let mut i = 0;
    while i < len && is_consonant(w, i) {
        i += 1;
    }
    loop {
        while i < len && !is_consonant(w, i) {
            i += 1;
        }
        if i >= len {
            return n;
        }
        while i < len && is_consonant(w, i) {
            i += 1;
        }
        n += 1;
        if i >= len {
            return n;
        }
    }
}

fn has_vowel(w: &[u8], len: usize) -> bool {
    (0..len).any(|i| !is_consonant(w, i))
}

fn ends_double_consonant(w: &[u8], len: usize) -> bool {
    len >= 2 && w[len - 1] == w[len - 2] && is_consonant(w, len - 1)
}

/// cvc: consonant-vowel-consonant ending, where the last consonant is not w, x or y.
fn ends_cvc(w: &[u8], len: usize) -> bool {
    len >= 3
        && is_consonant(w, len - 3)
        && !is_consonant(w, len - 2)
        && is_consonant(w, len - 1)
        && !matches!(w[len - 1], b'w' | b'x' | b'y')
}

struct Word(Vec<u8>);

impl Word {
    fn ends(&self, s: &str) -> bool {
        self.0.ends_with(s.as_bytes())
    }
    fn stem_len(&self, suffix: &str) -> usize {
        self.0.len() - suffix.len()
    }
    fn set_end(&mut self, suffix: &str, repl: &str) {
        let n = self.stem_len(suffix);
        self.0.truncate(n);
        self.0.extend_from_slice(repl.as_bytes());
    }
    /// Replace `suffix` with `repl` if the remaining stem has measure > `min_m`.
    fn replace_if(&mut self, suffix: &str, repl: &str, min_m: usize) -> bool {
        if self.ends(suffix) {
            if measure(&self.0, self.stem_len(suffix)) > min_m {
                self.set_end(suffix, repl);
            }
            return true; // matched (even if not replaced): stop checking other suffixes
        }
        false
    }
}

pub fn stem(word: &str) -> String {
    if word.len() <= 2 || !word.bytes().all(|b| b.is_ascii_lowercase()) {
        return word.to_string();
    }
    let mut w = Word(word.as_bytes().to_vec());

    // Step 1a: plurals
    if w.ends("sses") {
        w.set_end("sses", "ss");
    } else if w.ends("ies") {
        w.set_end("ies", "i");
    } else if !w.ends("ss") && w.ends("s") {
        w.set_end("s", "");
    }

    // Step 1b: -ed / -ing
    let mut extra = false;
    if w.ends("eed") {
        if measure(&w.0, w.stem_len("eed")) > 0 {
            w.set_end("eed", "ee");
        }
    } else if w.ends("ed") && has_vowel(&w.0, w.stem_len("ed")) {
        w.set_end("ed", "");
        extra = true;
    } else if w.ends("ing") && has_vowel(&w.0, w.stem_len("ing")) {
        w.set_end("ing", "");
        extra = true;
    }
    if extra {
        if w.ends("at") || w.ends("bl") || w.ends("iz") {
            w.0.push(b'e');
        } else if ends_double_consonant(&w.0, w.0.len())
            && !matches!(w.0[w.0.len() - 1], b'l' | b's' | b'z')
        {
            w.0.pop();
        } else if measure(&w.0, w.0.len()) == 1 && ends_cvc(&w.0, w.0.len()) {
            w.0.push(b'e');
        }
    }

    // Step 1c: y -> i
    if w.ends("y") && has_vowel(&w.0, w.0.len() - 1) {
        let n = w.0.len();
        w.0[n - 1] = b'i';
    }

    // Step 2: double suffixes
    for (s, r) in [
        ("ational", "ate"),
        ("tional", "tion"),
        ("enci", "ence"),
        ("anci", "ance"),
        ("izer", "ize"),
        ("abli", "able"),
        ("alli", "al"),
        ("entli", "ent"),
        ("eli", "e"),
        ("ousli", "ous"),
        ("ization", "ize"),
        ("ation", "ate"),
        ("ator", "ate"),
        ("alism", "al"),
        ("iveness", "ive"),
        ("fulness", "ful"),
        ("ousness", "ous"),
        ("aliti", "al"),
        ("iviti", "ive"),
        ("biliti", "ble"),
    ] {
        if w.replace_if(s, r, 0) {
            break;
        }
    }

    // Step 3
    for (s, r) in [
        ("icate", "ic"),
        ("ative", ""),
        ("alize", "al"),
        ("iciti", "ic"),
        ("ical", "ic"),
        ("ful", ""),
        ("ness", ""),
    ] {
        if w.replace_if(s, r, 0) {
            break;
        }
    }

    // Step 4: remove suffixes when measure > 1
    for s in [
        "al", "ance", "ence", "er", "ic", "able", "ible", "ant", "ement", "ment", "ent", "ion",
        "ou", "ism", "ate", "iti", "ous", "ive", "ize",
    ] {
        if w.ends(s) {
            let n = w.stem_len(s);
            if s == "ion" {
                if n > 0 && matches!(w.0[n - 1], b's' | b't') && measure(&w.0, n) > 1 {
                    w.0.truncate(n);
                }
            } else if measure(&w.0, n) > 1 {
                w.0.truncate(n);
            }
            break;
        }
    }

    // Step 5a: final e
    if w.ends("e") {
        let n = w.0.len() - 1;
        let m = measure(&w.0, n);
        if m > 1 || (m == 1 && !ends_cvc(&w.0, n)) {
            w.0.truncate(n);
        }
    }
    // Step 5b: -ll -> -l
    let n = w.0.len();
    if measure(&w.0, n) > 1 && ends_double_consonant(&w.0, n) && w.0[n - 1] == b'l' {
        w.0.pop();
    }

    String::from_utf8(w.0).expect("ASCII input")
}

#[cfg(test)]
mod tests {
    use super::stem;

    #[test]
    fn reference_vectors() {
        // Pairs from Porter's published test vocabulary.
        let cases = [
            ("caresses", "caress"),
            ("ponies", "poni"),
            ("ties", "ti"),
            ("caress", "caress"),
            ("cats", "cat"),
            ("feed", "feed"),
            ("agreed", "agre"),
            ("plastered", "plaster"),
            ("bled", "bled"),
            ("motoring", "motor"),
            ("sing", "sing"),
            ("conflated", "conflat"),
            ("troubled", "troubl"),
            ("sized", "size"),
            ("hopping", "hop"),
            ("tanned", "tan"),
            ("falling", "fall"),
            ("hissing", "hiss"),
            ("fizzed", "fizz"),
            ("failing", "fail"),
            ("filing", "file"),
            ("happy", "happi"),
            ("sky", "sky"),
            ("relational", "relat"),
            ("conditional", "condit"),
            ("rational", "ration"),
            ("valenci", "valenc"),
            ("digitizer", "digit"),
            ("conformabli", "conform"),
            ("radicalli", "radic"),
            ("differentli", "differ"),
            ("vileli", "vile"),
            ("analogousli", "analog"),
            ("vietnamization", "vietnam"),
            ("predication", "predic"),
            ("operator", "oper"),
            ("feudalism", "feudal"),
            ("decisiveness", "decis"),
            ("hopefulness", "hope"),
            ("callousness", "callous"),
            ("formaliti", "formal"),
            ("sensitiviti", "sensit"),
            ("sensibiliti", "sensibl"),
            ("triplicate", "triplic"),
            ("formative", "form"),
            ("formalize", "formal"),
            ("electriciti", "electr"),
            ("electrical", "electr"),
            ("hopeful", "hope"),
            ("goodness", "good"),
            ("revival", "reviv"),
            ("allowance", "allow"),
            ("inference", "infer"),
            ("airliner", "airlin"),
            ("gyroscopic", "gyroscop"),
            ("adjustable", "adjust"),
            ("defensible", "defens"),
            ("irritant", "irrit"),
            ("replacement", "replac"),
            ("adjustment", "adjust"),
            ("dependent", "depend"),
            ("adoption", "adopt"),
            ("homologou", "homolog"),
            ("communism", "commun"),
            ("activate", "activ"),
            ("angulariti", "angular"),
            ("homologous", "homolog"),
            ("effective", "effect"),
            ("bowdlerize", "bowdler"),
            ("probate", "probat"),
            ("rate", "rate"),
            ("cease", "ceas"),
            ("controll", "control"),
            ("roll", "roll"),
            ("connections", "connect"),
            ("connecting", "connect"),
            ("generalizations", "gener"),
        ];
        for (word, expected) in cases {
            assert_eq!(stem(word), expected, "stem({word})");
        }
    }

    #[test]
    fn leaves_short_and_non_ascii_words() {
        assert_eq!(stem("is"), "is");
        assert_eq!(stem("café"), "café");
        assert_eq!(stem("x86"), "x86");
    }
}
