//! Filename matching. Every candidate gets a 0-100 confidence:
//!
//! | score  | rule                                                                  |
//! |--------|-----------------------------------------------------------------------|
//! | 100    | same stem (case-insensitive, extension ignored)                       |
//! | 90-99  | same name once separators, zero padding and edit suffixes are removed |
//! | 75-89  | candidate starts with the whole original name and adds something      |
//! | 55-85  | one name contains the other in a weaker way                           |
//! | 60-75  | first `prefix_len` characters agree (only used if nothing better)     |
//! | 0-90   | fuzzy: how much of the names consists of (nearly) equal words         |
//!
//! Numbers identify an image, so names whose numbers disagree never pass 40:
//! `photo_001` and `photo_002` look alike but are different photos.

/// Words that editing tools and people add without changing which photo it is.
const NOISE: &[&str] = &[
    "ai",
    "copy",
    "edit",
    "edited",
    "enhance",
    "enhanced",
    "final",
    "generated",
    "orig",
    "original",
    "output",
    "result",
    "upscale",
    "upscaled",
    "variant",
    "variation",
];

const CONFLICTING_NUMBERS_CAP: f32 = 40.;
const MISSING_NUMBERS_CAP: f32 = 45.;

/// A filename prepared for matching, so that scanning parses each name only once.
#[derive(Debug, Clone)]
pub struct Name {
    /// Lowercase name without extension, separators collapsed to `_`.
    stem: String,
    /// Words and numbers without edit suffixes; numbers without zero padding.
    tokens: Vec<String>,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Match {
    pub index: usize,
    pub score: f32,
    /// Only the configured prefix agrees.
    prefix_only: bool,
}

impl Name {
    pub fn parse(file_name: &str) -> Self {
        let stem = match file_name.rsplit_once('.') {
            Some((stem, _)) if !stem.is_empty() => stem,
            _ => file_name,
        }
        .to_lowercase();
        let words: Vec<&str> =
            stem.split(|c: char| !c.is_alphanumeric()).filter(|word| !word.is_empty()).collect();
        let mut tokens = tokenize(&words, true);
        if tokens.is_empty() {
            // The whole name is made of suffix words, e.g. `original.jpg`.
            tokens = tokenize(&words, false);
        }
        Self { stem: words.join("_"), tokens }
    }

    fn numbers(&self) -> impl Iterator<Item = &String> {
        self.tokens.iter().filter(|token| is_number(token))
    }

    fn len(&self) -> usize {
        self.tokens.iter().map(|token| token.chars().count()).sum()
    }
}

/// Splits words into runs of digits and non-digits, dropping edit suffixes such as `edited`,
/// `final2` and `v3`.
fn tokenize(words: &[&str], drop_noise: bool) -> Vec<String> {
    let mut tokens = Vec::new();
    for word in words {
        let mut rest = *word;
        while let Some(first) = rest.chars().next() {
            let digits = first.is_ascii_digit();
            let end = rest.find(|c: char| c.is_ascii_digit() != digits).unwrap_or(rest.len());
            let (run, tail) = rest.split_at(end);
            rest = tail;
            if drop_noise && !digits {
                let version = is_number(tail);
                if run == "v" && version {
                    break;
                }
                if NOISE.contains(&run) {
                    // `edit2` is a revision, `output001` is an image number.
                    if version && tail.len() <= 2 && !tail.starts_with('0') {
                        break;
                    }
                    continue;
                }
            }
            let run = if digits { run.trim_start_matches('0') } else { run };
            tokens.push(if run.is_empty() { "0" } else { run }.to_owned());
        }
    }
    tokens
}

fn is_number(token: &str) -> bool {
    !token.is_empty() && token.bytes().all(|b| b.is_ascii_digit())
}

/// All candidates, best first.
pub fn rank<'a>(
    original: &Name,
    candidates: impl IntoIterator<Item = &'a Name>,
    prefix_len: usize,
) -> Vec<Match> {
    let mut matches: Vec<(Match, usize, &Name)> = candidates
        .into_iter()
        .enumerate()
        .map(|(index, name)| {
            let (score, prefix_only) = score(original, name, prefix_len);
            (Match { index, score, prefix_only }, shared_start(original, name), name)
        })
        .collect();
    matches.sort_by(|(a, a_shared, a_name), (b, b_shared, b_name)| {
        b.score
            .total_cmp(&a.score)
            .then(b_shared.cmp(a_shared))
            .then_with(|| a_name.stem.cmp(&b_name.stem))
    });
    matches.into_iter().map(|(found, ..)| found).collect()
}

