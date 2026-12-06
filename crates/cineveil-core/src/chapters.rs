//! Chapter sanitization and timeline normalization (`CHAPTER-SANITIZE-001`).
//!
//! Preserves verified Screenbox `ChapterHelper` semantics including #992 out-of-bounds
//! filtering, missing-duration derivation, chronological sorting, and overlap clamping.

use serde::{Deserialize, Serialize};

use crate::RawChapter;

/// Validated, non-overlapping, chronologically sorted media chapter.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Chapter {
    pub start_ms: i64,
    pub duration_ms: i64,
    pub title: String,
}

/// Sanitize raw chapter entries against the stream's `natural_duration_ms`.
///
/// Guarantees:
/// - Every returned chapter has `start_ms >= 0` and `duration_ms >= 0`.
/// - When `natural_duration_ms > 0`, every chapter satisfies `start_ms < natural_duration_ms`
///   and `start_ms + duration_ms <= natural_duration_ms`.
/// - Chapters are sorted stably by `start_ms` ascending with zero overlaps.
#[must_use]
pub fn sanitize_chapters(raw: &[RawChapter], natural_duration_ms: i64) -> Vec<Chapter> {
    if raw.is_empty() {
        return Vec::new();
    }

    let mut valid: Vec<&RawChapter> = raw
        .iter()
        .filter(|c| {
            c.start_ms >= 0 && (natural_duration_ms <= 0 || c.start_ms < natural_duration_ms)
        })
        .collect();

    valid.sort_by_key(|c| c.start_ms);

    let mut sanitized = Vec::with_capacity(valid.len());
    for i in 0..valid.len() {
        let current = valid[i];
        let start_ms = current.start_ms;
        let mut duration_ms = current.duration_ms;

        let max_allowed = if i + 1 < valid.len() {
            Some(valid[i + 1].start_ms.saturating_sub(start_ms))
        } else if natural_duration_ms > 0 {
            Some(natural_duration_ms.saturating_sub(start_ms))
        } else {
            None
        };

        if duration_ms <= 0 {
            duration_ms = max_allowed.unwrap_or(0);
        } else if let Some(max_d) = max_allowed
            && duration_ms > max_d
        {
            duration_ms = max_d;
        }

        sanitized.push(Chapter {
            start_ms,
            duration_ms: duration_ms.max(0),
            title: current.title.clone(),
        });
    }

    sanitized
}

/// Find the active chapter index for a given playback position in milliseconds.
#[must_use]
pub fn chapter_index_at(chapters: &[Chapter], position_ms: i64) -> Option<usize> {
    if chapters.is_empty() || position_ms < 0 {
        return None;
    }
    let idx = chapters.partition_point(|c| c.start_ms <= position_ms);
    if idx == 0 { None } else { Some(idx - 1) }
}

#[cfg(test)]
mod tests {
    use proptest::prelude::*;

    use super::*;

    fn min_ms(m: i64) -> i64 {
        m * 60_000
    }

    #[test]
    fn oracle_empty_returns_empty() {
        assert!(sanitize_chapters(&[], min_ms(10)).is_empty());
    }

    #[test]
    fn oracle_issue_992_chapter_after_natural_duration_filtered() {
        let raw = [RawChapter {
            start_ms: (3600 + 54 * 60 + 39) * 1000,
            duration_ms: -1,
            title: "Credits".to_owned(),
        }];
        let res = sanitize_chapters(&raw, (56 * 60 + 28) * 1000);
        assert!(res.is_empty());
    }

