//! Speaker clustering on voice embeddings, using cosine similarity.

/// Cosine similarity of two vectors; 0.0 if either is all zeros.
pub fn cosine(a: &[f32], b: &[f32]) -> f32 {
    let (mut dot, mut na, mut nb) = (0.0f32, 0.0f32, 0.0f32);
    for (x, y) in a.iter().zip(b) {
        dot += x * y;
        na += x * x;
        nb += y * y;
    }
    if na == 0.0 || nb == 0.0 {
        0.0
    } else {
        dot / (na.sqrt() * nb.sqrt())
    }
}

/// Live clustering: each embedding joins the most similar known speaker if
/// the similarity reaches `threshold`, otherwise it starts a new speaker.
/// Speakers are represented by the running mean of their embeddings.
pub struct OnlineClusterer {
    threshold: f32,
    centroids: Vec<(Vec<f32>, usize)>,
}

impl OnlineClusterer {
    pub fn new(threshold: f32) -> Self {
        Self {
            threshold,
            centroids: Vec::new(),
        }
    }

    /// Returns the speaker index (0-based, in order of first appearance).
    pub fn assign(&mut self, embedding: &[f32]) -> usize {
        let best = self
            .centroids
            .iter()
            .enumerate()
            .map(|(i, (c, _))| (i, cosine(c, embedding)))
            .max_by(|a, b| a.1.total_cmp(&b.1));
        match best {
            Some((i, sim)) if sim >= self.threshold => {
                let (centroid, count) = &mut self.centroids[i];
                *count += 1;
                let n = *count as f32;
                for (c, e) in centroid.iter_mut().zip(embedding) {
                    *c += (e - *c) / n;
                }
                i
            }
            _ => {
                self.centroids.push((embedding.to_vec(), 1));
                self.centroids.len() - 1
            }
        }
    }

    pub fn num_speakers(&self) -> usize {
        self.centroids.len()
    }
}

/// End-of-session clustering: agglomerative, average linkage. Merges the two
/// most similar groups until no pair reaches `threshold`. Returns one label
/// per embedding, numbered in order of first appearance.
pub fn recluster(embeddings: &[Vec<f32>], threshold: f32) -> Vec<usize> {
    let n = embeddings.len();
    if n == 0 {
        return Vec::new();
    }
    // sim[i][j] = average similarity between groups i and j.
    let mut sim = vec![vec![0.0f32; n]; n];
    for i in 0..n {
        for j in (i + 1)..n {
            let s = cosine(&embeddings[i], &embeddings[j]);
            sim[i][j] = s;
            sim[j][i] = s;
        }
    }
    let mut size = vec![1usize; n];
    let mut alive = vec![true; n];
    let mut group: Vec<usize> = (0..n).collect();

    loop {
        let mut best: Option<(usize, usize, f32)> = None;
        for i in 0..n {
            if !alive[i] {
                continue;
            }
            for j in (i + 1)..n {
                if alive[j] && best.is_none_or(|(_, _, s)| sim[i][j] > s) {
                    best = Some((i, j, sim[i][j]));
                }
            }
        }
        let Some((a, b, s)) = best else { break };
        if s < threshold {
            break;
        }
        // Merge b into a; update average linkage to every other group.
        let (sa, sb) = (size[a] as f32, size[b] as f32);
        for k in 0..n {
            if alive[k] && k != a && k != b {
                let merged = (sim[a][k] * sa + sim[b][k] * sb) / (sa + sb);
                sim[a][k] = merged;
                sim[k][a] = merged;
            }
        }
        size[a] += size[b];
        alive[b] = false;
        for g in group.iter_mut() {
            if *g == b {
                *g = a;
            }
        }
    }

    // Renumber groups in order of first appearance.
    let mut order: Vec<usize> = Vec::new();
    group
        .iter()
        .map(|g| {
            order.iter().position(|o| o == g).unwrap_or_else(|| {
                order.push(*g);
                order.len() - 1
            })
        })
        .collect()
}