/// The ranked candidates that are confident enough to be shown automatically.
pub fn suggest<'a>(
    original: &Name,
    candidates: impl IntoIterator<Item = &'a Name>,
    prefix_len: usize,
    min_score: u8,
) -> Vec<Match> {
    let mut matches = rank(original, candidates, prefix_len);
    matches.retain(|found| found.score >= f32::from(min_score));
    if matches.iter().any(|found| !found.prefix_only) {
        matches.retain(|found| !found.prefix_only);
    }
    matches
}

fn score(original: &Name, candidate: &Name, prefix_len: usize) -> (f32, bool) {
    let (a, b) = (original, candidate);
    if a.tokens.is_empty() || b.tokens.is_empty() {
        return (if a.stem == b.stem && !a.stem.is_empty() { 100. } else { 0. }, false);
    }
    if a.stem == b.stem {
        return (100., false);
    }
    // Compared without word boundaries, so `golden_gate` equals `goldengate`.
    if a.numbers().eq(b.numbers()) && a.tokens.concat() == b.tokens.concat() {
        let shared = shared_start(a, b) as f32 / a.stem.chars().count() as f32;
        return (90. + 9. * shared, false);
    }

    let (a_len, b_len) = (a.len() as f32, b.len() as f32);
    let a_numbers = a.numbers().count();
    let b_numbers = b.numbers().count();
    let shared_numbers = a.numbers().zip(b.numbers()).take_while(|(x, y)| x == y).count();

    // `photo_001` in `photo_001_sunset` or `comfyui_00012_photo_001`.
    if let Some(at) = find(&b.tokens, &a.tokens) {
        let coverage = a_len / b_len;
        if at == 0 && (a_numbers > 0 || b_numbers == 0) {
            return (75. + 14. * coverage, false);
        }
        if a_numbers < a.tokens.len() || a_numbers == b_numbers {
            return (55. + 25. * coverage, false);
        }
    }
    // `photo_001_sunset` contains `photo_001`; `photo_001` contains `001`.
    if a_numbers > 0
        && a_numbers == b_numbers
        && let Some(at) = find(&a.tokens, &b.tokens)
    {
        return (if at == 0 { 70. + 15. * b_len / a_len } else { 55. }, false);
    }

    let cap = if shared_numbers < a_numbers.min(b_numbers) {
        CONFLICTING_NUMBERS_CAP
    } else if b_numbers < a_numbers {
        MISSING_NUMBERS_CAP
    } else {
        100.
    };
    let fuzzy = (90. * shared_words(a, b).powi(3)).min(cap);

    if cap == 100. && prefix_len > 0 {
        let shared = shared_start(a, b);
        let shorter = a.stem.chars().count().min(b.stem.chars().count());
        let prefix = 60. + 15. * shared as f32 / shorter as f32;
        if shared >= prefix_len && prefix > fuzzy {
            return (prefix, true);
        }
    }
    (fuzzy, false)
}

/// Number of leading characters both names have in common.
fn shared_start(a: &Name, b: &Name) -> usize {
    a.stem.chars().zip(b.stem.chars()).take_while(|(x, y)| x == y).count()
}

fn find(haystack: &[String], needle: &[String]) -> Option<usize> {
    haystack.windows(needle.len()).position(|window| window == needle)
}

