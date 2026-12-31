//! Pinned HTTP artifact response policy. Only the Unix journaled adapter
//! can initiate an authorized staged transfer. Signed redirect URLs are
//! transient transport inputs, never journal fields, diagnostics or evidence.
use crate::model_staging::ArtifactTicket;
use reqwest::{header::{HeaderMap,HeaderName,CONTENT_ENCODING,CONTENT_LENGTH,CONTENT_RANGE,
    CONTENT_TYPE,LOCATION,TRANSFER_ENCODING},StatusCode,Url};

const MAX_REDIRECTS:u8=3;
const MAX_LOCATION:usize=8192;
// Explicit subset of the provider's documented file-content CDN hosts.
// Xet-specific APIs, arbitrary storage vendors and legacy hosts are not
// automatically authorized. Expand only after reviewed wire evidence.
const CDN_HOSTS:[&str;4]=[
    "cdn-lfs-us-1.hf.co","cdn-lfs-eu-1.hf.co","us.aws.cdn.hf.co","us.gcp.cdn.hf.co",
];

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub enum PolicyError {
    InvalidOffset,
    InvalidUrl,
    RedirectDenied,
    RedirectLimit,
    HttpStatus(u16),
    InvalidHeader,
    RevisionMismatch,
    RangeMismatch,
    LengthMismatch,
}

/// Constructed only from an already authorized, validated artifact ticket.
/// The native transfer owner must use the offset independently observed under
/// the physical quarantine lock. This policy does not prove that observation,
/// enforce quotas, open a connection, or authorize a download on its own.
/// Intentionally no Debug/Display: the current URL may contain a signed query.
#[cfg_attr(test, derive(Clone))]
pub struct RequestPolicy {
    url:Url,
    revision:String,
    offset:u64,
    total:u64,
    redirects:u8,
}

#[derive(Clone,Copy,Debug,Eq,PartialEq)]
pub struct BodyExpectation {
    pub offset:u64,
    pub total_bytes:u64,
    pub remaining_bytes:u64,
}

fn unique<'a>(headers:&'a HeaderMap,name:&HeaderName)->Result<Option<&'a str>,PolicyError> {
    let mut values=headers.get_all(name).iter();
    let Some(value)=values.next() else { return Ok(None); };
    if values.next().is_some() { return Err(PolicyError::InvalidHeader); }
    value.to_str().map(Some).map_err(|_|PolicyError::InvalidHeader)
}

fn decimal(value:&str)->Option<u64> {
    if value.is_empty() || value.len()>20 || !value.bytes().all(|b|b.is_ascii_digit()) {
        return None;
    }
    value.parse().ok()
}

fn cdn_url(raw:&str)->Result<Url,PolicyError> {
    if raw.len()>MAX_LOCATION || raw.bytes().any(|b| !(0x21..=0x7e).contains(&b) || b==b'\\') {
        return Err(PolicyError::RedirectDenied);
    }
    let authority=raw.strip_prefix("https://").and_then(|s|s.split_once('/').map(|(a,_)|a))
        .ok_or(PolicyError::RedirectDenied)?;
    // Check the raw authority before the URL parser normalizes percent escapes,
    // port numbers or credentials. No IP, wildcard suffix or encoded host.
    let allowed=CDN_HOSTS.iter().any(|host|authority==*host ||
        authority.strip_suffix(":443")==Some(*host));
    if !allowed { return Err(PolicyError::RedirectDenied); }
    let url=Url::parse(raw).map_err(|_|PolicyError::RedirectDenied)?;
    if url.scheme()!="https" || url.port_or_known_default()!=Some(443)
        || url.host_str().is_none_or(|h|!CDN_HOSTS.contains(&h))
        || !url.username().is_empty() || url.password().is_some()
        || url.fragment().is_some() || url.path()=="/" {
        return Err(PolicyError::RedirectDenied);
    }
    Ok(url)
}

impl RequestPolicy {
    pub fn from_ticket(ticket:&ArtifactTicket,offset:u64)->Result<Self,PolicyError> {
        if ticket.repository().is_empty() || ticket.revision().is_empty() {
            return Err(PolicyError::InvalidUrl);
        }
        let total=ticket.spec().bytes;
        if total==0 || offset>=total { return Err(PolicyError::InvalidOffset); }
        // Manifest validation already restricts each component to ASCII path
        // segments, the exact commit hash and a single GGUF filename.
        let url=Url::parse(&format!("https://huggingface.co/{}/resolve/{}/{}",
            ticket.repository(),ticket.revision(),ticket.spec().filename))
            .map_err(|_|PolicyError::InvalidUrl)?;
        Ok(Self {url,revision:ticket.revision().into(),offset,total,redirects:0})
    }

