//! Diarization error rate (DER), frame-based at 10 ms.
//!
//! DER = (missed speech + false alarm + speaker confusion) / reference speech.
//! Hypothesis speakers are mapped to reference speakers with the assignment
//! that maximizes overlap (Hungarian algorithm), as standard scoring does.
//! No collar; overlapping speech counts once per speaker.

use crate::Turn;

const FRAME: f64 = 0.01;

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct DerReport {
    /// Reference speaker-time in seconds (overlap counted per speaker).
    pub total: f64,
    pub missed: f64,
    pub false_alarm: f64,
    pub confusion: f64,
}

impl DerReport {
    /// DER in percent.
    pub fn der(&self) -> f64 {
        if self.total == 0.0 {
            0.0
        } else {
            (self.missed + self.false_alarm + self.confusion) / self.total * 100.0
        }
    }
}

fn speakers(turns: &[Turn]) -> Vec<String> {
    let mut names: Vec<String> = Vec::new();
    for t in turns {
        if !names.contains(&t.speaker) {
            names.push(t.speaker.clone());
        }
    }
    names
}

/// frames[f] = set of speaker indices active in frame f.
fn rasterize(turns: &[Turn], names: &[String], n_frames: usize) -> Vec<Vec<usize>> {
    let mut frames = vec![Vec::new(); n_frames];
    for t in turns {
        let s = names.iter().position(|n| *n == t.speaker).unwrap();
        let a = (t.start / FRAME).round().max(0.0) as usize;
        let b = ((t.end / FRAME).round() as usize).min(n_frames);
        for f in frames.iter_mut().take(b).skip(a) {
            if !f.contains(&s) {
                f.push(s);
            }
        }
    }
    frames
}

pub fn der(reference: &[Turn], hypothesis: &[Turn]) -> DerReport {
    let end = reference
        .iter()
        .chain(hypothesis)
        .map(|t| t.end)
        .fold(0.0, f64::max);
    let n_frames = (end / FRAME).ceil() as usize + 1;
    let ref_names = speakers(reference);
    let hyp_names = speakers(hypothesis);
    let r = rasterize(reference, &ref_names, n_frames);
    let h = rasterize(hypothesis, &hyp_names, n_frames);

    // Overlap matrix in frames, then the best one-to-one mapping.
    let mut overlap = vec![vec![0i64; hyp_names.len()]; ref_names.len()];
    for (rf, hf) in r.iter().zip(&h) {
        for &ri in rf {
            for &hi in hf {
                overlap[ri][hi] += 1;
            }
        }
    }
    let mapping = best_mapping(&overlap); // mapping[hyp] = Some(ref)

    let (mut total, mut missed, mut false_alarm, mut confusion) = (0i64, 0i64, 0i64, 0i64);
    for (rf, hf) in r.iter().zip(&h) {
        let (nr, nh) = (rf.len() as i64, hf.len() as i64);
        let correct = hf
            .iter()
            .filter(|&&hi| mapping[hi].is_some_and(|ri| rf.contains(&ri)))
            .count() as i64;
        total += nr;
        missed += (nr - nh).max(0);
        false_alarm += (nh - nr).max(0);
        confusion += nr.min(nh) - correct;
    }
    let secs = |frames: i64| frames as f64 * FRAME;
    DerReport {
        total: secs(total),
        missed: secs(missed),
        false_alarm: secs(false_alarm),
        confusion: secs(confusion),
    }
}

/// Maximum-weight assignment of hypothesis speakers (columns) to reference
/// speakers (rows); unmatched hypothesis speakers map to `None`.
fn best_mapping(overlap: &[Vec<i64>]) -> Vec<Option<usize>> {
    let rows = overlap.len();
    let cols = overlap.first().map_or(0, Vec::len);
    let n = rows.max(cols);
    if n == 0 {
        return vec![None; cols];
    }
    // Square cost matrix for the Hungarian algorithm (minimization).
    let max = overlap.iter().flatten().copied().max().unwrap_or(0);
    let cost = |i: usize, j: usize| -> i64 {
        if i < rows && j < cols {
            max - overlap[i][j]
        } else {
            max
        }
    };
    let assignment = hungarian(n, cost); // assignment[row] = col
    let mut mapping = vec![None; cols];
    for (i, &j) in assignment.iter().enumerate() {
        if i < rows && j < cols && overlap[i][j] > 0 {
            mapping[j] = Some(i);
        }
    }
    mapping
}

