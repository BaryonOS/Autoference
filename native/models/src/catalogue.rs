//! Bounded public catalogue request policy and untrusted metadata projection.
//! No network, runtime, installation, or recommendation authority is provided.

use serde_json::Value;
use std::collections::BTreeSet;

pub const MAX_CATALOGUE_BYTES: usize = 256 * 1024;
pub const MAX_CATALOGUE_MODELS: usize = 32;
pub const OLLAMA_PUBLIC_LIBRARY: &str = "https://ollama.com/library";

// Fixed, non-personalized request. Neither saved requirements nor local
// inventory, hardware, prompts, device identifiers, or arbitrary search text
// are accepted by this boundary. Do not follow pagination or redirects.
macro_rules! hub_url {
    ($scope:literal) => {
        concat!("https://huggingface.co/api/models?filter=gguf&limit=32", $scope,
            "&expand=sha&expand=pipeline_tag&expand=gated&expand=private&expand=disabled&expand=cardData&expand=usedStorage")
    };
}
const HUB_URL: &str = hub_url!("");

/// A closed, explicitly previewed catalogue page, never derived from saved
/// preferences, hardware, local inventory or free-form user input.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogueScope {
    General,
    TextGeneration,
    VisionGeneration,
    SpeechRecognition,
    SpeechSynthesis,
}

