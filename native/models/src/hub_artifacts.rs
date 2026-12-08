//! Public, pinned Hub model-file metadata projection. No transport authority,
//! download, path access, model execution or authenticity/quality claim.
use crate::catalogue::valid_public_id;
use crate::model_staging::{lower_hex, safe_filename, ArtifactSpec, PinnedModelManifest};
use serde_json::Value;
use std::collections::{BTreeMap, BTreeSet};

pub const MAX_REVISION_METADATA_BYTES: usize = 1024 * 1024;
const MAX_SIBLINGS: usize = 4096;
const MAX_SELECTED: usize = 128;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum MetadataError {
    InvalidQuery,
    NotAuthorized,
    ResponseTooLarge,
    InvalidJson,
    InvalidShape,
    IdentityMismatch,
    AccessUnknownOrRestricted,
    TooManyFiles,
    InvalidSelection,
    DuplicateFile,
    MissingFile,
    MissingOrConflictingDigest,
    InvalidManifest,
}

/// Immutable, validated public repository and 40-character commit revision.
/// The strings are safe ASCII URL path segments, not arbitrary renderer URLs.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct HubRevisionQuery {
    repository: String,
    revision: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RevisionPreview {
    pub method: &'static str,
    pub url: String,
    pub accept: &'static str,
    pub max_response_bytes: usize,
}

/// One-use in-memory marker. Obtain a fresh explicit affirmative decision
/// after displaying the preview; a caller must not derive it from settings.
pub struct AuthorizedRevisionQuery {
    query: HubRevisionQuery,
}

impl HubRevisionQuery {
    pub fn new(repository: String, revision: String) -> Result<Self, MetadataError> {
        if !valid_public_id(&repository) || !lower_hex(&revision,40) {
            return Err(MetadataError::InvalidQuery);
        }
        Ok(Self { repository, revision })
    }
    pub fn preview(&self) -> RevisionPreview {
        RevisionPreview { method: "GET",
            url: format!("https://huggingface.co/api/models/{}/revision/{}?blobs=true",
                         self.repository,self.revision),
            accept: "application/json", max_response_bytes: MAX_REVISION_METADATA_BYTES }
    }
    pub fn authorize(self, affirmative: bool) -> Result<AuthorizedRevisionQuery, MetadataError> {
        if !affirmative { return Err(MetadataError::NotAuthorized); }
        Ok(AuthorizedRevisionQuery { query:self })
    }
    pub fn repository(&self) -> &str { &self.repository }
    pub fn revision(&self) -> &str { &self.revision }
}

impl AuthorizedRevisionQuery {
    /// A future reviewed HTTPS adapter consumes this once for the exact
    /// request. It must not follow redirects or transmit local information.
    /// The parser can also be exercised offline without network authority.
    pub fn into_query(self) -> HubRevisionQuery { self.query }
}

fn checked_selection(selected_names: &[String]) -> Result<BTreeMap<String,&str>, MetadataError> {
    if selected_names.is_empty() || selected_names.len()>MAX_SELECTED {
        return Err(MetadataError::InvalidSelection);
    }
    let mut selected = BTreeMap::new();
    for name in selected_names {
        if !safe_filename(name) || selected.insert(name.to_ascii_lowercase(),name.as_str()).is_some() {
            return Err(MetadataError::InvalidSelection);
        }
    }
    Ok(selected)
}

pub(crate) fn validate_selected_names(selected_names: &[String]) -> Result<(), MetadataError> {
    checked_selection(selected_names).map(|_|())
}