/// Share of both names (0-1, by length) made of words that are equal or differ by a typo.
fn shared_words(a: &Name, b: &Name) -> f32 {
    let mut unused: Vec<&String> = b.tokens.iter().collect();
    let mut shared = 0.;
    for token in &a.tokens {
        let best = unused
            .iter()
            .enumerate()
            .map(|(i, other)| (i, word_similarity(token, other)))
            .max_by(|(_, x), (_, y)| x.total_cmp(y));
        if let Some((i, similarity)) = best.filter(|(_, similarity)| *similarity > 0.) {
            let other = unused.swap_remove(i);
            shared += similarity * (token.chars().count() + other.chars().count()) as f32;
        }
    }
    shared / (a.len() + b.len()) as f32
}

fn word_similarity(a: &str, b: &str) -> f32 {
    if a == b {
        return 1.;
    }
    if is_number(a) || is_number(b) || a.len().min(b.len()) < 4 {
        return 0.;
    }
    Some(similarity(a, b)).filter(|similarity| *similarity >= 0.75).unwrap_or(0.)
}

/// 1 minus the normalized Levenshtein distance.
fn similarity(a: &str, b: &str) -> f32 {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    let mut a_len = 0;
    for (i, x) in a.chars().enumerate() {
        a_len = i + 1;
        let mut diagonal = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let substitute = diagonal + usize::from(x != *y);
            diagonal = row[j + 1];
            row[j + 1] = substitute.min(diagonal + 1).min(row[j] + 1);
        }
    }
    1. - row[b.len()] as f32 / a_len.max(b.len()).max(1) as f32
}

#[cfg(test)]
mod tests {
    use super::*;

    const PREFIX: usize = 8;
    const MIN: u8 = 50;

    fn score_of(original: &str, candidate: &str) -> f32 {
        score(&Name::parse(original), &Name::parse(candidate), PREFIX).0
    }

