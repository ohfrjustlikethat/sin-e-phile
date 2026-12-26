//! A few thousand vectors in one file, searched by looking at every one (Phase 26, ADR-0067): what there is to read.
//!
//! The films' graph exists because a million vectors cannot be looked at one by one within a search. Twenty thousand
//! can, in a few milliseconds, and looking at all of them is exact, can leave out whatever is not wanted, and needs no
//! graph to build. They are kept apart from the films' so that nothing found among films changes.

use std::cmp::Ordering;
use std::collections::{BinaryHeap, HashMap};
use std::path::{Path, PathBuf};

use crate::{Neighbour, VectorIndexError};

const MAGIC: &[u8; 8] = b"SPFLAT1\n";
/// Magic, dimensions (u32), how many (u32).
const HEAD: usize = 16;

/// Where the vectors of what there is to read are kept, named after the model that made them.
pub fn reading_path(data_dir: &Path) -> PathBuf {
    data_dir.join(format!(
        "reading-vectors-{}.bin",
        sinephile_embedding::MODEL
    ))
}

/// Vectors by id.
#[derive(Debug, Clone)]
pub struct Flat {
    dimensions: usize,
    ids: Vec<i64>,
    /// One after another, `dimensions` each.
    vectors: Vec<i8>,
    lengths: Vec<f32>,
    at: HashMap<i64, usize>,
}

fn length(v: &[i8]) -> f32 {
    (v.iter().map(|x| i32::from(*x) * i32::from(*x)).sum::<i32>() as f32).sqrt()
}

fn dot(a: &[i8], b: &[i8]) -> f32 {
    a.iter()
        .zip(b)
        .map(|(x, y)| i32::from(*x) * i32::from(*y))
        .sum::<i32>() as f32
}

/// The furthest of those kept is on top, to be the first to go.
struct Kept(f32, i64);

impl PartialEq for Kept {
    fn eq(&self, other: &Self) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}
impl Eq for Kept {}
impl PartialOrd for Kept {
    fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}
impl Ord for Kept {
    fn cmp(&self, other: &Self) -> Ordering {
        self.0.total_cmp(&other.0).then(self.1.cmp(&other.1))
    }
}

impl Flat {
    pub fn new(dimensions: usize) -> Self {
        Self {
            dimensions,
            ids: Vec::new(),
            vectors: Vec::new(),
            lengths: Vec::new(),
            at: HashMap::new(),
        }
    }

    /// The file at `path`, or none yet. One that is not whole is none: what is in it can be made again.
    pub fn open(path: &Path, dimensions: usize) -> Self {
        std::fs::read(path)
            .ok()
            .and_then(|bytes| Self::read(&bytes, dimensions))
            .unwrap_or_else(|| Self::new(dimensions))
    }

    fn read(bytes: &[u8], dimensions: usize) -> Option<Self> {
        let number = |at: usize| -> Option<usize> {
            let four: [u8; 4] = bytes.get(at..at + 4)?.try_into().ok()?;
            usize::try_from(u32::from_le_bytes(four)).ok()
        };
        let count = number(12)?;
        if bytes.get(..8)? != MAGIC || number(8)? != dimensions {
            return None;
        }
        let vectors_at = HEAD.checked_add(count.checked_mul(8)?)?;
        if bytes.len() != vectors_at.checked_add(count.checked_mul(dimensions)?)? {
            return None;
        }
        let mut flat = Self::new(dimensions);
        let vectors = bytes[vectors_at..].chunks_exact(dimensions.max(1));
        for (at, vector) in (HEAD..vectors_at).step_by(8).zip(vectors) {
            let id = i64::from_le_bytes(bytes[at..at + 8].try_into().ok()?);
            let vector: Vec<i8> = vector.iter().map(|b| i8::from_le_bytes([*b])).collect();
            flat.put(id, &vector);
        }
        Some(flat)
    }

    fn put(&mut self, id: i64, vector: &[i8]) {
        if let Some(&at) = self.at.get(&id) {
            self.vectors[at * self.dimensions..(at + 1) * self.dimensions].copy_from_slice(vector);
            self.lengths[at] = length(vector);
            return;
        }
        self.at.insert(id, self.ids.len());
        self.ids.push(id);
        self.vectors.extend_from_slice(vector);
        self.lengths.push(length(vector));
    }

    /// Add a vector, or put it in the place of the one with its id.
    pub fn insert(&mut self, id: i64, vector: &[i8]) -> Result<(), VectorIndexError> {
        if vector.len() != self.dimensions {
            return Err(VectorIndexError::Dimension {
                index: self.dimensions,
                query: vector.len(),
            });
        }
        self.put(id, vector);
        Ok(())
    }

