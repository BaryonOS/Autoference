//! Cold-start metadata hypotheses, never independently qualified advice.
//! No request, download, runtime or installation authority.
use crate::{Inventory, ModelHint, MAX_MODELS};
use crate::catalogue::{bounded_repository_bytes, metadata_token, normalize_languages,
    valid_public_id, valid_revision, valid_task, GatingHint, HubCatalogueHint, HubCataloguePage, MAX_CATALOGUE_MODELS};
use crate::model_staging::PinnedModelManifest;
use serde_json::{json, Value};
use std::collections::BTreeSet;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ReportedFit { Match, Unknown, Mismatch }

impl ReportedFit {
    fn id(self) -> &'static str {
        match self { Self::Match => "reported_match", Self::Unknown => "unknown", Self::Mismatch => "reported_mismatch" }
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Hypothesis { Plausible, NeedsEvidence, ReportedIncompatible }

impl Hypothesis {
    fn id(self) -> &'static str {
        match self {
            Self::Plausible => "plausible",
            Self::NeedsEvidence => "needs_evidence",
            Self::ReportedIncompatible => "reported_incompatible",
        }
    }
}

/// The local app adapter passes its already validated closed requirements
/// fields, not free-form prompts. Storage is an explicitly normalized byte
/// limit (not a UI label); minimum context is a separately declared need.
#[derive(Clone, Copy, Debug)]
pub struct Needs<'a> {
    pub task: &'a str,
    pub language: &'a str,
    pub modality: &'a str,
    pub additional_storage_bytes: Option<u64>,
    pub minimum_context_tokens: Option<u64>,
}

impl Needs<'_> {
    fn valid(self) -> bool {
        matches!(self.task, "general" | "writing" | "coding" | "study" | "analysis")
            && matches!(self.language, "en" | "nl" | "multilingual")
            && matches!(self.modality, "text" | "vision" | "voice")
            && self.minimum_context_tokens.is_none_or(|n| n > 0 && n <= u32::MAX as u64)
    }
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
    pub source: &'static str,
    pub name: String,
    pub revision_reported: bool,
    pub access_reported: &'static str,
    pub task_reported: Option<String>,
    pub languages_reported: Option<Vec<String>>,
    pub license_reported: Option<String>,
    pub format_reported: Option<String>,
    pub quantization_reported: Option<String>,
    pub local_bytes_reported: Option<u64>,
    pub repository_bytes_reported: Option<u64>,
    pub selected_artifact_bytes_expected: Option<u64>,
    pub context_tokens_reported: Option<u64>,
    pub task_fit: ReportedFit,
    pub language_fit: ReportedFit,
    pub modality_fit: ReportedFit,
    pub storage_fit: ReportedFit,
    pub context_fit: ReportedFit,
    pub hypothesis: Hypothesis,
}

impl Entry {
    fn new(source: &'static str, name: String) -> Self {
        Self {
            source, name, revision_reported: false, access_reported: "unknown",
            task_reported: None, languages_reported: None, license_reported: None,
            format_reported: None, quantization_reported: None, local_bytes_reported: None,
            repository_bytes_reported: None, selected_artifact_bytes_expected: None,
            context_tokens_reported: None, task_fit: ReportedFit::Unknown,
            language_fit: ReportedFit::Unknown, modality_fit: ReportedFit::Unknown,
            storage_fit: ReportedFit::Unknown, context_fit: ReportedFit::Unknown,
            hypothesis: Hypothesis::NeedsEvidence,
        }
    }

    fn finish(&mut self, needs: Needs<'_>) {
        use ReportedFit::*;
        if let Some(languages) = &self.languages_reported {
            let matches = if needs.language == "multilingual" {
                languages.iter().any(|s| s == "multilingual")
                    || languages.iter().filter_map(|s| s.split('-').next())
                        .filter(|s| *s != "multilingual").collect::<BTreeSet<_>>().len() > 1
            } else {
                languages.iter().any(|s| s.split('-').next() == Some(needs.language))
            };
            // A model card may omit supported languages. Absence is not a
            // reliable negative claim about actual model capability.
            if matches { self.language_fit = Match; }
        }
        if let (Some(reported), Some(minimum)) = (self.context_tokens_reported, needs.minimum_context_tokens) {
            self.context_fit = if reported >= minimum { Match } else { Mismatch };
        }
        if let (Some(expected), Some(budget)) = (self.selected_artifact_bytes_expected, needs.additional_storage_bytes) {
            self.storage_fit = if expected <= budget { Match } else { Mismatch };
        }
        let fits = [self.task_fit, self.language_fit, self.modality_fit, self.storage_fit, self.context_fit];
        self.hypothesis = if fits.contains(&Mismatch) {
            Hypothesis::ReportedIncompatible
        } else if self.modality_fit == Match {
            Hypothesis::Plausible
        } else {
            Hypothesis::NeedsEvidence
        };
    }