/// O(n^3) Hungarian algorithm (Kuhn-Munkres with potentials) on an n x n cost
/// matrix. Returns the column assigned to each row.
fn hungarian(n: usize, cost: impl Fn(usize, usize) -> i64) -> Vec<usize> {
    const INF: i64 = i64::MAX / 4;
    let (mut u, mut v) = (vec![0i64; n + 1], vec![0i64; n + 1]);
    let mut p = vec![0usize; n + 1]; // p[col] = row (1-based), 0 = free
    let mut way = vec![0usize; n + 1];
    for i in 1..=n {
        p[0] = i;
        let mut j0 = 0;
        let mut minv = vec![INF; n + 1];
        let mut used = vec![false; n + 1];
        loop {
            used[j0] = true;
            let i0 = p[j0];
            let (mut delta, mut j1) = (INF, 0);
            for j in 1..=n {
                if !used[j] {
                    let cur = cost(i0 - 1, j - 1) - u[i0] - v[j];
                    if cur < minv[j] {
                        minv[j] = cur;
                        way[j] = j0;
                    }
                    if minv[j] < delta {
                        delta = minv[j];
                        j1 = j;
                    }
                }
            }
            for j in 0..=n {
                if used[j] {
                    u[p[j]] += delta;
                    v[j] -= delta;
                } else {
                    minv[j] -= delta;
                }
            }
            j0 = j1;
            if p[j0] == 0 {
                break;
            }
        }
        loop {
            let j1 = way[j0];
            p[j0] = p[j1];
            j0 = j1;
            if j0 == 0 {
                break;
            }
        }
    }
    let mut row_to_col = vec![0usize; n];
    for j in 1..=n {
        if p[j] > 0 {
            row_to_col[p[j] - 1] = j - 1;
        }
    }
    row_to_col
}

#[cfg(test)]
mod tests {
    use super::*;

    fn t(start: f64, end: f64, s: &str) -> Turn {
        Turn {
            start,
            end,
            speaker: s.into(),
        }
    }

    #[test]
    fn perfect_hypothesis_with_other_names_scores_zero() {
        let r = [t(0.0, 2.0, "A"), t(2.0, 5.0, "B"), t(5.0, 6.0, "A")];
        let h = [t(0.0, 2.0, "x"), t(2.0, 5.0, "y"), t(5.0, 6.0, "x")];
        let rep = der(&r, &h);
        assert!(rep.der() < 0.5, "{rep:?}");
        assert!((rep.total - 6.0).abs() < 0.02);
    }

    #[test]
    fn missed_false_alarm_and_confusion_are_separated() {
        let r = [t(0.0, 4.0, "A"), t(4.0, 8.0, "B")];
        // 0-4 right; 4-6 wrongly given to x (confusion); 6-8 missed; 8-9 false alarm.
        let h = [t(0.0, 4.0, "x"), t(4.0, 6.0, "x"), t(8.0, 9.0, "y")];
        let rep = der(&r, &h);
        assert!((rep.confusion - 2.0).abs() < 0.02, "{rep:?}");
        assert!((rep.missed - 2.0).abs() < 0.02, "{rep:?}");
        assert!((rep.false_alarm - 1.0).abs() < 0.02, "{rep:?}");
        assert!((rep.der() - 62.5).abs() < 0.5, "{rep:?}");
    }

    #[test]
    fn hungarian_prefers_global_optimum_over_greedy() {
        // Greedy would map h0 -> r0 (5) and leave h1 -> r1 (1) = 6;
        // optimum is h0 -> r1 (4) and h1 -> r0 (4) = 8.
        let overlap = vec![vec![5, 4], vec![4, 1]];
        let m = best_mapping(&overlap);
        assert_eq!(m, vec![Some(1), Some(0)]);
    }

    #[test]
    fn extra_hypothesis_speakers_stay_unmapped() {
        let overlap = vec![vec![10, 0, 3]];
        assert_eq!(best_mapping(&overlap), vec![Some(0), None, None]);
    }
}