/// Project only the explicitly selected variant's complete set of GGUF
/// parts. The request's identity and public/active/ungated status must be
/// explicit in the response. File and LFS sizes must agree, and the reported
/// LFS SHA-256 must be present. Git blob IDs and ETags are not substitutes.
/// Raw response text, credentials, unrelated files and URLs are not retained.
/// This is expected bytes metadata, not trusted model suitability or proof
/// that the provider returned a truthful or exhaustive repository listing.
pub fn parse_selected_manifest(
    query: &HubRevisionQuery,
    body: &[u8],
    selected_names: &[String],
) -> Result<PinnedModelManifest, MetadataError> {
    if body.len()>MAX_REVISION_METADATA_BYTES { return Err(MetadataError::ResponseTooLarge); }
    let selected = checked_selection(selected_names)?;
    let data: Value = serde_json::from_slice(body).map_err(|_|MetadataError::InvalidJson)?;
    if !data.is_object() { return Err(MetadataError::InvalidShape); }
    if data["id"].as_str()!=Some(query.repository()) || data["sha"].as_str()!=Some(query.revision()) {
        return Err(MetadataError::IdentityMismatch);
    }
    if data["private"].as_bool()!=Some(false) || data["disabled"].as_bool()!=Some(false)
        || data["gated"].as_bool()!=Some(false) {
        return Err(MetadataError::AccessUnknownOrRestricted);
    }
    let siblings = data["siblings"].as_array().ok_or(MetadataError::InvalidShape)?;
    if siblings.len()>MAX_SIBLINGS { return Err(MetadataError::TooManyFiles); }
    let mut found = BTreeSet::new();
    let mut parts = Vec::new();
    for row in siblings {
        let name = row["rfilename"].as_str().ok_or(MetadataError::InvalidShape)?;
        let key = name.to_ascii_lowercase();
        let Some(expected_name) = selected.get(&key) else { continue; };
        // Do not silently normalize a case collision or choose first/last
        // among duplicate provider entries for an explicitly selected file.
        if name!=*expected_name || !found.insert(key) {
            return Err(MetadataError::DuplicateFile);
        }
        let bytes = row["size"].as_u64().filter(|n|*n>0).ok_or(MetadataError::MissingOrConflictingDigest)?;
        let lfs_bytes = row["lfs"]["size"].as_u64().ok_or(MetadataError::MissingOrConflictingDigest)?;
        let digest = row["lfs"]["sha256"].as_str().filter(|s|lower_hex(s,64))
            .ok_or(MetadataError::MissingOrConflictingDigest)?;
        if lfs_bytes!=bytes { return Err(MetadataError::MissingOrConflictingDigest); }
        parts.push(ArtifactSpec { filename:name.to_owned(),bytes,expected_sha256:digest.to_owned() });
    }
    if found.len()!=selected.len() { return Err(MetadataError::MissingFile); }
    PinnedModelManifest::new(query.repository.clone(),query.revision.clone(),parts)
        .map_err(|_|MetadataError::InvalidManifest)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    const A: &str = "model-00001-of-00002.gguf";
    const B: &str = "model-00002-of-00002.gguf";
    fn query()->HubRevisionQuery { HubRevisionQuery::new("fixture/model".to_owned(),"a".repeat(40)).unwrap() }
    fn row(name:&str,size:u64,digest:&str)->Value {
        json!({"rfilename":name,"size":size,"blobId":"c".repeat(40),
            "lfs":{"size":size,"sha256":digest,"pointerSize":134}})
    }
    fn info()->Value { json!({"id":"fixture/model","sha":"a".repeat(40),"private":false,"gated":false,"disabled":false,
        "siblings":[row(B,12,&"d".repeat(64)),{"rfilename":"remote.py"},row(A,10,&"b".repeat(64)),
        row("another-quantization.gguf",3,&"e".repeat(64))],"url":"https://untrusted.invalid"}) }
    fn parse(value:Value,names:&[&str])->Result<PinnedModelManifest,MetadataError> {
        parse_selected_manifest(&query(),&serde_json::to_vec(&value).unwrap(),
            &names.iter().map(|n|(*n).to_owned()).collect::<Vec<_>>())
    }
    #[test]
    fn exact_preview_and_one_use_approval() {
        for id in ["../model","org/a/b","org/a?x","org/a%2Fb"] {
            assert_eq!(HubRevisionQuery::new(id.to_owned(),"a".repeat(40)),Err(MetadataError::InvalidQuery));
        }
        assert_eq!(HubRevisionQuery::new("fixture/model".to_owned(),"main".to_owned()),Err(MetadataError::InvalidQuery));
        let preview=query().preview();
        assert_eq!(preview.url,format!("https://huggingface.co/api/models/fixture/model/revision/{}?blobs=true","a".repeat(40)));
        assert!(matches!(query().authorize(false),Err(MetadataError::NotAuthorized)));
        assert_eq!(query().authorize(true).unwrap().into_query().preview(),preview);
    }
    #[test]
    fn projects_only_exact_selected_complete_variant() {
        let manifest=parse(info(),&[B,A]).unwrap();
        assert_eq!(manifest.total_bytes(),22);
        assert_eq!(manifest.parts()[0].filename,A);
        assert_eq!(manifest.parts()[1].expected_sha256,"d".repeat(64));
        assert_eq!(manifest.plan_sha256(),parse(info(),&[A,B]).unwrap().plan_sha256());
        assert_eq!(parse(info(),&[A]),Err(MetadataError::InvalidManifest));
        assert_eq!(parse(info(),&["missing.gguf"]),Err(MetadataError::MissingFile));
        assert_eq!(parse(info(),&["remote.py"]),Err(MetadataError::InvalidSelection));
        assert_eq!(parse(info(),&["../model.gguf"]),Err(MetadataError::InvalidSelection));
    }
    #[test]
    fn rejects_identity_or_access_uncertainty() {
        for (key,value) in [("id",json!("different/model")),("sha",json!("b".repeat(40)))] {
            let mut data=info(); data[key]=value;
            assert_eq!(parse(data,&[A,B]),Err(MetadataError::IdentityMismatch));
        }
        for key in ["private","gated","disabled"] {
            for value in [Value::Null,json!(true),json!("auto")] {
                let mut data=info(); data[key]=value;
                assert_eq!(parse(data,&[A,B]),Err(MetadataError::AccessUnknownOrRestricted));
            }
        }
    }
    #[test]
    fn never_substitutes_git_blob_or_accepts_conflicting_sizes() {
        let mut data=info(); data["siblings"][0]["lfs"]=Value::Null;
        assert_eq!(parse(data,&[A,B]),Err(MetadataError::MissingOrConflictingDigest));
        let mut data=info(); data["siblings"][0]["lfs"]["size"]=json!(11);
        assert_eq!(parse(data,&[A,B]),Err(MetadataError::MissingOrConflictingDigest));
        let mut data=info(); data["siblings"][0]["lfs"]["sha256"]=json!("d".repeat(40));
        assert_eq!(parse(data,&[A,B]),Err(MetadataError::MissingOrConflictingDigest));
        let mut data=info(); data["siblings"][0]["size"]=json!(12.5);
        assert_eq!(parse(data,&[A,B]),Err(MetadataError::MissingOrConflictingDigest));
    }
    #[test]
    fn rejects_duplicates_and_bounds() {
        assert_eq!(parse(info(),&[A,A]),Err(MetadataError::InvalidSelection));
        let mut data=info(); data["siblings"].as_array_mut().unwrap().push(row(A,10,&"b".repeat(64)));
        assert_eq!(parse(data,&[A,B]),Err(MetadataError::DuplicateFile));
        let mut data=info(); data["siblings"].as_array_mut().unwrap().push(row(&A.to_ascii_uppercase(),10,&"b".repeat(64)));
        assert_eq!(parse(data,&[A,B]),Err(MetadataError::DuplicateFile));
        let mut data=info(); data["siblings"]=Value::Array(vec![json!({"rfilename":"ignore"}) ;MAX_SIBLINGS+1]);
        assert_eq!(parse(data,&[A,B]),Err(MetadataError::TooManyFiles));
        assert_eq!(parse_selected_manifest(&query(),&vec![b' ';MAX_REVISION_METADATA_BYTES+1],&[A.to_owned()]),Err(MetadataError::ResponseTooLarge));
        assert_eq!(parse_selected_manifest(&query(),b"invalid",&[A.to_owned()]),Err(MetadataError::InvalidJson));
    }
}

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub mod transfer;
