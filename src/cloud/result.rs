//! What a provider's answer becomes inside Hexternal.
//!
//! Providers disagree on units and on how much timing they return. Adapters
//! normalize into milliseconds here, and the language code into the short
//! lowercase form Hex's cleanup and History already use (`en`, `fr`, …).

use crate::transcription::transcript::{Heard, Transcript, TranscriptSegment};

/// One provider transcript, normalized. `segments` and `words` stay empty
/// when the provider did not return native timings; nothing is estimated.
#[derive(Clone, Debug, Default)]
pub(crate) struct CloudResult {
    pub text: String,
    pub language: Option<String>,
    pub segments: Vec<TranscriptSegment>,
    pub words: Vec<TranscriptSegment>,
}

impl CloudResult {
    /// The dictation view: text and detected language.
    pub(crate) fn heard(self) -> Heard {
        Heard {
            text: self.text,
            language: normalize_language(self.language.as_deref()),
            ocr_prompt: None,
        }
    }

    /// The file/API view: text and whatever native timings the provider gave.
    pub(crate) fn transcript(self) -> Transcript {
        Transcript {
            text: self.text,
            segments: self.segments,
            words: self.words,
        }
    }

    /// Whether the answer carries native timings at the requested level.
    pub(crate) fn has_timings_for(
        &self,
        level: crate::transcription::transcript::TimestampLevel,
    ) -> bool {
        use crate::transcription::transcript::TimestampLevel;
        match level {
            TimestampLevel::None => true,
            TimestampLevel::Segment => !self.segments.is_empty(),
            TimestampLevel::Word => !self.words.is_empty(),
        }
    }
}

/// Seconds from the provider as whole milliseconds, never negative.
pub(crate) fn seconds_to_ms(seconds: f64) -> i64 {
    if !seconds.is_finite() || seconds <= 0.0 {
        return 0;
    }
    (seconds * 1000.0).round() as i64
}

/// Milliseconds from a provider that reports them directly, never negative.
pub(crate) fn ms_to_ms(ms: f64) -> i64 {
    if !ms.is_finite() || ms <= 0.0 {
        return 0;
    }
    ms.round() as i64
}

/// A Gemini duration string such as `"0.100s"` or `"1m2.5s"` in
/// milliseconds. The API documents the `"0.100s"` form; the general parser
/// also accepts a bare number and minute/second forms so a schema change
/// doesn't silently zero every timestamp.
pub(crate) fn duration_to_ms(text: &str) -> i64 {
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return 0;
    }
    if let Ok(seconds) = trimmed.parse::<f64>() {
        return seconds_to_ms(seconds);
    }
    let mut total_ms = 0_i64;
    let mut number = String::new();
    let mut unit = String::new();
    let push = |number: &mut String, unit: &mut String, total: &mut i64| {
        if let Ok(value) = number.parse::<f64>() {
            let factor = match unit.as_str() {
                "ms" => 1.0,
                "s" | "" => 1000.0,
                "m" => 60_000.0,
                "h" => 3_600_000.0,
                _ => 0.0,
            };
            if factor > 0.0 && value.is_finite() {
                *total += (value * factor).round() as i64;
            }
        }
        number.clear();
        unit.clear();
    };
    for character in trimmed.chars() {
        if character.is_ascii_digit() || character == '.' {
            if !unit.is_empty() {
                push(&mut number, &mut unit, &mut total_ms);
            }
            number.push(character);
        } else if character.is_ascii_alphabetic() {
            unit.push(character.to_ascii_lowercase());
        } else if character.is_whitespace() {
            push(&mut number, &mut unit, &mut total_ms);
        } else {
            // An unexpected separator: stop rather than misread.
            push(&mut number, &mut unit, &mut total_ms);
            break;
        }
    }
    push(&mut number, &mut unit, &mut total_ms);
    total_ms.max(0)
}