    pub fn to_json(&self) -> Value {
        json!({
            "source": self.source, "name": self.name, "revision_reported": self.revision_reported,
            "access_reported": self.access_reported, "task_reported": self.task_reported,
            "languages_reported": self.languages_reported, "license_reported": self.license_reported,
            "format_reported": self.format_reported, "quantization_reported": self.quantization_reported,
            "local_bytes_reported": self.local_bytes_reported, "repository_bytes_reported": self.repository_bytes_reported,
            "selected_artifact_bytes_expected": self.selected_artifact_bytes_expected,
            "context_tokens_reported": self.context_tokens_reported,
            "task_fit": self.task_fit.id(), "language_fit": self.language_fit.id(),
            "modality_fit": self.modality_fit.id(), "storage_fit": self.storage_fit.id(),
            "context_fit": self.context_fit.id(), "hypothesis": self.hypothesis.id(),
            "compatibility": "not_verified", "download_authorized": false,
            "execution_authorized": false, "license_verified": false
        })
    }
}

fn bounded_label(value: &str) -> bool {
    !value.is_empty() && value.chars().count() <= 256 && !value.chars().any(char::is_control)
}
fn representation(value: Option<&str>, uppercase: bool) -> Option<String> {
    let value = value?;
    if value.is_empty() || value.len() > 64
        || !value.bytes().all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-' | b'.')) {
        return None;
    }
    Some(if uppercase { value.to_ascii_uppercase() } else { value.to_ascii_lowercase() })
}

fn local(model: &ModelHint, needs: Needs<'_>) -> Entry {
    use ReportedFit::*;
    let mut e = Entry::new(model.provider.id(), model.name.clone());
    e.access_reported = "local_provider_metadata";
    e.revision_reported = model.provider == crate::Provider::Ollama
        && model.revision.as_deref().is_some_and(|s| crate::model_staging::lower_hex(s, 64));
    e.task_reported = match model.kind {
        "llm" | "embedding" | "decision" => Some(model.kind.to_owned()),
        _ => None,
    };
    e.format_reported = representation(model.format.as_deref(), false);
    e.quantization_reported = representation(model.quantization.as_deref(), true);
    e.local_bytes_reported = model.size_bytes.filter(|n| *n > 0 && *n <= 9_007_199_254_740_991);
    e.context_tokens_reported = model.max_context_tokens.filter(|n| *n > 0 && *n <= u32::MAX as u64);
    if matches!(model.kind, "embedding" | "decision") {
        e.task_fit = Mismatch;
        e.modality_fit = Mismatch;
    } else {
        if model.kind == "llm" && needs.task == "general" { e.task_fit = Match; }
        e.modality_fit = match (needs.modality, model.kind, model.vision_reported) {
            ("text", "llm", _) => Match,
            ("vision", "llm", Some(true)) => Match,
            ("vision", "llm", Some(false)) => Mismatch,
            _ => Unknown,
        };
    }
    e.finish(needs);
    e
}

