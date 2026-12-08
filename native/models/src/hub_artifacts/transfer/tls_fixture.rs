//! Isolated TLS wire fixtures only. No public artifact download path.
//! Reuses the existing test CA/server. Every request is to loopback and
//! redirect responses are inspected, never followed by this test harness.
use super::{BodyExpectation,PolicyError,RequestPolicy};
use super::body::BoundedBody;
use crate::model_staging::{stage_artifact,ArtifactSpec,ArtifactTicket,PinnedModelManifest,
    ResumeCheckpoint,StagingMode,StorageBudget};
use reqwest::{blocking::{Client,ClientBuilder,Response},header::{ACCEPT,ACCEPT_ENCODING,RANGE},StatusCode};
use std::{fs::{self,OpenOptions},io::{Read,Write},path::PathBuf,sync::atomic::AtomicBool,time::{Duration,Instant,SystemTime,UNIX_EPOCH}};
const TOTAL:Duration=Duration::from_secs(8);
const HELLO:&str="2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
const HE:&str="372f7e2fd2d01ce2a1d71dc072acbba4c6fd25a1087cd7f153f4ec0ce37e1ede";

fn builder()->ClientBuilder {
    Client::builder().tls_backend_native().tls_version_min(reqwest::tls::Version::TLS_1_2)
        .https_only(true).no_proxy().redirect(reqwest::redirect::Policy::none())
        .retry(reqwest::retry::never()).referer(false).no_gzip().no_brotli().no_deflate().no_zstd()
        .http1_only().http1_max_headers(32).pool_max_idle_per_host(0)
        .connect_timeout(Duration::from_secs(3)).timeout(Duration::from_secs(3))
}
fn ticket()->ArtifactTicket {
    PinnedModelManifest::new("fixture/model".into(),"a".repeat(40),
        vec![ArtifactSpec{filename:"model.gguf".into(),bytes:5,expected_sha256:HELLO.into()}])
        .unwrap().authorize(true,StorageBudget{free_bytes:Some(5),reserve_bytes:0,
            authorized_additional_bytes:5}).unwrap().into_tickets().pop().unwrap()
}
fn request(client:&Client,url:&str,policy:&RequestPolicy)->Result<Response,reqwest::Error>{
    // Only the test controls this URL; production must use request_url()
    // and never accept a renderer-supplied endpoint or fixture trust root.
    let mut req=client.get(url).header(ACCEPT,"application/octet-stream").header(ACCEPT_ENCODING,"identity");
    if let Some(range)=policy.range_header(){req=req.header(RANGE,range);}
    req.send()
}
fn expect(response:&Response,policy:&RequestPolicy)->Result<BodyExpectation,PolicyError> {
    policy.validate_body(response.status(),response.headers())
}
struct Fixture(PathBuf);
impl Fixture {
    fn new()->Self {
        let p=std::env::temp_dir().join(format!("autoference-artifact-tls-{}-{}",
            std::process::id(),SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&p).unwrap();
        Self(p)
    }
}
impl Drop for Fixture {fn drop(&mut self){let _=fs::remove_dir_all(&self.0);}}

#[test]
#[ignore = "requires isolated catalogue TLS fixture harness; no public network"]
fn verifies_artifact_loopback_tls_range_redirect_and_readback() {
    let ca=fs::read(std::env::var_os("AUTOFERENCE_CATALOGUE_TLS_CA").unwrap()).unwrap();
    let port:u16=std::env::var("AUTOFERENCE_CATALOGUE_TLS_PORT").unwrap().parse().unwrap();
    assert!(port>0);
    let trusted=builder().tls_certs_only([reqwest::Certificate::from_pem(&ca).unwrap()]).build().unwrap();
    let untrusted=builder().build().unwrap();
    let url=|host:&str,path:&str|format!("https://{host}:{port}/{path}");
    let cancel=AtomicBool::new(false);
    let policy=RequestPolicy::from_ticket(&ticket(),0).unwrap();
    assert!(request(&untrusted,&url("localhost","artifact-valid"),&policy).is_err());
    assert!(request(&trusted,&url("127.0.0.1","artifact-valid"),&policy).is_err());
    for (offset,route,prefix) in [(0,"artifact-valid",b"".as_slice()),(2,"artifact-resume",b"he".as_slice())] {
        let t=ticket();
        let policy=RequestPolicy::from_ticket(&t,offset).unwrap();
        let response=request(&trusted,&url("localhost",route),&policy).unwrap();
        let expected=expect(&response,&policy).unwrap();
        let until=Instant::now()+TOTAL;
        let mut body=BoundedBody::new(response,expected,until,&cancel).unwrap();
        let f=Fixture::new();
        let mut file=OpenOptions::new().create_new(true).read(true).write(true).open(f.0.join("stage")).unwrap();
        file.write_all(prefix).unwrap();
        file.sync_all().unwrap();
        let mode=if offset==0 {StagingMode::Fresh} else {StagingMode::Resume(ResumeCheckpoint{
            plan_sha256:t.plan_sha256().into(),repository:t.repository().into(),revision:t.revision().into(),
            spec:t.spec().clone(),offset,prefix_sha256:HE.into(),
        })};
        let verified=stage_artifact(t,file,&mut body,mode,until,&cancel,|_,_|{}).unwrap();
        assert_eq!(verified.spec().expected_sha256,HELLO);
        let mut bytes=Vec::new();
        verified.into_file().read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes,b"hello");
    }
    let mut resume=RequestPolicy::from_ticket(&ticket(),2).unwrap();
    for route in ["artifact-range-mismatch","artifact-ignore-range","artifact-wrong-mime","artifact-compressed"] {
        let response=request(&trusted,&url("localhost",route),&resume).unwrap();
        assert!(expect(&response,&resume).is_err(),"{route}");
    }
    let response=request(&trusted,&url("localhost","artifact-denied-redirect"),&resume).unwrap();
    assert_eq!(response.status(),StatusCode::FOUND);
    assert!(resume.follow_redirect(response.status(),response.headers()).is_err());
    let response=request(&trusted,&url("localhost","artifact-redirect"),&resume).unwrap();
    assert_eq!(response.status(),StatusCode::FOUND);
    resume.follow_redirect(response.status(),response.headers()).unwrap();
    assert_eq!(resume.range_header().as_deref(),Some("bytes=2-"));
    // The verified synthetic Location is never contacted.
    let response=request(&trusted,&url("localhost","artifact-short"),&policy).unwrap();
    let expected=expect(&response,&policy).unwrap();
    let mut body=BoundedBody::new(response,expected,Instant::now()+TOTAL,&cancel).unwrap();
    let mut bytes=Vec::new();
    assert!(body.read_to_end(&mut bytes).is_err());
    assert!(bytes.len()<5);
}
