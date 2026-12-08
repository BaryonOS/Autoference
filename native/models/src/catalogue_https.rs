//! Explicitly authorized, bounded public catalogue HTTPS transport.
//! No Tauri command, startup request, authentication, download or research traffic.
use crate::catalogue::{parse_public_hub_page, AuthorizedHubRequest, CatalogueError, HubCataloguePage, MAX_CATALOGUE_BYTES};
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

fn validate_headers(status: StatusCode, headers: &HeaderMap, length: Option<u64>) -> Result<(), TransportError> {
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
    if length.is_some_and(|n| n > MAX_CATALOGUE_BYTES as u64) {
        return Err(TransportError::ResponseTooLarge);
    }
    Ok(())
}

fn append_chunk(body: &mut Vec<u8>, chunk: &[u8]) -> Result<(), TransportError> {
    let n = body.len().checked_add(chunk.len()).ok_or(TransportError::ResponseTooLarge)?;
    if n > MAX_CATALOGUE_BYTES {
        return Err(TransportError::ResponseTooLarge);
    }
    body.extend_from_slice(chunk);
    Ok(())
}

// The only production caller of this helper supplies the closed C4 URL.
// Tests use private loopback endpoints and a fixture CA, never public network.
async fn fetch_page(client: &Client, url: &str, deadline: Instant, cancel: &AtomicBool) -> Result<HubCataloguePage, TransportError> {
    check(deadline, cancel)?;
    let result = client.get(url)
        .header(ACCEPT, "application/json")
        .header(ACCEPT_ENCODING, "identity")
        .send().await;
    check(deadline, cancel)?;
    let mut response = result.map_err(transport_error)?;
    let length = response.content_length();
    validate_headers(response.status(), response.headers(), length)?;
    let mut body = Vec::new();
    loop {
        check(deadline, cancel)?;
        let result = response.chunk().await;
        check(deadline, cancel)?;
        let Some(chunk) = result.map_err(transport_error)? else { break; };
        append_chunk(&mut body, &chunk)?;
    }
    if length.is_some_and(|n| n != body.len() as u64) {
        return Err(TransportError::InvalidResponse);
    }
    let page = parse_public_hub_page(&body).map_err(TransportError::Catalogue)?;
    check(deadline, cancel)?;
    Ok(page)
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
        assert_eq!(validate_headers(StatusCode::OK, &headers, None), Err(TransportError::InvalidResponse));
        headers.insert(CONTENT_TYPE, HeaderValue::from_static("application/json; charset=utf-8"));
        assert_eq!(validate_headers(StatusCode::FOUND, &headers, None), Err(TransportError::HttpStatus(302)));
        assert_eq!(validate_headers(StatusCode::TOO_MANY_REQUESTS, &headers, None), Err(TransportError::HttpStatus(429)));
        assert_eq!(validate_headers(StatusCode::OK, &headers, Some(MAX_CATALOGUE_BYTES as u64 + 1)), Err(TransportError::ResponseTooLarge));
        assert_eq!(validate_headers(StatusCode::OK, &headers, Some(2)), Ok(()));
        headers.insert(CONTENT_ENCODING, HeaderValue::from_static("gzip"));
        assert_eq!(validate_headers(StatusCode::OK, &headers, None), Err(TransportError::InvalidResponse));
        headers.remove(CONTENT_ENCODING);
        headers.append(CONTENT_TYPE, HeaderValue::from_static("text/html"));
        assert_eq!(validate_headers(StatusCode::OK, &headers, None), Err(TransportError::InvalidResponse));
    }

    #[test]
    fn streamed_byte_limit_never_extends_beyond_budget() {
        let mut body = vec![0; MAX_CATALOGUE_BYTES - 1];
        assert_eq!(append_chunk(&mut body, &[0]), Ok(()));
        assert_eq!(append_chunk(&mut body, &[1]), Err(TransportError::ResponseTooLarge));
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