fn public(hint: &HubCatalogueHint, manifests: &[PinnedModelManifest], needs: Needs<'_>) -> Entry {
    use ReportedFit::*;
    let mut e = Entry::new("hugging_face", hint.id.clone());
    e.access_reported = match hint.gating_reported {
        GatingHint::Ungated => "public_ungated_reported",
        GatingHint::Gated | GatingHint::Automatic | GatingHint::Manual => "gated_reported",
        GatingHint::Unknown => "unknown",
    };
    let revision = hint.revision_reported.as_deref().filter(|s| valid_revision(s));
    let task = hint.task_reported.as_deref().filter(|s| valid_task(s));
    e.revision_reported = revision.is_some();
    e.task_reported = task.map(str::to_owned);
    e.languages_reported = hint.languages_reported.as_deref()
        .and_then(|items| normalize_languages(items.iter().map(|s| Some(s.as_str()))));
    e.license_reported = hint.license_reported.as_deref().and_then(|s| metadata_token(s, 64));
    e.repository_bytes_reported = hint.repository_bytes_reported.filter(|n| bounded_repository_bytes(*n));
    match task {
        Some("text-generation" | "text2text-generation" | "image-text-to-text" | "audio-text-to-text") => {
            if needs.task == "general" { e.task_fit = Match; }
            e.modality_fit = match (needs.modality, task) {
                ("text", Some("text-generation" | "text2text-generation" | "image-text-to-text")) => Match,
                ("vision", Some("image-text-to-text")) => Match,
                ("voice", Some("audio-text-to-text")) => Match,
                _ => Unknown,
            };
        }
        // Separate speech recognition/synthesis is not a complete voice
        // assistant. Do not equate embeddings/classification with generation.
        Some("feature-extraction" | "sentence-similarity" | "text-classification" |
             "automatic-speech-recognition" | "text-to-speech") => {
            e.task_fit = Mismatch;
            e.modality_fit = Mismatch;
        }
        _ => {}
    }
    // A public repo's aggregate storage, card, or name is not a particular
    // variant. Only one exact revision-bound manifest supplies expected bytes.
    let mut matches = manifests.iter().filter(|manifest| {
        manifest.repository() == hint.id && Some(manifest.revision()) == revision
    });
    if let Some(manifest) = matches.next() {
        if matches.next().is_none() {
            e.format_reported = Some("gguf".to_owned());
            e.selected_artifact_bytes_expected = Some(manifest.total_bytes());
        }
    }
    e.finish(needs);
    e
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ShortlistError { InvalidNeeds, InputLimit, InvalidIdentity, DuplicateIdentity }

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Shortlist {
    pub entries: Vec<Entry>,
    pub reason: &'static str,
}

impl Shortlist {
    pub fn to_json(&self) -> Value {
        json!({"entries":self.entries.iter().map(Entry::to_json).collect::<Vec<_>>(),
            "reason":self.reason,"selected":null,"qualified_recommendation":false,
            "catalogue_exhaustive":false,"download_authorized":false,"execution_authorized":false})
    }
}

/// Combine bounded local-provider hints and at most one explicitly acquired
/// public page. No similarity deduplication, name-based ranking or metrics;
/// no candidate is selected. The qualified advisor remains independent.
pub fn shortlist(
    needs: Needs<'_>, inventories: &[Inventory], page: Option<&HubCataloguePage>,
    selected_manifests: &[PinnedModelManifest],
) -> Result<Shortlist, ShortlistError> {
    if !needs.valid() { return Err(ShortlistError::InvalidNeeds); }
    if inventories.len() > 3 || inventories.iter().any(|i| i.models.len() > MAX_MODELS)
        || page.is_some_and(|p| p.hints.len() > MAX_CATALOGUE_MODELS)
        || selected_manifests.len() > MAX_CATALOGUE_MODELS {
        return Err(ShortlistError::InputLimit);
    }
    let mut seen = BTreeSet::new();
    let mut entries = Vec::new();
    for inventory in inventories {
        for model in &inventory.models {
            if model.provider != inventory.provider || !bounded_label(&model.name) {
                return Err(ShortlistError::InvalidIdentity);
            }
            if !seen.insert((model.provider.id(), model.name.to_ascii_lowercase())) {
                return Err(ShortlistError::DuplicateIdentity);
            }
            entries.push(local(model, needs));
        }
    }
    if let Some(page) = page {
        for hint in &page.hints {
            if !valid_public_id(&hint.id) { return Err(ShortlistError::InvalidIdentity); }
            if !seen.insert(("hugging_face", hint.id.to_ascii_lowercase())) {
                return Err(ShortlistError::DuplicateIdentity);
            }
            entries.push(public(hint, selected_manifests, needs));
        }
    }
    // Stable presentation ordering, not a recommendation or popularity rank.
    entries.sort_by(|a,b| a.source.cmp(b.source).then_with(|| a.name.cmp(&b.name)));
    let plausible = entries.iter().filter(|e| e.hypothesis == Hypothesis::Plausible).count();
    let reason = match plausible {
        0 if entries.iter().any(|e| e.hypothesis == Hypothesis::NeedsEvidence) => "insufficient_metadata",
        0 => "no_matching_hints",
        1 => "unqualified_hypothesis",
        _ => "ambiguous_hypotheses",
    };
    Ok(Shortlist { entries, reason })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{parse_lm_studio, parse_openai_compatible};
    use crate::catalogue::parse_public_hub_page;
    use crate::model_staging::ArtifactSpec;

    fn needs() -> Needs<'static> {
        Needs { task:"coding", language:"nl", modality:"text", additional_storage_bytes:Some(100),
            minimum_context_tokens:Some(4096) }
    }
    fn page() -> HubCataloguePage {
        parse_public_hub_page(&serde_json::to_vec(&json!([
            {"id":"fixture/text","private":false,"disabled":false,"gated":false,"sha":"a".repeat(40),
             "pipeline_tag":"text-generation","usedStorage":5000,
             "cardData":{"language":["en","nl"],"license":"mit"}},
            {"id":"fixture/embed","private":false,"disabled":false,"pipeline_tag":"feature-extraction"},
            {"id":"fixture/vision","private":false,"disabled":false,"pipeline_tag":"image-text-to-text"}
        ])).unwrap()).unwrap()
    }
    fn manifest(bytes: u64) -> PinnedModelManifest {
        PinnedModelManifest::new("fixture/text".into(),"a".repeat(40),
            vec![ArtifactSpec { filename:"fixture.gguf".into(),bytes,expected_sha256:"b".repeat(64) }]).unwrap()
    }
    #[test]
    fn ambiguous_hypotheses_never_select_or_authorize() {
        let inv = parse_lm_studio(&json!({"models":[{"key":"fixture-local","type":"llm",
            "format":"gguf","size_bytes":200,"max_context_length":8192,"quantization":{"name":"q4_k_m"}}]})).unwrap();
        let result = shortlist(needs(), &[inv], Some(&page()), &[]).unwrap();
        assert_eq!(result.reason,"ambiguous_hypotheses");
        let text = result.entries.iter().find(|e| e.name=="fixture/text").unwrap();
        assert_eq!(text.language_fit,ReportedFit::Match);
        assert_eq!(text.task_fit,ReportedFit::Unknown);
        assert_eq!(text.repository_bytes_reported,Some(5000));
        assert_eq!(text.storage_fit,ReportedFit::Unknown);
        let local = result.entries.iter().find(|e| e.name=="fixture-local").unwrap();
        assert_eq!(local.quantization_reported.as_deref(),Some("Q4_K_M"));
        assert_eq!(local.local_bytes_reported,Some(200));
        assert_eq!(local.storage_fit,ReportedFit::Unknown);
        assert_eq!(local.context_fit,ReportedFit::Match);
        let view = result.to_json();
        assert!(view["selected"].is_null());
        assert_eq!(view["qualified_recommendation"],false);
        for entry in view["entries"].as_array().unwrap() {
            assert_eq!(entry["compatibility"],"not_verified");
            assert_eq!(entry["execution_authorized"],false);
            assert_eq!(entry["download_authorized"],false);
            assert_eq!(entry["license_verified"],false);
        }
    }
    #[test]
    fn exact_selected_manifest_not_repo_bytes_controls_reported_storage_fit() {
        let p = page();
        let r = shortlist(needs(),&[],Some(&p),&[manifest(101)]).unwrap();
        let e = r.entries.iter().find(|e| e.name=="fixture/text").unwrap();
        assert_eq!(e.selected_artifact_bytes_expected,Some(101));
        assert_eq!(e.storage_fit,ReportedFit::Mismatch);
        assert_eq!(e.hypothesis,Hypothesis::ReportedIncompatible);
        let r = shortlist(needs(),&[],Some(&p),&[manifest(50),manifest(101)]).unwrap();
        let e = r.entries.iter().find(|e| e.name=="fixture/text").unwrap();
        assert_eq!(e.selected_artifact_bytes_expected,None);
        assert_eq!(e.storage_fit,ReportedFit::Unknown);
    }
    #[test]
    fn unknown_and_no_matching_states_are_distinct() {
        let generic = parse_openai_compatible(&json!({"object":"list","data":[{"object":"model","id":"unknown"}]})).unwrap();
        let r = shortlist(needs(),&[generic],None,&[]).unwrap();
        assert_eq!(r.reason,"insufficient_metadata");
        let mut p = page();
        p.hints.retain(|h|h.id=="fixture/embed");
        let r = shortlist(needs(),&[],Some(&p),&[]).unwrap();
        assert_eq!(r.reason,"no_matching_hints");
        assert_eq!(r.entries[0].hypothesis,Hypothesis::ReportedIncompatible);
    }
    #[test]
    fn reported_context_and_modality_mismatch_do_not_become_verified_facts() {
        let inv = parse_lm_studio(&json!({"models":[{"key":"small","type":"llm","max_context_length":2048,
            "capabilities":{"vision":false}}]})).unwrap();
        let r = shortlist(Needs {modality:"vision",..needs()},&[inv],None,&[]).unwrap();
        assert_eq!(r.entries[0].context_fit,ReportedFit::Mismatch);
        assert_eq!(r.entries[0].modality_fit,ReportedFit::Mismatch);
        assert_eq!(r.entries[0].hypothesis,Hypothesis::ReportedIncompatible);
        assert_eq!(r.entries[0].to_json()["compatibility"],"not_verified");
    }
    #[test]
    fn invalid_needs_duplicate_identity_and_bounds_fail_closed() {
        assert_eq!(shortlist(Needs {task:"free text",..needs()},&[],None,&[]),Err(ShortlistError::InvalidNeeds));
        let mut p = page();
        p.hints.push(p.hints[0].clone());
        assert_eq!(shortlist(needs(),&[],Some(&p),&[]),Err(ShortlistError::DuplicateIdentity));
        p.hints = vec![p.hints[0].clone(); MAX_CATALOGUE_MODELS+1];
        assert_eq!(shortlist(needs(),&[],Some(&p),&[]),Err(ShortlistError::InputLimit));
    }

    #[test]
    fn directly_constructed_hints_cannot_bypass_bounded_metadata_projection() {
        let mut p = page();
        let hint = &mut p.hints[0];
        hint.revision_reported = Some("not a revision".into());
        hint.task_reported = Some("https://fixture.invalid/private".into());
        hint.languages_reported = Some(vec!["en".into(), "nl\nprivate".into()]);
        hint.license_reported = Some("https://fixture.invalid/private".into());
        hint.repository_bytes_reported = Some(u64::MAX);
        let r = shortlist(needs(), &[], Some(&p), &[manifest(10)]).unwrap();
        let e = r.entries.iter().find(|e| e.name == "fixture/text").unwrap();
        assert!(!e.revision_reported);
        assert!(e.task_reported.is_none());
        assert!(e.languages_reported.is_none());
        assert!(e.license_reported.is_none());
        assert!(e.repository_bytes_reported.is_none());
        assert!(e.selected_artifact_bytes_expected.is_none());
        assert_eq!(e.language_fit, ReportedFit::Unknown);
        assert_eq!(e.modality_fit, ReportedFit::Unknown);
        assert_eq!(e.hypothesis, Hypothesis::NeedsEvidence);
        let json = r.to_json();
        assert!(!json.to_string().contains("fixture.invalid"));
        assert!(!json.to_string().contains("nl\\nprivate"));
        assert_eq!(json["download_authorized"], false);
        assert_eq!(json["execution_authorized"], false);
    }

    #[test]
    fn direct_valid_metadata_normalizes_like_parser_and_excess_fields_stay_unknown() {
        let mut p = page();
        p.hints[0].languages_reported = Some(vec!["NL".into(), "en".into(), "nl".into()]);
        p.hints[0].license_reported = Some("Apache-2.0".into());
        let r = shortlist(needs(), &[], Some(&p), &[manifest(10)]).unwrap();
        let e = r.entries.iter().find(|e| e.name == "fixture/text").unwrap();
        assert_eq!(e.languages_reported, Some(vec!["en".into(), "nl".into()]));
        assert_eq!(e.license_reported.as_deref(), Some("apache-2.0"));
        assert_eq!(e.selected_artifact_bytes_expected, Some(10));
        p.hints[0].languages_reported = Some(vec!["nl".into(); 33]);
        p.hints[0].task_reported = Some("a".repeat(65));
        p.hints[0].license_reported = Some("x".repeat(65));
        p.hints[0].repository_bytes_reported = Some(0);
        let r = shortlist(needs(), &[], Some(&p), &[]).unwrap();
        let e = r.entries.iter().find(|e| e.name == "fixture/text").unwrap();
        assert!(e.languages_reported.is_none() && e.task_reported.is_none()
            && e.license_reported.is_none() && e.repository_bytes_reported.is_none());
        assert_eq!(e.language_fit, ReportedFit::Unknown);
    }
}
