// Copyright 2026 Thomas Johannesson
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! Randomized histories: the deduplicated matrix must keep exactly what listing
//! every path and deduplicating would. `spg::columns` reuses the generator.

use super::*;

/// A small deterministic generator, so a failing history can be replayed from
/// its seed.
pub(in crate::fragmap) struct XorShift(pub(in crate::fragmap) u64);

impl XorShift {
    pub(in crate::fragmap) fn below(&mut self, n: u32) -> u32 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 % n as u64) as u32
    }
}

/// Hunks for one change to a file of `len` lines, close together so that
/// commits overlap often, with pure insertions and pure deletions among them.
fn random_hunks(rng: &mut XorShift, len: &mut u32) -> Vec<Hunk> {
    let mut hunks = Vec::new();
    let mut at = 1 + rng.below(4);
    let mut delta: i64 = 0;
    loop {
        let old_lines = rng.below(4);
        let new_lines = if old_lines == 0 {
            1 + rng.below(3)
        } else {
            rng.below(4)
        };
        // The last old line the hunk reaches; a pure insertion's is the one
        // it follows.
        if at + old_lines - 1 > *len {
            break;
        }
        let new_at = (at as i64 + delta) as u32;
        hunks.push(Hunk {
            old_start: if old_lines > 0 { at } else { at - 1 },
            old_lines,
            new_start: if new_lines > 0 { new_at } else { new_at - 1 },
            new_lines,
            lines: vec![],
        });
        delta += new_lines as i64 - old_lines as i64;
        at += old_lines + 1 + rng.below(6);
        if rng.below(3) == 0 {
            break;
        }
    }
    *len = (*len as i64 + delta) as u32;
    hunks
}

pub(in crate::fragmap) fn random_history(seed: u64) -> Vec<CommitDiff> {
    let mut rng = XorShift(seed.wrapping_mul(0x9E37_79B9_7F4A_7C15) | 1);
    let files = ["a.txt", "b.txt", "c.txt"];
    let mut lengths = vec![12 + rng.below(12); files.len()];
    let commits = 2 + rng.below(7);
    (0..commits)
        .map(|commit| {
            let mut changes = Vec::new();
            for (path, len) in files.iter().zip(lengths.iter_mut()) {
                if rng.below(3) == 0 {
                    continue;
                }
                let hunks = random_hunks(&mut rng, len);
                if !hunks.is_empty() {
                    changes.push(FileDiff {
                        old_path: Some(PathBuf::from(path)),
                        new_path: Some(PathBuf::from(path)),
                        status: crate::DeltaStatus::Modified,
                        is_binary: false,
                        hunks,
                    });
                }
            }
            make_commit_diff(&format!("{:040x}", commit + 1), changes)
        })
        .collect()
}

/// The deduplicated matrix is computed without listing every path through
/// the span propagation graph; it must keep exactly what listing them and
/// deduplicating would.
#[test]
fn deduplicated_columns_match_deduplicating_every_path() {
    for seed in 0..2000 {
        let diffs = random_history(seed);
        let columns = build_fragmap(&diffs, true, &mut |_| true).unwrap();
        let mut every_path = build_fragmap(&diffs, false, &mut |_| true).unwrap();
        deduplicate_clusters(&mut every_path.clusters);
        assert_eq!(columns.clusters, every_path.clusters, "seed {seed}");
    }
}