    /// The native adapter uses only this URL, never arbitrary caller
    /// strings. Do not log, serialize or expose redirect URLs to a renderer.
    pub fn request_url(&self)->&Url { &self.url }
    pub fn range_header(&self)->Option<String> {
        (self.offset>0).then(||format!("bytes={}-",self.offset))
    }
    pub fn remaining_bytes(&self)->u64 { self.total-self.offset }

    /// No automatic redirects. Consume exactly one checked Location for
    /// each successful step; the same pinned range remains in force. A
    /// denied transition does not modify the current URL or redirect budget.
    pub fn follow_redirect(&mut self,status:StatusCode,headers:&HeaderMap)->Result<(),PolicyError> {
        if !matches!(status.as_u16(),301|302|303|307|308) {
            return Err(PolicyError::HttpStatus(status.as_u16()));
        }
        if self.redirects>=MAX_REDIRECTS { return Err(PolicyError::RedirectLimit); }
        self.check_revision(headers)?;
        let location=unique(headers,&LOCATION)?.ok_or(PolicyError::InvalidHeader)?;
        let next=cdn_url(location)?;
        if next==self.url { return Err(PolicyError::RedirectDenied); }
        self.url=next;
        self.redirects+=1;
        Ok(())
    }

    fn check_revision(&self,headers:&HeaderMap)->Result<(),PolicyError> {
        let revision=HeaderName::from_static("x-repo-commit");
        if unique(headers,&revision)?.is_some_and(|s|s!=self.revision.as_str()) {
            return Err(PolicyError::RevisionMismatch);
        }
        Ok(())
    }

