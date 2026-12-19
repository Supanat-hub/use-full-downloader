use serde::de::{self, IgnoredAny, SeqAccess, MapAccess, Visitor};
use serde::{Deserialize, Deserializer};
use std::fmt;

fn is_na_sentinel(s: &str) -> bool {
    let lower = s.to_ascii_lowercase();
    matches!(lower.as_str(), "" | "na" | "n/a" | "none" | "null" | "unknown")
}

pub(crate) fn parse_opt_f64_str(s: &str) -> Option<f64> {
    let trimmed = s.trim();
    if is_na_sentinel(trimmed) {
        return None;
    }
    trimmed.parse::<f64>().ok().filter(|v| v.is_finite())
}

pub(crate) fn parse_opt_u64_str(s: &str) -> Option<u64> {
    let trimmed = s.trim();
    if is_na_sentinel(trimmed) {
        return None;
    }
    if let Ok(v) = trimmed.parse::<u64>() {
        return Some(v);
    }
    let f = parse_opt_f64_str(trimmed)?;
    float_to_u64(f)
}

fn float_to_u64(v: f64) -> Option<u64> {
    if !v.is_finite() || v < 0.0 || v > u64::MAX as f64 {
        return None;
    }
    Some(v.round() as u64)
}

fn opt_f64_tolerant<'de, D>(deserializer: D) -> Result<Option<f64>, D::Error>
where
    D: Deserializer<'de>,
{
    struct OptF64Visitor;

    impl<'de> Visitor<'de> for OptF64Visitor {
        type Value = Option<f64>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a float, numeric string, null, or ignored value")
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
            d.deserialize_any(self)
        }

        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(Some(v as f64))
        }

        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(Some(v as f64))
        }

        fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
            Ok(v.is_finite().then_some(v))
        }

        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(parse_opt_f64_str(v))
        }

        fn visit_bool<E: de::Error>(self, _v: bool) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(None)
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(None)
        }
    }

    deserializer.deserialize_any(OptF64Visitor)
}

fn opt_u64_tolerant<'de, D>(deserializer: D) -> Result<Option<u64>, D::Error>
where
    D: Deserializer<'de>,
{
    struct OptU64Visitor;

    impl<'de> Visitor<'de> for OptU64Visitor {
        type Value = Option<u64>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("an integer, float, numeric string, null, or ignored value")
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
            d.deserialize_any(self)
        }

        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(u64::try_from(v).ok())
        }

        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(Some(v))
        }

        fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
            Ok(float_to_u64(v))
        }

        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(parse_opt_u64_str(v))
        }

        fn visit_bool<E: de::Error>(self, _v: bool) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(None)
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(None)
        }
    }

    deserializer.deserialize_any(OptU64Visitor)
}

fn opt_u32_tolerant<'de, D>(deserializer: D) -> Result<Option<u32>, D::Error>
where
    D: Deserializer<'de>,
{
    Ok(opt_u64_tolerant(deserializer)?.and_then(|v| u32::try_from(v).ok()))
}

fn opt_string_tolerant<'de, D>(deserializer: D) -> Result<Option<String>, D::Error>
where
    D: Deserializer<'de>,
{
    struct OptStringVisitor;

    impl<'de> Visitor<'de> for OptStringVisitor {
        type Value = Option<String>;

        fn expecting(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
            f.write_str("a string, scalar, null, or ignored value")
        }

        fn visit_none<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_unit<E: de::Error>(self) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_some<D: Deserializer<'de>>(self, d: D) -> Result<Self::Value, D::Error> {
            d.deserialize_any(self)
        }

        fn visit_str<E: de::Error>(self, v: &str) -> Result<Self::Value, E> {
            Ok(Some(v.to_string()))
        }

        fn visit_string<E: de::Error>(self, v: String) -> Result<Self::Value, E> {
            Ok(Some(v))
        }

        fn visit_i64<E: de::Error>(self, v: i64) -> Result<Self::Value, E> {
            Ok(Some(v.to_string()))
        }

        fn visit_u64<E: de::Error>(self, v: u64) -> Result<Self::Value, E> {
            Ok(Some(v.to_string()))
        }

        fn visit_f64<E: de::Error>(self, v: f64) -> Result<Self::Value, E> {
            Ok(v.is_finite().then(|| v.to_string()))
        }

        fn visit_bool<E: de::Error>(self, _v: bool) -> Result<Self::Value, E> {
            Ok(None)
        }

        fn visit_seq<A: SeqAccess<'de>>(self, mut seq: A) -> Result<Self::Value, A::Error> {
            while seq.next_element::<IgnoredAny>()?.is_some() {}
            Ok(None)
        }

        fn visit_map<A: MapAccess<'de>>(self, mut map: A) -> Result<Self::Value, A::Error> {
            while map.next_entry::<IgnoredAny, IgnoredAny>()?.is_some() {}
            Ok(None)
        }
    }

    deserializer.deserialize_any(OptStringVisitor)
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct RawThumbnail {
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub url: Option<String>,
    #[serde(deserialize_with = "opt_u32_tolerant")]
    pub width: Option<u32>,
    #[serde(deserialize_with = "opt_u32_tolerant")]
    pub height: Option<u32>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct RawFormat {
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub format_id: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub ext: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub format_note: Option<String>,
    #[serde(deserialize_with = "opt_u32_tolerant")]
    pub height: Option<u32>,
    #[serde(deserialize_with = "opt_u32_tolerant")]
    pub width: Option<u32>,
    #[serde(deserialize_with = "opt_f64_tolerant")]
    pub fps: Option<f64>,
    #[serde(deserialize_with = "opt_u64_tolerant")]
    pub filesize: Option<u64>,
    #[serde(deserialize_with = "opt_u64_tolerant")]
    pub filesize_approx: Option<u64>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub vcodec: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub acodec: Option<String>,
    #[serde(deserialize_with = "opt_f64_tolerant")]
    pub tbr: Option<f64>,
    #[serde(deserialize_with = "opt_f64_tolerant")]
    pub abr: Option<f64>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct RawPlaylistEntry {
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub id: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub title: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub url: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub webpage_url: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub uploader: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub channel: Option<String>,
    #[serde(deserialize_with = "opt_u64_tolerant")]
    pub duration: Option<u64>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub thumbnail: Option<String>,
    pub thumbnails: Option<Vec<RawThumbnail>>,
}

#[derive(Deserialize, Debug, Default)]
#[serde(default)]
pub struct RawMediaInfo {
    #[serde(rename = "_type", deserialize_with = "opt_string_tolerant")]
    pub entry_type: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub id: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub title: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub uploader: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub channel: Option<String>,
    #[serde(deserialize_with = "opt_u64_tolerant")]
    pub duration: Option<u64>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub thumbnail: Option<String>,
    pub thumbnails: Option<Vec<RawThumbnail>>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub extractor: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub extractor_key: Option<String>,
    #[serde(deserialize_with = "opt_string_tolerant")]
    pub webpage_url: Option<String>,
    #[serde(deserialize_with = "opt_u32_tolerant")]
    pub playlist_count: Option<u32>,
    pub formats: Option<Vec<RawFormat>>,
    pub entries: Option<Vec<Option<RawPlaylistEntry>>>,
}