impl CatalogueScope {
    fn url(self) -> &'static str {
        match self {
            Self::General => HUB_URL,
            Self::TextGeneration => hub_url!("&pipeline_tag=text-generation"),
            Self::VisionGeneration => hub_url!("&pipeline_tag=image-text-to-text"),
            Self::SpeechRecognition => hub_url!("&pipeline_tag=automatic-speech-recognition"),
            Self::SpeechSynthesis => hub_url!("&pipeline_tag=text-to-speech"),
        }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct CataloguePreview {
    pub method: &'static str,
    pub url: &'static str,
    pub accept: &'static str,
    pub max_response_bytes: usize,
    pub max_models: usize,
}

pub fn preview_public_hub() -> CataloguePreview {
    preview_public_hub_scope(CatalogueScope::General)
}

pub fn preview_public_hub_scope(scope: CatalogueScope) -> CataloguePreview {
    CataloguePreview {
        method: "GET",
        url: scope.url(),
        accept: "application/json",
        max_response_bytes: MAX_CATALOGUE_BYTES,
        max_models: MAX_CATALOGUE_MODELS,
    }
}

/// A non-cloneable, in-memory authorization marker for one fixed request.
/// The future native caller must obtain a fresh affirmative user decision
/// after displaying the preview, not synthesize approval from preferences.
#[derive(Debug)]
pub struct AuthorizedHubRequest {
    scope: CatalogueScope,
}

pub fn authorize_public_hub(affirmative: bool) -> Option<AuthorizedHubRequest> {
    authorize_public_hub_scope(CatalogueScope::General, affirmative)
}

/// The native caller previews exactly the selected fixed page and obtains a
/// fresh affirmative decision. No automatic task-derived network request.
pub fn authorize_public_hub_scope(scope: CatalogueScope, affirmative: bool) -> Option<AuthorizedHubRequest> {
    affirmative.then_some(AuthorizedHubRequest { scope })
}

impl AuthorizedHubRequest {
    /// Consume the marker before the transport performs at most one request.
    /// This plan is not a network security boundary by itself.
    pub fn into_plan(self) -> CataloguePreview {
        preview_public_hub_scope(self.scope)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum GatingHint {
    Ungated,
    Gated,
    Automatic,
    Manual,
    Unknown,
}

/// Catalogue-reported metadata only. A Git revision hint is not a content
/// digest, licence check, authenticity proof, compatibility or admission.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HubCatalogueHint {
    pub id: String,
    pub revision_reported: Option<String>,
    pub task_reported: Option<String>,
    pub gating_reported: GatingHint,
    /// Card declarations, not demonstrated language capability or license rights.
    pub languages_reported: Option<Vec<String>>,
    pub license_reported: Option<String>,
    /// Entire repository bytes, never a selected model's artifact or memory size.
    pub repository_bytes_reported: Option<u64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HubCataloguePage {
    pub hints: Vec<HubCatalogueHint>,
    pub omitted_rows: usize,
    /// A bounded page is never an exhaustive search, even if it is short.
    pub exhaustive: bool,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum CatalogueError {
    ResponseTooLarge,
    InvalidJson,
    InvalidShape,
    TooManyRows,
    DuplicateId,
}

fn valid_segment(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 96
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.as_bytes()[s.len() - 1].is_ascii_alphanumeric()
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.'))
        && !s.contains("..")
        && !s.contains("--")
}

pub(crate) fn valid_public_id(id: &str) -> bool {
    id.split_once('/')
        .is_some_and(|(namespace, name)| valid_segment(namespace) && valid_segment(name))
}

pub(crate) fn valid_revision(s: &str) -> bool {
    s.len() == 40 && s.bytes().all(|b| b.is_ascii_digit() || (b'a'..=b'f').contains(&b))
}

pub(crate) fn valid_task(s: &str) -> bool {
    !s.is_empty() && s.len() <= 64 && s.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
}

pub(crate) fn metadata_token(text: &str, max: usize) -> Option<String> {
    (!text.is_empty() && text.len() <= max && text.as_bytes()[0].is_ascii_alphanumeric()
        && text.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_' | b'.' | b'+')))
        .then(|| text.to_ascii_lowercase())
}

/// Validate again at native projection boundaries. Public hint structures
/// can be assembled without the JSON parser; do not clone oversized fields.
pub(crate) fn normalize_languages<'a>(items: impl ExactSizeIterator<Item = Option<&'a str>>) -> Option<Vec<String>> {
    if items.len() == 0 || items.len() > 32 { return None; }
    let mut languages = BTreeSet::new();
    for item in items {
        let s = item?;
        if s.is_empty() || s.len() > 24 || !s.as_bytes()[0].is_ascii_alphabetic()
            || !s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
            || !s.split('-').all(|part| !part.is_empty()) {
            return None;
        }
        languages.insert(s.to_ascii_lowercase());
    }
    Some(languages.into_iter().collect())
}

pub(crate) fn bounded_repository_bytes(bytes: u64) -> bool {
    bytes > 0 && bytes <= 9_007_199_254_740_991
}

fn card_languages(value: &Value) -> Option<Vec<String>> {
    if let Some(items) = value.as_array() {
        normalize_languages(items.iter().map(Value::as_str))
    } else {
        normalize_languages(std::iter::once(value.as_str()))
    }
}

fn project_row(row: &Value) -> Option<HubCatalogueHint> {
    // Missing public/active flags are not evidence of public/active status.
    if row["private"].as_bool() != Some(false) || row["disabled"].as_bool() != Some(false) {
        return None;
    }
    let id = row["id"].as_str()?.to_owned();
    if !valid_public_id(&id) {
        return None;
    }
    let revision_reported = row["sha"]
        .as_str()
        .filter(|s| valid_revision(s))
        .map(str::to_owned);
    let task_reported = row["pipeline_tag"]
        .as_str()
        .filter(|s| valid_task(s))
        .map(str::to_owned);
    let gating_reported = match &row["gated"] {
        Value::Bool(false) => GatingHint::Ungated,
        Value::Bool(true) => GatingHint::Gated,
        Value::String(s) if s == "auto" => GatingHint::Automatic,
        Value::String(s) if s == "manual" => GatingHint::Manual,
        _ => GatingHint::Unknown,
    };
    Some(HubCatalogueHint {
        id, revision_reported, task_reported, gating_reported,
        languages_reported: card_languages(&row["cardData"]["language"]),
        license_reported: row["cardData"]["license"].as_str().and_then(|s| metadata_token(s, 64)),
        repository_bytes_reported: row["usedStorage"].as_u64().filter(|n| bounded_repository_bytes(*n)),
    })
}

/// Parse only a bounded response body, independently of any transport.
/// Malformed rows are omitted; duplicate valid IDs reject the whole page
/// rather than choosing an ambiguous first or last result. Raw URLs, card
/// text, files, user fields and popularity metrics are never retained.
pub fn parse_public_hub_page(body: &[u8]) -> Result<HubCataloguePage, CatalogueError> {
    if body.len() > MAX_CATALOGUE_BYTES {
        return Err(CatalogueError::ResponseTooLarge);
    }
    let value: Value = serde_json::from_slice(body).map_err(|_| CatalogueError::InvalidJson)?;
    let rows = value.as_array().ok_or(CatalogueError::InvalidShape)?;
    if rows.len() > MAX_CATALOGUE_MODELS {
        return Err(CatalogueError::TooManyRows);
    }
    let mut hints = Vec::new();
    let mut seen = BTreeSet::new();
    let mut omitted_rows = 0;
    for row in rows {
        if let Some(hint) = project_row(row) {
            if !seen.insert(hint.id.to_ascii_lowercase()) {
                return Err(CatalogueError::DuplicateId);
            }
            hints.push(hint);
        } else {
            omitted_rows += 1;
        }
    }
    Ok(HubCataloguePage { hints, omitted_rows, exhaustive: false })
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn parse(value: Value) -> Result<HubCataloguePage, CatalogueError> {
        parse_public_hub_page(&serde_json::to_vec(&value).unwrap())
    }

    fn row(id: &str) -> Value {
        json!({"id": id, "private": false, "disabled": false})
    }

    #[test]
    fn fixed_preview_requires_fresh_affirmation() {
        assert!(authorize_public_hub(false).is_none());
        let plan = authorize_public_hub(true).unwrap().into_plan();
        assert_eq!(plan, preview_public_hub());
        assert_eq!(plan.method, "GET");
        assert_eq!(plan.url, HUB_URL);
        assert!(plan.url.starts_with("https://huggingface.co/api/models?"));
        assert_eq!(plan.max_models, 32);
        assert_eq!(OLLAMA_PUBLIC_LIBRARY, "https://ollama.com/library");
    }

    #[test]
    fn explicit_scope_is_bound_to_single_use_preview() {
        let scopes = [CatalogueScope::General, CatalogueScope::TextGeneration,
            CatalogueScope::VisionGeneration, CatalogueScope::SpeechRecognition, CatalogueScope::SpeechSynthesis];
        let mut urls = BTreeSet::new();
        for scope in scopes {
            assert!(authorize_public_hub_scope(scope, false).is_none());
            let preview = preview_public_hub_scope(scope);
            assert_eq!(authorize_public_hub_scope(scope, true).unwrap().into_plan(), preview);
            assert!(preview.url.starts_with("https://huggingface.co/api/models?filter=gguf&limit=32"));
            assert!(preview.url.contains("expand=cardData"));
            assert_eq!(preview.max_response_bytes, MAX_CATALOGUE_BYTES);
            assert!(urls.insert(preview.url));
        }
    }

    #[test]
    fn normalizes_only_bounded_card_fields_and_repository_storage() {
        let page = parse(json!([
            {"id":"example/model","private":false,"disabled":false,"usedStorage":1234,
             "cardData":{"language":["NL","en","nl"],"license":"Apache-2.0",
             "license_link":"https://untrusted.invalid","description":"not retained"}},
            {"id":"example/invalid","private":false,"disabled":false,"usedStorage":-1,
             "cardData":{"language":["en",{}],"license":"https://untrusted.invalid"}}
        ])).unwrap();
        let hint = &page.hints[0];
        assert_eq!(hint.languages_reported, Some(vec!["en".into(),"nl".into()]));
        assert_eq!(hint.license_reported.as_deref(), Some("apache-2.0"));
        assert_eq!(hint.repository_bytes_reported, Some(1234));
        assert_eq!(page.hints[1].languages_reported, None);
        assert_eq!(page.hints[1].license_reported, None);
        assert_eq!(page.hints[1].repository_bytes_reported, None);
        assert!(!format!("{page:?}").contains("untrusted.invalid"));
        assert!(!format!("{page:?}").contains("not retained"));
    }

    #[test]
    fn bounds_and_shape_are_fail_closed() {
        assert_eq!(parse_public_hub_page(&vec![b' '; MAX_CATALOGUE_BYTES + 1]), Err(CatalogueError::ResponseTooLarge));
        assert_eq!(parse_public_hub_page(b"not JSON"), Err(CatalogueError::InvalidJson));
        assert_eq!(parse(json!({"models": []})), Err(CatalogueError::InvalidShape));
        assert_eq!(parse(Value::Array(vec![Value::Null; MAX_CATALOGUE_MODELS + 1])), Err(CatalogueError::TooManyRows));
        let empty = parse(json!([])).unwrap();
        assert!(empty.hints.is_empty());
        assert!(!empty.exhaustive);
    }

    #[test]
    fn projects_only_public_active_rows_and_omits_raw_metadata() {
        let page = parse(json!([
            {"id":"example/model", "sha":"a".repeat(40), "pipeline_tag":"text-generation", "gated":"manual",
             "private":false,"disabled":false,"url":"https://untrusted.invalid", "description":"fixture-secret",
             "downloads":999999,"siblings":[{"rfilename":"remote.py"}]},
            {"id":"example/private","private":true,"disabled":false},
            {"id":"example/disabled","private":false,"disabled":true},
            {"id":"example/unknown"}
        ])).unwrap();
        assert_eq!(page.omitted_rows, 3);
        assert_eq!(page.hints.len(), 1);
        assert_eq!(page.hints[0].revision_reported.as_deref(), Some("a".repeat(40).as_str()));
        assert_eq!(page.hints[0].task_reported.as_deref(), Some("text-generation"));
        assert_eq!(page.hints[0].gating_reported, GatingHint::Manual);
        let debug = format!("{page:?}");
        for raw in ["untrusted.invalid", "fixture-secret", "remote.py", "999999"] {
            assert!(!debug.contains(raw));
        }
    }

    #[test]
    fn malformed_ids_and_unverified_optional_fields() {
        let page = parse(json!([
            row("../model"), row("org/a/b"), row("org/a?x"), row("org/a%2Fb"),
            row("org/a..b"), row("org/a--b"), row("org/.hidden"),
            {"id":"org/valid","private":false,"disabled":false,"sha":"bad",
             "pipeline_tag":"not a task","gated":"unrecognized"}
        ])).unwrap();
        assert_eq!(page.omitted_rows, 7);
        let hint = &page.hints[0];
        assert_eq!(hint.revision_reported, None);
        assert_eq!(hint.task_reported, None);
        assert_eq!(hint.gating_reported, GatingHint::Unknown);
    }

    #[test]
    fn ambiguous_duplicate_ids_are_rejected() {
        assert_eq!(parse(json!([row("org/model"), row("Org/Model")])), Err(CatalogueError::DuplicateId));
    }
}