    /// Write it whole or not at all.
    pub fn save(&self, path: &Path) -> Result<(), VectorIndexError> {
        let mut bytes = Vec::with_capacity(HEAD + self.ids.len() * (8 + self.dimensions));
        bytes.extend_from_slice(MAGIC);
        bytes.extend_from_slice(&(self.dimensions as u32).to_le_bytes());
        bytes.extend_from_slice(&(self.ids.len() as u32).to_le_bytes());
        for id in &self.ids {
            bytes.extend_from_slice(&id.to_le_bytes());
        }
        bytes.extend(self.vectors.iter().map(|v| v.to_le_bytes()[0]));
        let part = path.with_extension("part");
        std::fs::write(&part, bytes)
            .and_then(|()| std::fs::rename(&part, path))
            .map_err(|source| VectorIndexError::Io {
                path: path.to_string_lossy().to_string(),
                source,
            })
    }

    /// The `k` nearest of those `wanted`, the nearest first.
    pub fn nearest(&self, query: &[i8], k: usize, wanted: impl Fn(i64) -> bool) -> Vec<Neighbour> {
        let size = length(query);
        if query.len() != self.dimensions || size == 0.0 || k == 0 {
            return Vec::new();
        }
        let mut kept: BinaryHeap<Kept> = BinaryHeap::with_capacity(k + 1);
        let rows = self.vectors.chunks_exact(self.dimensions);
        for ((id, vector), len) in self.ids.iter().zip(rows).zip(&self.lengths) {
            if *len == 0.0 || !wanted(*id) {
                continue;
            }
            let one = Kept(1.0 - dot(query, vector) / (size * len), *id);
            if kept.len() < k {
                kept.push(one);
            } else if kept.peek().is_some_and(|worst| one < *worst) {
                kept.pop();
                kept.push(one);
            }
        }
        kept.into_sorted_vec()
            .into_iter()
            .map(|Kept(distance, media_item_id)| Neighbour {
                media_item_id,
                distance,
            })
            .collect()
    }

    pub fn vector(&self, id: i64) -> Option<&[i8]> {
        let at = *self.at.get(&id)?;
        self.vectors
            .get(at * self.dimensions..(at + 1) * self.dimensions)
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ids(found: &[Neighbour]) -> Vec<i64> {
        found.iter().map(|n| n.media_item_id).collect()
    }

    #[test]
    fn the_nearest_are_found_and_kept_across_a_save() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("v.bin");
        let mut flat = Flat::open(&path, 2);
        assert!(flat.is_empty());
        for (id, v) in [
            (7, [100, 0]),
            (3, [90, 40]),
            (9, [0, 100]),
            (4, [-100, 0]),
            (5, [0, 0]),
        ] {
            flat.insert(id, &v).expect("insert");
        }
        assert!(flat.insert(1, &[1, 2, 3]).is_err());
        flat.save(&path).expect("save");
        let mut flat = Flat::open(&path, 2);
        assert_eq!(flat.len(), 5);
        // One with no direction is near nothing.
        assert_eq!(ids(&flat.nearest(&[100, 0], 9, |_| true)), [7, 3, 9, 4]);
        assert_eq!(ids(&flat.nearest(&[100, 0], 2, |id| id != 7)), [3, 9]);
        assert_eq!(flat.nearest(&[0, 0], 9, |_| true), []);
        assert!(flat.nearest(&[1, 0], 1, |_| true)[0].distance.abs() < 1e-6);
        // In the place of the one it had.
        flat.insert(4, &[99, 1]).expect("insert");
        assert_eq!((flat.len(), flat.vector(4)), (5, Some([99, 1].as_slice())));
        assert_eq!(ids(&flat.nearest(&[100, 0], 2, |_| true)), [7, 4]);
        assert_eq!(flat.vector(8), None);
    }

    #[test]
    fn a_file_that_is_not_whole_or_not_ours_is_none_at_all() {
        let dir = tempfile::tempdir().expect("dir");
        let path = dir.path().join("v.bin");
        let mut flat = Flat::new(2);
        flat.insert(7, &[1, 2]).expect("insert");
        flat.save(&path).expect("save");
        let whole = std::fs::read(&path).expect("read");
        assert_eq!(Flat::open(&path, 3).len(), 0, "of another model");
        for end in 0..whole.len() {
            std::fs::write(&path, &whole[..end]).expect("write");
            assert_eq!(Flat::open(&path, 2).len(), 0, "cut at {end}");
        }
        let mut huge = whole;
        huge[12..16].copy_from_slice(&u32::MAX.to_le_bytes());
        std::fs::write(&path, &huge).expect("write");
        assert_eq!(Flat::open(&path, 2).len(), 0);
    }
}