    /// Final response must declare exactly the remaining bytes. A resumed
    /// request cannot accept a full 200 response or a different range. This
    /// only validates headers; the bounded staging reader must independently
    /// detect short/extra bodies and verify the full manifest SHA-256.
    pub fn validate_body(&self,status:StatusCode,headers:&HeaderMap)->Result<BodyExpectation,PolicyError> {
        let expected=if self.offset==0 {StatusCode::OK} else {StatusCode::PARTIAL_CONTENT};
        if status!=expected { return Err(PolicyError::HttpStatus(status.as_u16())); }
        self.check_revision(headers)?;
        if unique(headers,&CONTENT_ENCODING)?.is_some_and(|s|!s.eq_ignore_ascii_case("identity"))
            || unique(headers,&TRANSFER_ENCODING)?.is_some() || unique(headers,&LOCATION)?.is_some() {
            return Err(PolicyError::InvalidHeader);
        }
        let mime=unique(headers,&CONTENT_TYPE)?.ok_or(PolicyError::InvalidHeader)?;
        if !["application/octet-stream","binary/octet-stream","application/gguf","application/x-gguf"]
            .iter().any(|v|mime.eq_ignore_ascii_case(v)) {
            return Err(PolicyError::InvalidHeader);
        }
        let length=unique(headers,&CONTENT_LENGTH)?.and_then(decimal)
            .ok_or(PolicyError::InvalidHeader)?;
        if length!=self.remaining_bytes() { return Err(PolicyError::LengthMismatch); }
        let range=unique(headers,&CONTENT_RANGE)?;
        if self.offset==0 {
            if range.is_some() { return Err(PolicyError::RangeMismatch); }
        } else {
            let expected=format!("bytes {}-{}/{}",self.offset,self.total-1,self.total);
            if range!=Some(expected.as_str()) { return Err(PolicyError::RangeMismatch); }
        }
        Ok(BodyExpectation {offset:self.offset,total_bytes:self.total,remaining_bytes:length})
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model_staging::{ArtifactSpec,PinnedModelManifest,StorageBudget};
    use reqwest::header::HeaderValue;

    fn ticket(bytes:u64)->ArtifactTicket {
        PinnedModelManifest::new("fixture/model".into(),"a".repeat(40),
            vec![ArtifactSpec {filename:"model.gguf".into(),bytes,expected_sha256:"b".repeat(64)}])
            .unwrap().authorize(true,StorageBudget{free_bytes:Some(bytes),reserve_bytes:0,
                authorized_additional_bytes:bytes}).unwrap().into_tickets().pop().unwrap()
    }
    fn plan(offset:u64)->RequestPolicy { RequestPolicy::from_ticket(&ticket(100),offset).unwrap() }
    fn headers(length:&str,range:Option<&str>)->HeaderMap {
        let mut h=HeaderMap::new();
        h.insert(CONTENT_TYPE,HeaderValue::from_static("application/octet-stream"));
        h.insert(CONTENT_LENGTH,HeaderValue::from_str(length).unwrap());
        if let Some(value)=range {h.insert(CONTENT_RANGE,HeaderValue::from_str(value).unwrap());}
        h
    }
    fn location(value:&str)->HeaderMap {
        let mut h=HeaderMap::new();
        h.insert(LOCATION,HeaderValue::from_str(value).unwrap());
        h
    }
    #[test]
    fn exact_pinned_origin_and_resume_range() {
        let p=plan(37);
        assert_eq!(p.request_url().as_str(),format!("https://huggingface.co/fixture/model/resolve/{}/model.gguf","a".repeat(40)));
        assert_eq!(p.range_header().as_deref(),Some("bytes=37-"));
        assert_eq!(p.remaining_bytes(),63);
        assert!(plan(0).range_header().is_none());
        assert!(matches!(RequestPolicy::from_ticket(&ticket(100),100),Err(PolicyError::InvalidOffset)));
        let p=RequestPolicy::from_ticket(&ticket(u64::MAX),u64::MAX-1).unwrap();
        assert_eq!(p.remaining_bytes(),1);
    }
    #[test]
    fn fresh_and_exact_resume_headers() {
        assert_eq!(plan(0).validate_body(StatusCode::OK,&headers("100",None)).unwrap(),
            BodyExpectation {offset:0,total_bytes:100,remaining_bytes:100});
        assert_eq!(plan(37).validate_body(StatusCode::PARTIAL_CONTENT,&headers("63",Some("bytes 37-99/100"))).unwrap(),
            BodyExpectation {offset:37,total_bytes:100,remaining_bytes:63});
        assert_eq!(plan(37).validate_body(StatusCode::OK,&headers("100",None)),Err(PolicyError::HttpStatus(200)));
        assert_eq!(plan(0).validate_body(StatusCode::PARTIAL_CONTENT,&headers("100",Some("bytes 0-99/100"))),Err(PolicyError::HttpStatus(206)));
    }
    #[test]
    fn wrong_missing_or_duplicate_range_and_length_are_rejected() {
        for range in [None,Some("bytes 36-99/100"),Some("bytes 37-98/100"),Some("bytes 37-99/*"),
            Some("bytes 37-99/101"),Some("bytes 37-99/100, 0-1/100")] {
            assert_eq!(plan(37).validate_body(StatusCode::PARTIAL_CONTENT,&headers("63",range)),
                Err(PolicyError::RangeMismatch));
        }
        for length in ["62","64","18446744073709551616","+63","63, 63"] {
            assert!(plan(37).validate_body(StatusCode::PARTIAL_CONTENT,&headers(length,Some("bytes 37-99/100"))).is_err());
        }
        let mut h=headers("63",Some("bytes 37-99/100"));
        h.append(CONTENT_LENGTH,HeaderValue::from_static("63"));
        assert!(plan(37).validate_body(StatusCode::PARTIAL_CONTENT,&h).is_err());
        let mut h=headers("63",Some("bytes 37-99/100"));
        h.append(CONTENT_RANGE,HeaderValue::from_static("bytes 37-99/100"));
        assert!(plan(37).validate_body(StatusCode::PARTIAL_CONTENT,&h).is_err());
    }
    #[test]
    fn rejects_wrong_mime_encoding_transfer_framing_and_revision() {
        let p=plan(0);
        for (name,value) in [(CONTENT_TYPE,"text/html"),(CONTENT_TYPE,"application/json"),
            (CONTENT_ENCODING,"gzip"),(TRANSFER_ENCODING,"chunked"),
            (HeaderName::from_static("x-repo-commit"),"wrong")] {
            let mut h=headers("100",None);
            h.insert(name,HeaderValue::from_static(value));
            assert!(p.validate_body(StatusCode::OK,&h).is_err());
        }
        let mut h=headers("100",None);
        h.remove(CONTENT_LENGTH);
        assert!(p.validate_body(StatusCode::OK,&h).is_err());
        let mut h=headers("100",None);
        h.append(CONTENT_TYPE,HeaderValue::from_static("application/octet-stream"));
        assert!(p.validate_body(StatusCode::OK,&h).is_err());
    }
    #[test]
    fn redirect_exact_hosts_no_credentials_fragments_or_arbitrary_paths() {
        let mut p=plan(37);
        for url in [
            "http://cdn-lfs-us-1.hf.co/fixture",
            "https://cdn-lfs-us-1.hf.co.evil.invalid/fixture",
            "https://evil.invalid/fixture",
            "https://127.0.0.1/fixture",
            "https://cdn-lfs-us-1.hf.co:444/fixture",
            "https://cdn-lfs-us-1.hf.co@evil.invalid/fixture",
            "https://@cdn-lfs-us-1.hf.co/fixture",
            "https://%63dn-lfs-us-1.hf.co/fixture",
            "https://cdn-lfs-us-1.hf.co/fixture#fragment",
            "https://huggingface.co/api/models",
            "/other/file",
        ] {
            assert!(p.follow_redirect(StatusCode::FOUND,&location(url)).is_err(),"{url}");
        }
        assert_eq!(p.redirects,0);
        let mut h=location("https://cdn-lfs-us-1.hf.co/fixture?signature=synthetic");
        h.append(LOCATION,HeaderValue::from_static("https://evil.invalid/fixture"));
        assert!(p.follow_redirect(StatusCode::FOUND,&h).is_err());
        assert!(p.follow_redirect(StatusCode::FOUND,&location("https://cdn-lfs-us-1.hf.co/fixture?signature=synthetic")).is_ok());
        assert_eq!(p.range_header().as_deref(),Some("bytes=37-"));
        assert_eq!(p.remaining_bytes(),63);
    }
    #[test]
    fn redirect_budget_and_response_status_are_fail_closed() {
        let mut p=plan(0);
        assert!(p.follow_redirect(StatusCode::OK,&location("https://cdn-lfs-us-1.hf.co/one")).is_err());
        for i in 0..MAX_REDIRECTS {
            let url=format!("https://cdn-lfs-eu-1.hf.co/fixture/{i}");
            p.follow_redirect(StatusCode::TEMPORARY_REDIRECT,&location(&url)).unwrap();
        }
        assert_eq!(p.follow_redirect(StatusCode::FOUND,&location("https://us.aws.cdn.hf.co/final")),Err(PolicyError::RedirectLimit));
        let long=format!("https://cdn-lfs-us-1.hf.co/{}", "a".repeat(MAX_LOCATION));
        assert!(cdn_url(&long).is_err());
    }
}

pub mod body;

#[cfg(any(target_os = "linux", target_os = "macos", target_os = "windows"))]
pub mod journaled;

#[cfg(any(test, target_os = "linux", target_os = "macos", target_os = "windows"))]
fn client_builder(timeout: std::time::Duration) -> reqwest::blocking::ClientBuilder {
    reqwest::blocking::Client::builder()
        .tls_backend_native().tls_version_min(reqwest::tls::Version::TLS_1_2)
        .https_only(true).no_proxy().redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never()).referer(false).no_gzip().no_brotli().no_deflate().no_zstd()
        .http1_only().http1_max_headers(32).pool_max_idle_per_host(0)
        .connect_timeout(timeout.min(std::time::Duration::from_secs(3))).timeout(timeout)
}

#[cfg(any(test, target_os = "linux", target_os = "macos", target_os = "windows"))]
#[derive(Debug)]
struct RequestFailure;

#[cfg(any(test, target_os = "linux", target_os = "macos", target_os = "windows"))]
fn send(client: &reqwest::blocking::Client, policy: &RequestPolicy)
    -> Result<reqwest::blocking::Response, RequestFailure>
{
    use reqwest::header::{ACCEPT, ACCEPT_ENCODING, RANGE};
    let mut request = client.get(policy.request_url().clone())
        .header(ACCEPT, "application/octet-stream").header(ACCEPT_ENCODING, "identity");
    if let Some(range) = policy.range_header() { request = request.header(RANGE, range); }
    // Transport errors may contain a signed URL, including in Debug output.
    request.send().map_err(|_| RequestFailure)
}

#[cfg(test)]
mod tls_fixture;
