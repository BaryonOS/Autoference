//! Isolated TLS wire fixtures only. No public requests.
//! Reuses the existing test CA/server. Every request is to loopback and
//! redirect responses are inspected, never followed by this test harness.
use super::{BodyExpectation,PolicyError,RequestPolicy};
use super::body::BoundedBody;
use crate::model_staging::{stage_artifact,ArtifactSpec,ArtifactTicket,PinnedModelManifest,
    ResumeCheckpoint,StagingMode,StorageBudget};
use reqwest::{blocking::{Client,ClientBuilder,Response},StatusCode};
use std::{fs::{self,OpenOptions},io::{Read,Write},path::PathBuf,sync::atomic::AtomicBool,time::{Duration,Instant,SystemTime,UNIX_EPOCH}};
const TOTAL:Duration=Duration::from_secs(8);
const HELLO:&str="2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
const HE:&str="372f7e2fd2d01ce2a1d71dc072acbba4c6fd25a1087cd7f153f4ec0ce37e1ede";

fn builder()->ClientBuilder {
    super::client_builder(Duration::from_secs(3))
}
fn ticket()->ArtifactTicket {
    PinnedModelManifest::new("fixture/model".into(),"a".repeat(40),
        vec![ArtifactSpec{filename:"model.gguf".into(),bytes:5,expected_sha256:HELLO.into()}])
        .unwrap().authorize(true,StorageBudget{free_bytes:Some(5),reserve_bytes:0,
            authorized_additional_bytes:5}).unwrap().into_tickets().pop().unwrap()
}
fn request(client:&Client,url:&str,policy:&RequestPolicy)->Result<Response,super::RequestFailure>{
    // Only the test controls this URL; production must use request_url()
    // and never accept a renderer-supplied endpoint or fixture trust root.
    let mut local=policy.clone();
    local.url=url.parse().unwrap();
    super::send(client,&local)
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
    let failure=request(&untrusted,&url("localhost","artifact-valid?test=fixture-only"),&policy)
        .err().expect("untrusted CA must fail");
    let diagnostic=format!("{failure:?}");
    assert!(!diagnostic.contains("fixture-only") && !diagnostic.contains("localhost"));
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
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    journaled_requests(&trusted, &untrusted, |route|url("localhost",route));
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    journaled_split(&trusted, |route|url("localhost",route));
    #[cfg(any(target_os = "linux", target_os = "macos"))]
    journaled_timeouts(&ca, |route|url("localhost",route));
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn journaled_split(trusted:&Client, url:impl Fn(&str)->String) {
    use super::journaled::{download_set,download_set_with,transfer_with,PartAction::*,SetTransferError,TransferError};
    use crate::model_staging::{owned::journaled::JournaledQuarantine,StageError};
    use std::os::unix::fs::PermissionsExt;

    let f=Fixture::new();
    fs::set_permissions(&f.0,fs::Permissions::from_mode(0o700)).unwrap();
    let cancel=AtomicBool::new(false);
    let until=Instant::now()+TOTAL;
    let manifest=PinnedModelManifest::new("fixture/model".into(),"a".repeat(40),vec![
        ArtifactSpec{filename:"fixture-00002-of-00002.gguf".into(),bytes:178,
            expected_sha256:"a126f04c601afd8430f3f0ad3af1db9a89ca91f0d27a300b80a4d1dde13f87af".into()},
        ArtifactSpec{filename:"fixture-00001-of-00002.gguf".into(),bytes:306,
            expected_sha256:"3746e1b4d490f461e9450bd9f533d7a418720d622e8a4baf714762f0f7201e96".into()},
    ]).unwrap();
    let plan=||manifest.clone().authorize(true,StorageBudget{
        free_bytes:Some(484),reserve_bytes:0,authorized_additional_bytes:484}).unwrap();
    let first=JournaledQuarantine::provision(&f.0).unwrap();
    let mut started=0;
    let result=download_set_with(&first,plan(),&[Fresh,Fresh],true,until,&cancel,|_,_|{},|stage,report|{
        started+=1;
        if started==2 {
            assert_eq!(stage.stage_fixture_prefix(b"GG",until,&cancel).err(),Some(StageError::SourceTooShort.into()));
            return Err(TransferError::Transport);
        }
        transfer_with(stage,until,&cancel,report,|policy,_|{
            assert!(policy.request_url().path().ends_with("fixture-00001-of-00002.gguf"));
            assert_eq!(policy.range_header(),None);
            request(trusted,&url("artifact-first"),policy)
        })
    });
    assert_eq!(result.err(),Some(SetTransferError::Transfer(TransferError::Transport)));
    assert_eq!(started,2);
    drop(first);

    let owner=JournaledQuarantine::provision(&f.0).unwrap();
    let mut progress=Vec::new();
    let mut requests=0;
    let observed=download_set_with(&owner,plan(),&[ReuseVerified,Resume],true,until,&cancel,
        |done,total|progress.push((done,total)),|stage,report|{
            transfer_with(stage,until,&cancel,report,|policy,_|{
                requests+=1;
                assert!(policy.request_url().path().ends_with("fixture-00002-of-00002.gguf"));
                assert_eq!(policy.range_header().as_deref(),Some("bytes=2-"));
                request(trusted,&url("artifact-second"),policy)
            })
        }).unwrap();
    assert_eq!(requests,1);
    assert_eq!(progress,[(306,484),(308,484),(484,484)]);
    let original=observed.key().clone();
    drop(observed);
    let reopened=download_set(&owner,plan(),&[ReuseVerified,ReuseVerified],true,until,&cancel,|_,_|{}).unwrap();
    assert_eq!(reopened.key(),&original);
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn journaled_requests(trusted:&Client, untrusted:&Client, url:impl Fn(&str)->String) {
    use super::journaled::{download_stage,transfer_with,TransferError};
    use crate::model_staging::{owned::journaled::JournaledQuarantine,StageError};
    use std::{os::unix::fs::PermissionsExt,sync::atomic::Ordering};

    let cancel=AtomicBool::new(false);
    let until=Instant::now()+TOTAL;
    for offset in [0,2] {
        let f=Fixture::new();
        fs::set_permissions(&f.0,fs::Permissions::from_mode(0o700)).unwrap();
        let owner=JournaledQuarantine::provision(&f.0).unwrap();
        let initial=owner.begin(ticket(),until,&cancel).unwrap();
        if offset==0 {
            let result=transfer_with(initial,until,&cancel,|_,_|{},|policy,_|
                request(trusted,&url("artifact-short"),policy));
            assert_eq!(result.err(),Some(TransferError::Transport));
            assert!(owner.resume(ticket(),until,&cancel).is_err());
            let tail=owner.prepare_pending_tail(ticket(),until,&cancel).unwrap();
            assert_eq!((tail.resume_offset(),tail.discarded_bytes()),(0,2));
            assert!(tail.confirm(false,until,&cancel).is_err());
            let tail=owner.prepare_pending_tail(ticket(),until,&cancel).unwrap();
            let recovered=tail.confirm(true,until,&cancel).unwrap();
            let result=transfer_with(recovered,until,&cancel,|_,_|panic!(),|policy,_|
                request(untrusted,&url("artifact-valid"),policy));
            assert_eq!(result.err(),Some(TransferError::Transport));
        } else {
            assert_eq!(initial.stage_fixture_prefix(b"he",until,&cancel).err(),
                Some(StageError::SourceTooShort.into()));
        }
        let resume=|| {
            let stage=owner.resume(ticket(),until,&cancel).unwrap();
            assert_eq!(stage.offset(),offset);
            stage
        };
        assert_eq!(download_stage(resume(),Instant::now(),&cancel,|_,_|panic!()).err(),
            Some(TransferError::Deadline));
        assert_eq!(download_stage(resume(),until,&AtomicBool::new(true),|_,_|panic!()).err(),
            Some(TransferError::Cancelled));
        if offset>0 {
            for (route,error) in [("artifact-denied-redirect",PolicyError::RedirectDenied),
                                  ("artifact-ignore-range",PolicyError::HttpStatus(200)),
                                  ("artifact-range-mismatch",PolicyError::RangeMismatch)] {
                let result=transfer_with(resume(),until,&cancel,|_,_|panic!(),|policy,_| {
                    assert_eq!(policy.request_url().host_str(),Some("huggingface.co"));
                    request(trusted,&url(route),policy)
                });
                assert_eq!(result.err(),Some(TransferError::Policy(error)));
            }
            let result=transfer_with(resume(),until,&cancel,|_,_|panic!(),|policy,_| {
                let response=request(trusted,&url("artifact-redirect"),policy)?;
                cancel.store(true,Ordering::Release);
                Ok(response)
            });
            assert_eq!(result.err(),Some(TransferError::Cancelled));
            cancel.store(false,Ordering::Release);
        }
        let mut progress=Vec::new();
        let mut hops=0;
        let until=Instant::now()+Duration::from_secs(4);
        let mut available=Duration::from_secs(4);
        let staged=transfer_with(resume(),until,&cancel,|n,total|progress.push((n,total)),|policy,wait| {
            assert!(wait<=available, "redirect reused time already spent on an earlier hop");
            let (host,route)=match (offset,hops) {
                (0,0)=>("huggingface.co","artifact-valid"),
                (2,0)=>("huggingface.co","artifact-redirect"),
                (2,1)=>("cdn-lfs-us-1.hf.co","artifact-resume"),
                _=>panic!("unexpected request"),
            };
            assert_eq!(policy.request_url().host_str(),Some(host));
            hops+=1;
            let response=request(trusted,&url(route),policy)?;
            available=until.saturating_duration_since(Instant::now());
            Ok(response)
        }).unwrap();
        assert_eq!(progress,[(offset,5),(5,5)]);
        let mut bytes=Vec::new();
        staged.into_file().read_to_end(&mut bytes).unwrap();
        assert_eq!(bytes,b"hello");
        assert!(matches!(owner.resume(ticket(),until,&cancel),
            Err(crate::model_staging::owned::journaled::BindingError::RecoveryRequired)));
    }
}

#[cfg(any(target_os = "linux", target_os = "macos"))]
fn journaled_timeouts(ca:&[u8], url:impl Fn(&str)->String) {
    use super::journaled::{transfer_with,TransferError};
    use crate::model_staging::owned::journaled::JournaledQuarantine;
    use std::os::unix::fs::PermissionsExt;

    let wait=Duration::from_millis(1500);
    let trusted=super::client_builder(wait)
        .tls_certs_only([reqwest::Certificate::from_pem(ca).unwrap()]).build().unwrap();
    let cancel=AtomicBool::new(false);
    for route in ["artifact-paced","artifact-stalled","artifact-resume"] {
        let f=Fixture::new();
        fs::set_permissions(&f.0,fs::Permissions::from_mode(0o700)).unwrap();
        let owner=JournaledQuarantine::provision(&f.0).unwrap();
        let until=Instant::now()+TOTAL;
        let stage=owner.begin(ticket(),until,&cancel).unwrap();
        let stage=if route=="artifact-resume" {
            assert!(stage.stage_fixture_prefix(b"xx",until,&cancel).is_err());
            owner.resume(ticket(),until,&cancel).unwrap()
        } else { stage };
        let start=Instant::now();
        let result=transfer_with(stage,until,&cancel,|_,_|{},|policy,_|
            request(&trusted,&url(route),policy));
        if route=="artifact-paced" {
            assert_eq!(result.unwrap().spec().expected_sha256,HELLO);
            assert!(start.elapsed()>wait);
        } else if route=="artifact-stalled" {
            assert_eq!(result.err(),Some(TransferError::Transport));
            let tail=owner.prepare_pending_tail(ticket(),until,&cancel).unwrap();
            assert_eq!(tail.discarded_bytes(),1);
        } else {
            let mismatch=crate::model_staging::StageError::HashMismatch.into();
            assert_eq!(result.err(),Some(TransferError::Staging(mismatch)));
            assert_eq!(owner.recover_complete(ticket(),until,&cancel).err(),Some(mismatch));
        }
    }
}
