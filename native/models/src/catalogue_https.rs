//! Explicitly authorized, bounded public catalogue HTTPS transport.
//! No Tauri command, startup request, authentication, download or research traffic.
//! Revision metadata requests are separately approved and do not send selected filenames.
use crate::catalogue::{parse_public_hub_page, AuthorizedHubRequest, CatalogueError, HubCataloguePage, MAX_CATALOGUE_BYTES};
use crate::hub_artifacts::{parse_selected_manifest, validate_selected_names, AuthorizedRevisionQuery, HubRevisionQuery, MetadataError, MAX_REVISION_METADATA_BYTES};
use crate::model_staging::PinnedModelManifest;
use reqwest::header::{HeaderMap, ACCEPT, ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_TYPE};
use reqwest::{Client, ClientBuilder, StatusCode};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

const TOTAL: Duration = Duration::from_secs(8);
const CONNECT: Duration = Duration::from_secs(3);
const READ: Duration = Duration::from_secs(3);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum TransportError {
    Cancelled,
    Deadline,
    Timeout,
    Unavailable,
    HttpStatus(u16),
    InvalidResponse,
    ResponseTooLarge,
    Catalogue(CatalogueError),
    ArtifactMetadata(MetadataError),
}

fn check(deadline: Instant, cancel: &AtomicBool) -> Result<(), TransportError> {
    if cancel.load(Ordering::Acquire) {
        return Err(TransportError::Cancelled);
    }
    if Instant::now() >= deadline {
        return Err(TransportError::Deadline);
    }
    Ok(())
}

fn client_builder(remaining: Duration) -> ClientBuilder {
    Client::builder()
        // OS trust store with ordinary certificate and hostname validation.
        .tls_backend_native()
        .tls_version_min(reqwest::tls::Version::TLS_1_2)
        .https_only(true)
        .no_proxy()
        .redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never())
        .referer(false)
        .no_gzip()
        .no_brotli()
        .no_deflate()
        .no_zstd()
        .http1_only()
        .http1_max_headers(32)
        .pool_max_idle_per_host(0)
        .connect_timeout(CONNECT.min(remaining))
        .read_timeout(READ.min(remaining))
        .timeout(TOTAL.min(remaining))
}

fn transport_error(error: reqwest::Error) -> TransportError {
    if error.is_timeout() { TransportError::Timeout } else { TransportError::Unavailable }
}

fn validate_headers(status: StatusCode, headers: &HeaderMap, length: Option<u64>, limit: usize) -> Result<(), TransportError> {
    if status != StatusCode::OK {
        return Err(TransportError::HttpStatus(status.as_u16()));
    }
    if headers.get_all(CONTENT_TYPE).iter().count() != 1
        || !headers.get(CONTENT_TYPE).and_then(|v| v.to_str().ok())
            .and_then(|v| v.split(';').next())
            .is_some_and(|v| v.trim().eq_ignore_ascii_case("application/json"))
    {
        return Err(TransportError::InvalidResponse);
    }
    let count = headers.get_all(CONTENT_ENCODING).iter().count();
    if count > 1 || (count == 1 && !headers.get(CONTENT_ENCODING)
        .and_then(|v| v.to_str().ok()).is_some_and(|v| v.eq_ignore_ascii_case("identity")))
    {
        return Err(TransportError::InvalidResponse);
    }
    if length.is_some_and(|n| n > limit as u64) {
        return Err(TransportError::ResponseTooLarge);
    }
    Ok(())
}

fn append_chunk(body: &mut Vec<u8>, chunk: &[u8], limit: usize) -> Result<(), TransportError> {
    let n = body.len().checked_add(chunk.len()).ok_or(TransportError::ResponseTooLarge)?;
    if n > limit {
        return Err(TransportError::ResponseTooLarge);
    }
    body.extend_from_slice(chunk);
    Ok(())
}

// Private transport helper. Production callers construct only the fixed C4
// catalogue URL or a validated, explicitly approved public revision URL.
// Tests use private loopback endpoints and a fixture CA, never public network.
async fn fetch_json(client: &Client, url: &str, limit: usize, deadline: Instant, cancel: &AtomicBool) -> Result<Vec<u8>, TransportError> {
    check(deadline, cancel)?;
    let result = client.get(url)
        .header(ACCEPT, "application/json")
        .header(ACCEPT_ENCODING, "identity")
        .send().await;
    check(deadline, cancel)?;
    let mut response = result.map_err(transport_error)?;
    let length = response.content_length();
    validate_headers(response.status(), response.headers(), length, limit)?;
    let mut body = Vec::new();
    loop {
        check(deadline, cancel)?;
        let result = response.chunk().await;
        check(deadline, cancel)?;
        let Some(chunk) = result.map_err(transport_error)? else { break; };
        append_chunk(&mut body, &chunk, limit)?;
    }
    if length.is_some_and(|n| n != body.len() as u64) {
        return Err(TransportError::InvalidResponse);
    }
    check(deadline, cancel)?;
    Ok(body)
}