    fn suggestions<'a>(original: &str, candidates: &[&'a str], prefix_len: usize) -> Vec<&'a str> {
        let names: Vec<Name> = candidates.iter().map(|name| Name::parse(name)).collect();
        suggest(&Name::parse(original), &names, prefix_len, MIN)
            .iter()
            .map(|found| candidates[found.index])
            .collect()
    }

    #[test]
    fn exact_name() {
        assert_eq!(score_of("photo_001.jpg", "photo_001.jpg"), 100.);
        assert_eq!(score_of("Photo_001.JPG", "photo_001.jpg"), 100.);
    }

    #[test]
    fn edit_suffixes_are_very_strong() {
        for candidate in [
            "photo_001_edited.jpg",
            "photo_001_final.jpg",
            "photo_001_v2.jpg",
            "photo_001_ai.jpg",
            "photo_001_upscaled.jpg",
            "photo_001-final-v3.jpg",
            "photo_001edited2.jpg",
            "photo_001_AI_Generated.jpg",
            "photo_001_original.jpg",
        ] {
            let score = score_of("photo_001.jpg", candidate);
            assert!((90. ..100.).contains(&score), "{candidate}: {score}");
        }
    }

    #[test]
    fn extension_is_ignored() {
        assert_eq!(score_of("photo_001.jpg", "photo_001.png"), 100.);
        assert!(score_of("photo_001.jpg", "photo_001_edited.webp") >= 90.);
    }

    #[test]
    fn numeric_identifiers_decide() {
        assert!(score_of("photo_001.jpg", "photo_1.jpg") >= 90.);
        assert!(score_of("IMG_4821.jpg", "IMG_4821_sunset_style.png") >= 75.);
        assert!(score_of("photo_001.jpg", "ComfyUI_00012_photo_001.png") >= 50.);
        assert!(score_of("photo_001.jpg", "output_001.png") >= 50.);
        for candidate in [
            "photo_002.jpg",
            "photo_010.jpg",
            "photo_002_001.jpg",
            "photo_0011.jpg",
            "photo_edited.jpg",
            "landscape_001.jpg",
        ] {
            let score = score_of("photo_001.jpg", candidate);
            assert!(score < 50., "{candidate}: {score}");
        }
        assert!(score_of("IMG_20240101_120000.jpg", "IMG_20240101_120001_edited.jpg") < 50.);
        assert!(score_of("burst_001_02.jpg", "burst_001_edited.jpg") < 50.);
    }

    #[test]
    fn separators_are_interchangeable() {
        for candidate in [
            "sunset beach 04.jpg",
            "sunset-beach-04.jpg",
            "sunset.beach.04.jpg",
            "sunsetbeach04.jpg",
            "sunset  beach_04 (edited).jpg",
        ] {
            let score = score_of("sunset_beach_04.jpg", candidate);
            assert!(score >= 90., "{candidate}: {score}");
        }
    }

    #[test]
    fn similar_but_unrelated_names_are_rejected() {
        for (original, candidate) in [
            ("photo_001.jpg", "photo_002_edited.jpg"),
            ("red_car_front.jpg", "blue_car_front.jpg"),
            ("cat_20240101.jpg", "dog_20240101.jpg"),
            ("IMG_1234.jpg", "DSC_1234.jpg"),
            ("cat.jpg", "car.jpg"),
        ] {
            let score = score_of(original, candidate);
            assert!(score < 50., "{original} / {candidate}: {score}");
        }
    }

    #[test]
    fn typos_and_word_order_are_tolerated() {
        assert!(score_of("photo_001.jpg", "phto_001.jpg") >= 50.);
        assert!(score_of("beach sunset.jpg", "sunset beach.jpg") >= 75.);
    }

    #[test]
    fn no_match() {
        assert!(suggestions("photo_001.jpg", &[], PREFIX).is_empty());
        assert!(suggestions("photo_001.jpg", &["random_image.jpg", "x.png"], PREFIX).is_empty());
        assert!(suggestions("___.jpg", &["---.jpg", "a.jpg"], PREFIX).is_empty());
    }

    #[test]
    fn suffix_words_alone_are_a_name() {
        let found = suggestions(
            "original.jpg",
            &["edited.jpg", "original_v1.jpg", "original_v2.jpg"],
            PREFIX,
        );
        assert_eq!(found, ["original_v1.jpg", "original_v2.jpg"]);
    }

    #[test]
    fn prefix_length_is_configurable() {
        let family = ["photo_001_ai.jpg", "photo_001_final.jpg"];
        assert_eq!(suggestions("photo_001_original.jpg", &family, 9), family);

        // Only the first 7 characters agree.
        let candidates = ["harbour_dusk.jpg"];
        assert_eq!(suggestions("harbour_morning_fog.jpg", &candidates, 7), candidates);
        assert!(suggestions("harbour_morning_fog.jpg", &candidates, 9).is_empty());
        assert!(suggestions("harbour_morning_fog.jpg", &candidates, 0).is_empty());
    }

    #[test]
    fn prefix_is_only_a_fallback() {
        let candidates = ["portrait_bella.jpg", "portrait_anna_edited.jpg"];
        assert_eq!(suggestions("portrait_anna.jpg", &candidates, 8), ["portrait_anna_edited.jpg"]);
        // A shared prefix never overrules different image numbers.
        assert!(suggestions("photo_001.jpg", &["photo_002.jpg"], 6).is_empty());
    }

    #[test]
    fn candidates_are_ranked() {
        let found = suggestions(
            "photo_001.jpg",
            &[
                "random_image.jpg",
                "photo_001_sunset_style.jpg",
                "photo_002_ai.png",
                "photo_001_edited.jpg",
                "photo_001_v2.jpg",
                "photo_001.png",
            ],
            PREFIX,
        );
        assert_eq!(
            found,
            [
                "photo_001.png",
                "photo_001_edited.jpg",
                "photo_001_v2.jpg",
                "photo_001_sunset_style.jpg",
            ]
        );
    }

    #[test]
    fn non_ascii_names() {
        assert!(score_of("Müller Straße 7.jpg", "müller_straße_7_edited.jpg") >= 90.);
        assert!(score_of("写真001.jpg", "写真001_v2.jpg") >= 90.);
        assert!(score_of("写真001.jpg", "写真002.jpg") < 50.);
    }
}
