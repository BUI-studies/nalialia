//! Word error rate with the text normalization used for every engine, so the
//! comparison measures recognition, not punctuation or casing.

use crate::Lang;

/// Lowercases, unifies apostrophes, drops punctuation and extra spaces.
/// Ukrainian keeps apostrophes inside words ("м'ясо"); ruzzian folds ё into е.
pub fn normalize(text: &str, lang: Lang) -> String {
    let mut out = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        let c = match c {
            '’' | 'ʼ' | '`' | '´' | 'ʹ' | '‘' => '\'',
            'ё' if lang == Lang::Ru => 'е',
            _ => c,
        };
        if c.is_alphanumeric() || c == '\'' {
            out.push(c);
        } else {
            out.push(' ');
        }
    }
    out.split_whitespace()
        .map(|w| w.trim_matches('\''))
        .filter(|w| !w.is_empty())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Word-level edit distance (substitutions + deletions + insertions).
pub fn edit_distance(reference: &[&str], hypothesis: &[&str]) -> usize {
    let mut prev: Vec<usize> = (0..=hypothesis.len()).collect();
    let mut cur = vec![0; hypothesis.len() + 1];
    for (i, r) in reference.iter().enumerate() {
        cur[0] = i + 1;
        for (j, h) in hypothesis.iter().enumerate() {
            let substitution = prev[j] + usize::from(r != h);
            cur[j + 1] = substitution.min(prev[j + 1] + 1).min(cur[j] + 1);
        }
        std::mem::swap(&mut prev, &mut cur);
    }
    prev[hypothesis.len()]
}

/// Edits and reference word count for one utterance, after normalization.
/// Sum both over a corpus and divide for corpus-level WER.
pub fn score(reference: &str, hypothesis: &str, lang: Lang) -> (usize, usize) {
    let r = normalize(reference, lang);
    let h = normalize(hypothesis, lang);
    let rw: Vec<&str> = r.split_whitespace().collect();
    let hw: Vec<&str> = h.split_whitespace().collect();
    (edit_distance(&rw, &hw), rw.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_ignores_case_and_punctuation() {
        assert_eq!(
            normalize("Комісія стала відповіддю, Мартеллі!", Lang::Uk),
            "комісія стала відповіддю мартеллі"
        );
    }

    #[test]
    fn ukrainian_apostrophes_are_unified_and_kept_inside_words() {
        assert_eq!(
            normalize("М’ясо і м'ясо, 'цитата'", Lang::Uk),
            "м'ясо і м'ясо цитата"
        );
    }

    #[test]
    fn yo_folds_to_ye_only_for_ruzzian() {
        assert_eq!(normalize("Ёлка", Lang::Ru), "елка");
        assert_eq!(normalize("Ёлка", Lang::Uk), "ёлка");
    }

    #[test]
    fn edit_distance_counts_each_error_kind() {
        let r = ["a", "b", "c", "d"];
        assert_eq!(edit_distance(&r, &r), 0);
        assert_eq!(edit_distance(&r, &["a", "x", "c", "d"]), 1); // substitution
        assert_eq!(edit_distance(&r, &["a", "c", "d"]), 1); // deletion
        assert_eq!(edit_distance(&r, &["a", "b", "y", "c", "d"]), 1); // insertion
        assert_eq!(edit_distance(&r, &[]), 4);
        assert_eq!(edit_distance(&[], &["z"]), 1);
    }

    #[test]
    fn score_uses_normalized_words() {
        assert_eq!(score("Hello, World!", "hello world", Lang::En), (0, 2));
        assert_eq!(score("Hello world", "hello word", Lang::En), (1, 2));
    }
}
