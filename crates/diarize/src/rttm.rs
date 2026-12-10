//! Reads RTTM reference files (the standard diarization annotation format):
//! `SPEAKER <file> 1 <start> <duration> <NA> <NA> <speaker> <NA> <NA>`.

use crate::Turn;

pub fn parse(text: &str) -> Vec<Turn> {
    text.lines()
        .filter_map(|line| {
            let f: Vec<&str> = line.split_whitespace().collect();
            if f.len() < 8 || f[0] != "SPEAKER" {
                return None;
            }
            let start: f64 = f[3].parse().ok()?;
            let duration: f64 = f[4].parse().ok()?;
            Some(Turn {
                start,
                end: start + duration,
                speaker: f[7].to_string(),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_speaker_lines_and_skips_others() {
        let text = "SPEAKER ES2004a 1 3.34 0.54 <NA> <NA> MEE013 <NA> <NA>\n\
                    ; comment\n\
                    SPEAKER ES2004a 1 4.00 1.50 <NA> <NA> FEE016 <NA> <NA>\n";
        let turns = parse(text);
        assert_eq!(turns.len(), 2);
        assert_eq!(turns[0].speaker, "MEE013");
        assert!((turns[0].end - 3.88).abs() < 1e-9);
        assert!((turns[1].start - 4.0).abs() < 1e-9);
    }
}
