//! External subtitle filename discovery and preferred language track matching
//! (`SUBTITLE-MATCH-001`).

use std::path::Path;

use crate::MediaTrack;
use crate::media::is_supported_subtitle;

const TOKEN_SEPARATORS: &[char] = &[
    ' ', '.', '_', '-', '[', ']', '(', ')', '{', '}', ',', ';', '"', '\'',
];

/// Tokenize a media file stem on Screenbox's 14 filename separators, omitting empty tokens.
#[must_use]
pub fn tokenize_media_stem(file_name: &str) -> Vec<String> {
    if file_name.trim().is_empty() {
        return Vec::new();
    }
    let stem = Path::new(file_name)
        .file_stem()
        .map(|s| s.to_string_lossy().into_owned())
        .unwrap_or_default();

    stem.split(TOKEN_SEPARATORS)
        .filter(|tok| !tok.is_empty())
        .map(ToOwned::to_owned)
        .collect()
}

/// Match sibling subtitle file names against `source_file_name`:
/// - **Strategy A (Strict Skeleton)**: case-insensitive ordered token match (`^t1.*t2.*...$`).
/// - **Strategy B (Partial Fallback)**: if Strategy A yields 0 matches and `tokens.len() > 1`,
///   retry with the first `min(tokens.len() - 1, 3)` tokens.
#[must_use]
pub fn match_subtitle_file_names(
    source_file_name: &str,
    candidate_file_names: &[String],
) -> Vec<String> {
    let tokens = tokenize_media_stem(source_file_name);
    if tokens.is_empty() || candidate_file_names.is_empty() {
        return Vec::new();
    }

    let lower_tokens: Vec<String> = tokens.iter().map(|t| t.to_lowercase()).collect();

    let mut matches = filter_candidates(candidate_file_names, &lower_tokens);
    if matches.is_empty() && lower_tokens.len() > 1 {
        let take_n = (lower_tokens.len() - 1).min(3);
        matches = filter_candidates(candidate_file_names, &lower_tokens[..take_n]);
    }
    matches
}

fn filter_candidates(candidates: &[String], lower_tokens: &[String]) -> Vec<String> {
    candidates
        .iter()
        .filter(|name| {
            let ext = Path::new(name)
                .extension()
                .and_then(|e| e.to_str())
                .unwrap_or_default();
            is_supported_subtitle(ext) && matches_ordered_tokens(name, lower_tokens)
        })
        .cloned()
        .collect()
}

/// Exact literal, Unicode case-folded equivalent of `^t1.*t2.*...$` without regex compilation.
fn matches_ordered_tokens(candidate: &str, lower_tokens: &[String]) -> bool {
    let Some((first, rest)) = lower_tokens.split_first() else {
        return false;
    };
    let cand_lower = candidate.to_lowercase();
    let Some(mut tail) = cand_lower.strip_prefix(first.as_str()) else {
        return false;
    };
    for tok in rest {
        let Some(pos) = tail.find(tok.as_str()) else {
            return false;
        };
        tail = &tail[pos + tok.len()..];
    }
    true
}

/// Select the preferred subtitle track index given a comma-separated preference list
/// (e.g. `"zh,zho,Chinese,en,English"`).
///
/// Mirrors Screenbox `SubtitleService.FindPreferredSubtitleIndex`:
/// - Empty tracks or empty preference string -> `None`.
/// - Single subtitle track with non-empty preference string -> `Some(0)`.
/// - Multiple tracks -> first track matching highest-priority preference by exact language tag
///   or case-insensitive language/title match.
#[must_use]
pub fn find_preferred_subtitle_index(
    subtitle_tracks: &[MediaTrack],
    preferred_languages: &str,
) -> Option<usize> {
    if subtitle_tracks.is_empty() || preferred_languages.trim().is_empty() {
        return None;
    }
    if subtitle_tracks.len() == 1 {
        return Some(0);
    }

    for pref in preferred_languages
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
    {
        let pref_lower = pref.to_lowercase();
        for (idx, track) in subtitle_tracks.iter().enumerate() {
            if track.language == pref
                || track.language.to_lowercase() == pref_lower
                || track.title.to_lowercase() == pref_lower
            {
                return Some(idx);
            }
        }
    }

    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::TrackKind;

    fn sub(id: i64, title: &str, lang: &str) -> MediaTrack {
        MediaTrack {
            id,
            kind: TrackKind::Subtitle,
            title: title.to_owned(),
            language: lang.to_owned(),
            codec: "subrip".to_owned(),
            selected: false,
            external: false,
            default_track: false,
        }
    }

    #[test]
    fn oracle_strict_skeleton_match() {
        let candidates = vec![
            "Iron.Man.2008.en.srt".to_owned(),
            "Iron Man 2008 (1080p).fr.ass".to_owned(),
            "Iron.Man.2008.mp4".to_owned(),
            "Other.Movie.2008.srt".to_owned(),
        ];
        let matches = match_subtitle_file_names("Iron.Man.2008.mkv", &candidates);
        assert_eq!(
            matches,
            vec!["Iron.Man.2008.en.srt", "Iron Man 2008 (1080p).fr.ass"]
        );
    }

    #[test]
    fn oracle_fallback_partial_tokens() {
        let candidates = vec![
            "Iron.Man.en.srt".to_owned(),
            "Something.Else.srt".to_owned(),
        ];
        let matches = match_subtitle_file_names("Iron.Man.2008.mkv", &candidates);
        assert_eq!(matches, vec!["Iron.Man.en.srt"]);
    }

    #[test]
    fn handles_regex_metacharacters_and_unicode_safely() {
        let candidates = vec![
            "电影+测试(C++).[2026].zh.ass".to_owned(),
            "unrelated.srt".to_owned(),
        ];
        let matches = match_subtitle_file_names("电影+测试(C++).2026.mkv", &candidates);
        assert_eq!(matches, vec!["电影+测试(C++).[2026].zh.ass"]);
    }

    #[test]
    fn oracle_preferred_subtitle_selection() {
        let one = [sub(1, "Track 1", "ja")];
        assert_eq!(find_preferred_subtitle_index(&[], "en"), None);
        assert_eq!(find_preferred_subtitle_index(&one, ""), None);
        assert_eq!(find_preferred_subtitle_index(&one, "en,English"), Some(0));

        let multi = [
            sub(1, "French", "fr"),
            sub(2, "Spanish", "es"),
            sub(3, "English", "en"),
        ];
        assert_eq!(find_preferred_subtitle_index(&multi, "es,en"), Some(1));
        assert_eq!(find_preferred_subtitle_index(&multi, "de,English"), Some(2));
        assert_eq!(find_preferred_subtitle_index(&multi, "ko"), None);
    }

    #[test]
    fn ordered_token_matcher_handles_case_folding_order_and_non_subtitles() {
        let candidates = vec![
            "2008.Iron.Man.en.srt".to_owned(), // reversed order -> should not strict-match
            "IRON_MAN_2008.ZH-HANT.ASS".to_owned(),
            "iron.man.2008.nfo".to_owned(), // non-subtitle extension
            "Iron.Man.2008.Director.Cut.vtt".to_owned(),
        ];
        let matches = match_subtitle_file_names("Iron.Man.2008.mkv", &candidates);
        assert_eq!(
            matches,
            vec![
                "IRON_MAN_2008.ZH-HANT.ASS",
                "Iron.Man.2008.Director.Cut.vtt"
            ]
        );
    }
}