/// Removes "micro-speakers": any cluster whose total speech (sum of
/// `weights`, in seconds) is below `min_weight` has its items moved to the
/// most similar remaining cluster. Spurious clusters come from noise, laughs
/// and crosstalk; real participants speak for longer. Labels are renumbered in
/// order of first appearance. If no cluster is big enough, labels are kept.
pub fn absorb_small(
    labels: &[usize],
    embeddings: &[Vec<f32>],
    weights: &[f64],
    min_weight: f64,
) -> Vec<usize> {
    let k = labels.iter().max().map_or(0, |m| m + 1);
    let dim = embeddings.first().map_or(0, Vec::len);
    let mut centroid = vec![vec![0.0f32; dim]; k];
    let mut weight = vec![0.0f64; k];
    for ((&l, e), &w) in labels.iter().zip(embeddings).zip(weights) {
        weight[l] += w;
        for (c, x) in centroid[l].iter_mut().zip(e) {
            *c += x;
        }
    }
    let big: Vec<usize> = (0..k).filter(|&c| weight[c] >= min_weight).collect();
    if big.is_empty() {
        return labels.to_vec();
    }
    let moved: Vec<usize> = labels
        .iter()
        .zip(embeddings)
        .map(|(&l, e)| {
            if weight[l] >= min_weight {
                l
            } else {
                *big.iter()
                    .max_by(|&&a, &&b| cosine(&centroid[a], e).total_cmp(&cosine(&centroid[b], e)))
                    .unwrap()
            }
        })
        .collect();
    let mut order: Vec<usize> = Vec::new();
    moved
        .iter()
        .map(|g| {
            order.iter().position(|o| o == g).unwrap_or_else(|| {
                order.push(*g);
                order.len() - 1
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn v(x: f32, y: f32) -> Vec<f32> {
        vec![x, y]
    }

    #[test]
    fn cosine_basics() {
        assert!((cosine(&[1.0, 0.0], &[2.0, 0.0]) - 1.0).abs() < 1e-6);
        assert!(cosine(&[1.0, 0.0], &[0.0, 1.0]).abs() < 1e-6);
        assert_eq!(cosine(&[0.0, 0.0], &[1.0, 0.0]), 0.0);
    }

    #[test]
    fn online_groups_similar_and_splits_different() {
        let mut c = OnlineClusterer::new(0.8);
        assert_eq!(c.assign(&v(1.0, 0.05)), 0);
        assert_eq!(c.assign(&v(0.0, 1.0)), 1);
        assert_eq!(c.assign(&v(1.0, 0.0)), 0);
        assert_eq!(c.assign(&v(0.05, 1.0)), 1);
        assert_eq!(c.num_speakers(), 2);
    }

    #[test]
    fn recluster_finds_two_groups_in_first_appearance_order() {
        let e = vec![
            v(0.0, 1.0),
            v(1.0, 0.0),
            v(0.1, 1.0),
            v(1.0, 0.1),
            v(0.05, 1.0),
        ];
        assert_eq!(recluster(&e, 0.8), vec![0, 1, 0, 1, 0]);
    }

    #[test]
    fn small_clusters_join_the_nearest_big_one() {
        let e = vec![
            v(1.0, 0.0),
            v(1.0, 0.1),
            v(0.0, 1.0),
            v(0.1, 1.0),
            v(0.9, 0.2),
        ];
        let labels = vec![0, 0, 1, 1, 2];
        let w = vec![5.0, 5.0, 5.0, 5.0, 1.0];
        // Cluster 2 has 1 s of speech and is closest to cluster 0.
        assert_eq!(absorb_small(&labels, &e, &w, 3.0), vec![0, 0, 1, 1, 0]);
        // Nothing is big enough: keep labels as they are.
        assert_eq!(absorb_small(&labels, &e, &w, 100.0), labels);
    }

    #[test]
    fn recluster_threshold_controls_merging() {
        let e = vec![v(1.0, 0.0), v(1.0, 1.0), v(0.0, 1.0)];
        // cos(45°) ≈ 0.707: with a high threshold nothing merges.
        assert_eq!(recluster(&e, 0.9), vec![0, 1, 2]);
        // With a low threshold everything ends up together.
        assert_eq!(recluster(&e, 0.0), vec![0, 0, 0]);
        assert!(recluster(&[], 0.5).is_empty());
    }
}