    #[test]
    fn oracle_faulty_last_chapter_filtered_keeps_valid() {
        let raw = [
            RawChapter {
                start_ms: 0,
                duration_ms: min_ms(10),
                title: "Intro".to_owned(),
            },
            RawChapter {
                start_ms: min_ms(10),
                duration_ms: min_ms(20),
                title: "Episode".to_owned(),
            },
            RawChapter {
                start_ms: min_ms(120),
                duration_ms: min_ms(5),
                title: "Faulty".to_owned(),
            },
        ];
        let res = sanitize_chapters(&raw, min_ms(45));
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].title, "Intro");
        assert_eq!(res[1].title, "Episode");
    }

    #[test]
    fn oracle_unknown_or_negative_duration_derived() {
        let raw = [
            RawChapter {
                start_ms: 0,
                duration_ms: -1,
                title: "Chapter 1".to_owned(),
            },
            RawChapter {
                start_ms: min_ms(15),
                duration_ms: 0,
                title: "Chapter 2".to_owned(),
            },
        ];
        let res = sanitize_chapters(&raw, min_ms(45));
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].duration_ms, min_ms(15));
        assert_eq!(res[1].duration_ms, min_ms(30));
    }

    #[test]
    fn oracle_negative_start_filtered_and_unsorted_sorted() {
        let raw = [
            RawChapter {
                start_ms: -5000,
                duration_ms: 10_000,
                title: "Invalid".to_owned(),
            },
            RawChapter {
                start_ms: min_ms(20),
                duration_ms: min_ms(5),
                title: "Part 2".to_owned(),
            },
            RawChapter {
                start_ms: min_ms(5),
                duration_ms: min_ms(5),
                title: "Part 1".to_owned(),
            },
        ];
        let res = sanitize_chapters(&raw, min_ms(30));
        assert_eq!(res.len(), 2);
        assert_eq!(res[0].title, "Part 1");
        assert_eq!(res[1].title, "Part 2");
    }

    #[test]
    fn oracle_overlap_and_tail_clamped() {
        let raw = [
            RawChapter {
                start_ms: 0,
                duration_ms: min_ms(20),
                title: "Chapter 1".to_owned(),
            },
            RawChapter {
                start_ms: min_ms(10),
                duration_ms: min_ms(30),
                title: "Chapter 2".to_owned(),
            },
        ];
        let res = sanitize_chapters(&raw, min_ms(30));
        assert_eq!(res[0].duration_ms, min_ms(10));
        assert_eq!(res[1].duration_ms, min_ms(20));
    }

    #[test]
    fn oracle_zero_natural_duration_and_identical_starts() {
        let raw_zero = [
            RawChapter {
                start_ms: 0,
                duration_ms: 0,
                title: "P1".to_owned(),
            },
            RawChapter {
                start_ms: min_ms(10),
                duration_ms: 0,
                title: "P2".to_owned(),
            },
        ];
        let res_zero = sanitize_chapters(&raw_zero, 0);
        assert_eq!(res_zero[0].duration_ms, min_ms(10));
        assert_eq!(res_zero[1].duration_ms, 0);

        let raw_dup = [
            RawChapter {
                start_ms: min_ms(5),
                duration_ms: min_ms(10),
                title: "Dup 1".to_owned(),
            },
            RawChapter {
                start_ms: min_ms(5),
                duration_ms: min_ms(5),
                title: "Dup 2".to_owned(),
            },
        ];
        let res_dup = sanitize_chapters(&raw_dup, min_ms(20));
        assert_eq!(res_dup[0].duration_ms, 0);
        assert_eq!(res_dup[1].duration_ms, min_ms(5));
    }

    proptest! {
        #[test]
        fn prop_sanitized_chapters_never_overlap_or_exceed_duration(
            natural_dur in -10_000_i64..10_000_000_i64,
            entries in prop::collection::vec((-10_000_i64..12_000_000_i64, -5_000_i64..5_000_000_i64), 0..40)
        ) {
            let raw: Vec<RawChapter> = entries
                .into_iter()
                .enumerate()
                .map(|(i, (s, d))| RawChapter { start_ms: s, duration_ms: d, title: format!("C{i}") })
                .collect();
            let out = sanitize_chapters(&raw, natural_dur);
            for w in out.windows(2) {
                prop_assert!(w[0].start_ms <= w[1].start_ms);
                prop_assert!(w[0].start_ms + w[0].duration_ms <= w[1].start_ms);
            }
            for c in &out {
                prop_assert!(c.start_ms >= 0);
                prop_assert!(c.duration_ms >= 0);
                if natural_dur > 0 {
                    prop_assert!(c.start_ms < natural_dur);
                    prop_assert!(c.start_ms + c.duration_ms <= natural_dur);
                }
            }
        }
    }
}