async fn fetch_page(client: &Client, url: &str, deadline: Instant, cancel: &AtomicBool) -> Result<HubCataloguePage, TransportError> {
    let body=fetch_json(client,url,MAX_CATALOGUE_BYTES,deadline,cancel).await?;
    let page=parse_public_hub_page(&body).map_err(TransportError::Catalogue)?;
    check(deadline,cancel)?;
    Ok(page)
}

async fn fetch_manifest(client: &Client, url: &str, query: &HubRevisionQuery, selected_names: &[String],
                        deadline: Instant, cancel: &AtomicBool) -> Result<PinnedModelManifest, TransportError> {
    validate_selected_names(selected_names).map_err(TransportError::ArtifactMetadata)?;
    let body=fetch_json(client,url,MAX_REVISION_METADATA_BYTES,deadline,cancel).await?;
    let manifest=parse_selected_manifest(query,&body,selected_names).map_err(TransportError::ArtifactMetadata)?;
    check(deadline,cancel)?;
    Ok(manifest)
}

/// Must be polled on an existing native Tokio-compatible async runtime.
/// Consumes the explicit one-use authorization marker. Only the fixed public
/// request is possible. No user identity, credentials or local inventory are
/// attached. The provider can necessarily observe the IP/network address.
/// Cancellation is checked between awaits; dropping the future cancels the
/// client request. Finite network timeouts apply even without cancellation.
/// Not connected to a product IPC command; production activation is separate.
pub async fn fetch_public_hub(
    authorization: AuthorizedHubRequest,
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<HubCataloguePage, TransportError> {
    check(deadline, cancel)?;
    let plan = authorization.into_plan();
    let deadline = deadline.min(Instant::now() + TOTAL);
    let remaining = deadline.saturating_duration_since(Instant::now());
    check(deadline, cancel)?;
    let client = client_builder(remaining).build().map_err(transport_error)?;
    fetch_page(&client, plan.url, deadline, cancel).await
}

/// Fetch one explicitly previewed public revision response. The locally
/// selected filenames are never included in the URL or transmitted. Same
/// native TLS, bounded timeout, strict headers and no-redirect policy as C4;
/// revision metadata has its own 1 MiB body cap. No live product IPC or
/// automatic request is enabled. The result is a plan, not download approval.
pub async fn fetch_selected_hub_manifest(
    authorization: AuthorizedRevisionQuery,
    selected_names: &[String],
    deadline: Instant,
    cancel: &AtomicBool,
) -> Result<PinnedModelManifest, TransportError> {
    check(deadline,cancel)?;
    validate_selected_names(selected_names).map_err(TransportError::ArtifactMetadata)?;
    let query=authorization.into_query();
    let preview=query.preview();
    let deadline=deadline.min(Instant::now()+TOTAL);
    let remaining=deadline.saturating_duration_since(Instant::now());
    check(deadline,cancel)?;
    let client=client_builder(remaining).build().map_err(transport_error)?;
    fetch_manifest(&client,&preview.url,&query,selected_names,deadline,cancel).await
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::catalogue::authorize_public_hub;
    use reqwest::header::HeaderValue;

    fn run<F: std::future::Future>(future: F) -> F::Output {
        tokio::runtime::Builder::new_current_thread().enable_all().build().unwrap().block_on(future)
    }

    #[test]
    fn rejects_status_wrong_media_compression_and_oversize() {
        let mut headers = HeaderMap::new();
        assert_eq!(validate_headers(StatusCode::OK, &headers, None, MAX_CATALOGUE_BYTES), Err(TransportError::InvalidResponse));
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json; charset=utf-8"));
        assert_eq!(validate_headers(StatusCode::FOUND, &headers, None, MAX_CATALOGUE_BYTES), Err(TransportError::HttpStatus(302)));
        assert_eq!(validate_headers(StatusCode::TOO_MANY_REQUESTS, &headers, None, MAX_CATALOGUE_BYTES), Err(TransportError::HttpStatus(429)));
        assert_eq!(validate_headers(StatusCode::OK, &headers, Some(MAX_CATALOGUE_BYTES as u64 + 1), MAX_CATALOGUE_BYTES), Err(TransportError::ResponseTooLarge));
        assert_eq!(validate_headers(StatusCode::OK, &headers, Some(2), MAX_CATALOGUE_BYTES), Ok(()));
        headers.insert(CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        assert_eq!(validate_headers(StatusCode::OK, &headers, None, MAX_CATALOGUE_BYTES), Err(TransportError::InvalidResponse));
        headers.remove(CONTENT_ENCODING);
        headers.append(CONTENT_TYPE, HeaderValue::from_static("text/html"));
        assert_eq!(validate_headers(StatusCode::OK, &headers, None, MAX_CATALOGUE_BYTES), Err(TransportError::InvalidResponse));
    }

    #[test]
    fn streamed_byte_limit_never_extends_beyond_budget() {
        let mut body = vec![0; MAX_CATALOGUE_BYTES - 1];
        assert_eq!(append_chunk(&mut body, &[0], MAX_CATALOGUE_BYTES), Ok(()));
        assert_eq!(append_chunk(&mut body, &[1], MAX_CATALOGUE_BYTES), Err(TransportError::ResponseTooLarge));
        assert_eq!(body.len(), MAX_CATALOGUE_BYTES);
    }

    #[test]
    fn cancellation_and_expiry_precede_any_network_request() {
        let cancelled = run(fetch_public_hub(authorize_public_hub(true).unwrap(), Instant::now()+TOTAL, &AtomicBool::new(true)));
        assert_eq!(cancelled, Err(TransportError::Cancelled));
        let expired = run(fetch_public_hub(authorize_public_hub(true).unwrap(), Instant::now(), &AtomicBool::new(false)));
        assert_eq!(expired, Err(TransportError::Deadline));
    }

    #[test]
    fn revision_fetch_refuses_cancelled_expired_or_invalid_selection_before_request() {
        let q=||HubRevisionQuery::new("fixture/model".to_owned(),"a".repeat(40)).unwrap().authorize(true).unwrap();
        let names=vec!["model.gguf".to_owned()];
        assert_eq!(run(fetch_selected_hub_manifest(q(),&names,Instant::now()+TOTAL,&AtomicBool::new(true))),Err(TransportError::Cancelled));
        assert_eq!(run(fetch_selected_hub_manifest(q(),&names,Instant::now(),&AtomicBool::new(false))),Err(TransportError::Deadline));
        assert_eq!(run(fetch_selected_hub_manifest(q(),&[],Instant::now()+TOTAL,&AtomicBool::new(false))),
            Err(TransportError::ArtifactMetadata(MetadataError::InvalidSelection)));
    }

    #[test]
    fn rejects_plain_http_before_contacting_endpoint() {
        run(async {
            let client = client_builder(TOTAL).build().unwrap();
            let error = client.get("http://127.0.0.1:1/fixture").send().await.unwrap_err();
            assert!(error.is_builder(), "HTTPS-only policy must reject the scheme");
        });
    }

    #[test]
    #[ignore = "requires the isolated TLS fixture harness; never uses public network"]
    fn verifies_loopback_tls_certificate_hostname_and_response_boundaries() {
        let ca = std::fs::read(std::env::var_os("AUTOFERENCE_CATALOGUE_TLS_CA").unwrap()).unwrap();
        let port: u16 = std::env::var("AUTOFERENCE_CATALOGUE_TLS_PORT").unwrap().parse().unwrap();
        assert!(port > 0);
        let certificate = reqwest::Certificate::from_pem(&ca).unwrap();
        run(async {
            let trusted = client_builder(TOTAL).tls_certs_only([certificate]).build().unwrap();
            let untrusted = client_builder(TOTAL).build().unwrap();
            let cancel = AtomicBool::new(false);
            let url = |host: &str, path: &str| format!("https://{host}:{port}/{path}");
            let page = fetch_page(&trusted, &url("localhost", "valid"), Instant::now()+TOTAL, &cancel).await.unwrap();
            assert_eq!(page.hints[0].id, "fixture/model");
            let query=HubRevisionQuery::new("fixture/model".to_owned(),"a".repeat(40)).unwrap();
            let names=vec!["model.gguf".to_owned()];
            let manifest=fetch_manifest(&trusted,&url("localhost","revision-valid"),&query,&names,Instant::now()+TOTAL,&cancel).await.unwrap();
            assert_eq!(manifest.total_bytes(),5);
            assert_eq!(manifest.parts()[0].expected_sha256,"2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824");
            assert_eq!(fetch_manifest(&trusted,&url("localhost","revision-mismatch"),&query,&names,Instant::now()+TOTAL,&cancel).await,
                Err(TransportError::ArtifactMetadata(MetadataError::IdentityMismatch)));
            assert_eq!(fetch_manifest(&trusted,&url("localhost","revision-large"),&query,&names,Instant::now()+TOTAL,&cancel).await,
                Err(TransportError::ResponseTooLarge));
            assert_eq!(fetch_page(&untrusted, &url("localhost", "valid"), Instant::now()+TOTAL, &cancel).await, Err(TransportError::Unavailable));
            assert_eq!(fetch_page(&trusted, &url("127.0.0.1", "valid"), Instant::now()+TOTAL, &cancel).await, Err(TransportError::Unavailable));
            for (path, expected) in [
                ("redirect", TransportError::HttpStatus(302)),
                ("wrong-type", TransportError::InvalidResponse),
                ("compressed", TransportError::InvalidResponse),
                ("large", TransportError::ResponseTooLarge),
                ("chunked", TransportError::ResponseTooLarge),
            ] {
                assert_eq!(fetch_page(&trusted, &url("localhost", path), Instant::now()+TOTAL, &cancel).await, Err(expected), "{path}");
            }
        });
    }
}