/// A provider's language code in Hex's short form: `en-US` → `en`,
/// `eng` → `en`, `fr-FR` → `fr`. Unknown codes are kept lowercase so a
/// provider can still report a language Hex doesn't list.
pub(crate) fn normalize_language(raw: Option<&str>) -> Option<String> {
    let raw = raw?.trim().to_ascii_lowercase().replace('_', "-");
    if raw.is_empty() {
        return None;
    }
    let primary = raw.split('-').next().unwrap_or(&raw);
    let mapped = match primary {
        "eng" => "en",
        "fra" | "fre" => "fr",
        "deu" | "ger" => "de",
        "spa" => "es",
        "ita" => "it",
        "por" => "pt",
        "nld" | "dut" => "nl",
        "pol" => "pl",
        "rus" => "ru",
        "ukr" => "uk",
        "ara" => "ar",
        "hin" => "hi",
        "jpn" => "ja",
        "kor" => "ko",
        "zho" | "chi" | "cmn" => "zh",
        "yue" => "yue",
        "tur" => "tr",
        "swe" => "sv",
        "dan" => "da",
        "nor" | "nob" => "no",
        "nb" => "no",
        "fin" => "fi",
        "ces" | "cze" => "cs",
        "ell" | "gre" => "el",
        "ron" | "rum" => "ro",
        "hun" => "hu",
        "ind" => "id",
        "msa" | "may" => "ms",
        "tha" => "th",
        "fas" | "per" => "fa",
        "heb" => "he",
        "vie" => "vi",
        "bul" => "bg",
        "hrv" => "hr",
        "est" => "et",
        "lav" => "lv",
        "lit" => "lt",
        "mlt" => "mt",
        "slk" | "slo" => "sk",
        "slv" => "sl",
        "mkd" => "mk",
        "fil" | "tgl" => "fil",
        "tl" => "fil",
        "khm" => "km",
        "aze" => "az",
        "cat" => "ca",
        "ben" => "bn",
        "tam" => "ta",
        "urd" => "ur",
        "kan" => "kn",
        "tel" => "te",
        "mar" => "mr",
        "guj" => "gu",
        "pan" => "pa",
        "mal" => "ml",
        "sin" => "si",
        "nep" => "ne",
        "swa" => "sw",
        "amh" => "am",
        "hau" => "ha",
        "yor" => "yo",
        "zul" => "zu",
        "xho" => "xh",
        "afr" => "af",
        "sqi" | "alb" => "sq",
        "bos" => "bs",
        "srp" => "sr",
        "kat" | "geo" => "ka",
        "hye" | "arm" => "hy",
        "kaz" => "kk",
        "uzb" => "uz",
        "mon" => "mn",
        _ => primary,
    };
    Some(mapped.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seconds_and_milliseconds_convert() {
        assert_eq!(seconds_to_ms(0.0), 0);
        assert_eq!(seconds_to_ms(1.2345), 1235);
        assert_eq!(seconds_to_ms(-1.0), 0);
        assert_eq!(seconds_to_ms(f64::NAN), 0);
        assert_eq!(ms_to_ms(1234.6), 1235);
        assert_eq!(ms_to_ms(-5.0), 0);
    }

    #[test]
    fn gemini_duration_strings_parse() {
        assert_eq!(duration_to_ms("0.100s"), 100);
        assert_eq!(duration_to_ms("1.5s"), 1500);
        assert_eq!(duration_to_ms("250ms"), 250);
        assert_eq!(duration_to_ms("1m2.5s"), 62_500);
        assert_eq!(duration_to_ms("2m"), 120_000);
        assert_eq!(duration_to_ms("1.25"), 1250);
        assert_eq!(duration_to_ms(""), 0);
        assert_eq!(duration_to_ms("bogus"), 0);
    }

    #[test]
    fn languages_normalize_to_hex_codes() {
        assert_eq!(normalize_language(Some("en")), Some("en".into()));
        assert_eq!(normalize_language(Some("en-US")), Some("en".into()));
        assert_eq!(normalize_language(Some("ENG")), Some("en".into()));
        assert_eq!(normalize_language(Some("fr-FR")), Some("fr".into()));
        assert_eq!(normalize_language(Some("zho")), Some("zh".into()));
        assert_eq!(normalize_language(Some("yue")), Some("yue".into()));
        assert_eq!(normalize_language(Some("xx")), Some("xx".into()));
        assert_eq!(normalize_language(Some("  ")), None);
        assert_eq!(normalize_language(None), None);
    }
}
