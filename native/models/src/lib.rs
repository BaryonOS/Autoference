//! Read-only model catalogue adapters. Provider metadata is not qualified evidence.
#![forbid(unsafe_code)]
use serde_json::{json, Value};

pub mod custom_discovery;

const MAX_MODELS: usize = 256;
const MAX_BODY: usize = 2 * 1024 * 1024;

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Provider { Ollama, LmStudio, OpenAiCompatible }
impl Provider {
    pub fn id(self) -> &'static str {
        match self { Self::Ollama=>"ollama", Self::LmStudio=>"lm_studio", Self::OpenAiCompatible=>"openai_compatible" }
    }
}

fn label(value: &Value) -> Option<String> {
    let text=value.as_str()?;
    if text.is_empty() || text.chars().count()>256 || text.chars().any(char::is_control) {return None;}
    Some(text.to_owned())
}
fn size(value: &Value) -> Option<u64> {value.as_u64().filter(|n|*n>0 && *n<=9_007_199_254_740_991)}
fn context_tokens(value: &Value) -> Option<u64> {
    value.as_u64().filter(|n|*n>0 && *n<=u32::MAX as u64)
}
/// Preserve provider-reported numeric precision as a bounded display value.
/// Do not infer bit width from a model name or use this as a memory estimate.
fn bits_per_weight(value: &Value) -> Option<String> {
    let n=value.as_number()?;
    let bits=n.as_f64()?;
    (bits.is_finite() && bits>0.0 && bits<=64.0).then(||n.to_string())
}
fn digest(value: &Value) -> Option<String> {
    label(value).filter(|v|v.len()==64 && v.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)))
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ModelHint {
    pub provider: Provider,
    pub name: String,
    pub size_bytes: Option<u64>,
    pub architecture: Option<String>,
    pub quantization: Option<String>,
    pub format: Option<String>,
    pub kind: &'static str,
    pub loaded: Option<bool>,
    pub revision: Option<String>,
    pub parameters_reported: Option<String>,
    pub max_context_tokens: Option<u64>,
    pub bits_per_weight_reported: Option<String>,
    pub vision_reported: Option<bool>,
    pub tool_use_reported: Option<bool>,
}
impl ModelHint {
    pub fn to_json(&self) -> Value {
        json!({"provider":self.provider.id(),"name":self.name,"size_bytes":self.size_bytes,
            "architecture":self.architecture,"quantization":self.quantization,
            "format":self.format,"kind":self.kind,"loaded":self.loaded,
            "revision_reported":self.revision.is_some(),"compatibility":"not_verified",
            "characteristics_source":"provider_reported",
            "parameters_reported":self.parameters_reported,"max_context_tokens":self.max_context_tokens,
            "bits_per_weight_reported":self.bits_per_weight_reported,
            "vision_reported":self.vision_reported,"tool_use_reported":self.tool_use_reported})
    }
}

#[derive(Clone, Debug)]
pub struct Inventory {
    pub provider: Provider,
    pub state: &'static str,
    pub models: Vec<ModelHint>,
    pub truncated: bool,
}
impl Inventory {
    fn unavailable(provider:Provider,state:&'static str)->Self {
        Self{provider,state,models:Vec::new(),truncated:false}
    }
    pub fn to_json(&self)->Value {
        json!({"provider":self.provider.id(),"state":self.state,"truncated":self.truncated,
            "models":self.models.iter().map(ModelHint::to_json).collect::<Vec<_>>(),
            "manageability":"not_verified","optimization":"not_verified"})
    }
}

fn list<'a>(value:&'a Value,key:&str)->Option<&'a Vec<Value>> {value.get(key)?.as_array()}

pub fn parse_ollama(tags:&Value,running:Option<&Value>)->Option<Inventory> {
    let entries=list(tags,"models")?;
    let running=running.and_then(|v|list(v,"models")).filter(|v|v.len()<=MAX_MODELS);
    let running_valid=running.filter(|v|v.iter().all(|m|digest(&m["digest"]).is_some()));
    let mut result=Inventory::unavailable(Provider::Ollama,"metadata_responded");
    result.truncated=entries.len()>MAX_MODELS;
    for item in entries.iter().take(MAX_MODELS) {
        let Some(name)=label(&item["name"]).or_else(||label(&item["model"])) else {
            result.truncated=true;continue;
        };
        let revision=digest(&item["digest"]);
        let loaded=revision.as_ref().and_then(|d|running_valid.map(|v|v.iter().any(|m|digest(&m["digest"]).as_ref()==Some(d))));
        result.models.push(ModelHint {provider:Provider::Ollama,name,size_bytes:size(&item["size"]),
            architecture:label(&item["details"]["family"]),quantization:label(&item["details"]["quantization_level"]),
            format:label(&item["details"]["format"]),kind:"unknown",loaded,revision,
            parameters_reported:label(&item["details"]["parameter_size"]),max_context_tokens:None,
            bits_per_weight_reported:None,vision_reported:None,tool_use_reported:None});
    }
    Some(result)
}

pub fn parse_lm_studio(value:&Value)->Option<Inventory> {
    let entries=list(value,"models")?;
    let mut result=Inventory::unavailable(Provider::LmStudio,"metadata_responded");
    result.truncated=entries.len()>MAX_MODELS;
    for item in entries.iter().take(MAX_MODELS) {
        let Some(name)=label(&item["key"]) else {result.truncated=true;continue;};
        let kind=match item["type"].as_str() {
            Some("llm")=>"llm",Some("embedding")=>"embedding",Some("decision")=>"decision",_=>"unknown"
        };
        result.models.push(ModelHint {provider:Provider::LmStudio,name,size_bytes:size(&item["size_bytes"]),
            architecture:label(&item["architecture"]),quantization:label(&item["quantization"]["name"]),
            format:label(&item["format"]).filter(|s|matches!(s.as_str(),"gguf"|"mlx")),kind,
            loaded:item["loaded_instances"].as_array().map(|a|!a.is_empty()),revision:None,
            parameters_reported:label(&item["params_string"]),max_context_tokens:context_tokens(&item["max_context_length"]),
            bits_per_weight_reported:bits_per_weight(&item["quantization"]["bits_per_weight"]),
            vision_reported:if kind=="llm" {item["capabilities"]["vision"].as_bool()} else {None},
            tool_use_reported:if kind=="llm" {item["capabilities"]["trained_for_tool_use"].as_bool()} else {None}});
    }
    Some(result)
}

/// Generic model-list response. It does not identify llama.cpp or establish
/// that the server is local rather than forwarding inference elsewhere.
pub fn parse_openai_compatible(value:&Value)->Option<Inventory> {
    if value["object"].as_str()!=Some("list") {return None;}
    let entries=list(value,"data")?;
    let mut result=Inventory::unavailable(Provider::OpenAiCompatible,"metadata_responded");
    result.truncated=entries.len()>MAX_MODELS;
    for item in entries.iter().take(MAX_MODELS) {
        if item["object"].as_str()!=Some("model") {result.truncated=true;continue;}
        let Some(name)=label(&item["id"]) else {result.truncated=true;continue;};
        result.models.push(ModelHint {provider:Provider::OpenAiCompatible,name,size_bytes:None,
            architecture:None,quantization:None,format:None,kind:"unknown",loaded:None,revision:None,
            parameters_reported:None,max_context_tokens:None,bits_per_weight_reported:None,
            vision_reported:None,tool_use_reported:None});
    }
    Some(result)
}

/// Normalized public Hub metadata. Network use and download are separate
/// authorization boundaries; this parser never follows URLs or fetches files.
pub fn parse_hub_metadata(value:&Value)->Option<Value> {
    let id=label(&value["id"])?;
    if id.split('/').count()!=2 || id.split('/').any(|s|s.is_empty()||s=="."||s==".."||
        !s.bytes().all(|b|b.is_ascii_alphanumeric()||matches!(b,b'-'|b'_'|b'.'))) {return None;}
    let revision=label(&value["sha"]).filter(|s|s.len()==40 && s.bytes().all(|b|b.is_ascii_digit()||(b'a'..=b'f').contains(&b)));
    let task=label(&value["pipeline_tag"]);
    Some(json!({"provider":"hugging_face","id":id,"revision":revision,"task":task,
        "gated":value.get("gated").cloned().filter(|v|v.is_boolean()||matches!(v.as_str(),Some("auto"|"manual"))),
        "download_authorized":false,"compatibility":"not_verified"}))
}

#[cfg(any(target_os="linux",target_os="windows",target_os="macos"))]
mod desktop {
    use super::*;
    use reqwest::blocking::Client;
    use std::{io::Read,time::Duration};

    fn client()->Result<Client,reqwest::Error> {
        Client::builder().no_proxy().redirect(reqwest::redirect::Policy::none())
            .referer(false).connect_timeout(Duration::from_millis(650))
            .timeout(Duration::from_secs(2)).build()
    }
    fn get(client:&Client,url:&str)->Result<Value,&'static str> {
        let response=client.get(url).header("Accept","application/json").send().map_err(|_|"unavailable")?;
        if matches!(response.status().as_u16(),401|403) {return Err("authentication_required");}
        if response.status().as_u16()!=200 {return Err("unavailable");}
        if response.content_length().is_some_and(|n|n>MAX_BODY as u64) {return Err("invalid_response");}
        let mut bytes=Vec::new();
        response.take((MAX_BODY+1) as u64).read_to_end(&mut bytes).map_err(|_|"unavailable")?;
        if bytes.len()>MAX_BODY {return Err("invalid_response");}
        serde_json::from_slice(&bytes).map_err(|_|"invalid_response")
    }

    fn inspect_at(client:&Client,provider:Provider,address:std::net::SocketAddr)->Inventory {
        // Only fixed metadata paths, an already validated numeric loopback
        // endpoint, no redirects/proxy/credentials or arbitrary URLs.
        let base=format!("http://{address}");
        match provider {
            Provider::Ollama=>match get(client,&format!("{base}/api/tags")) {
                Ok(tags)=> {
                    let running=get(client,&format!("{base}/api/ps")).ok();
                    parse_ollama(&tags,running.as_ref()).unwrap_or_else(||Inventory::unavailable(provider,"invalid_response"))
                }
                Err(state)=>Inventory::unavailable(provider,state)
            },
            Provider::LmStudio=>match get(client,&format!("{base}/api/v1/models")) {
                Ok(data)=>parse_lm_studio(&data).unwrap_or_else(||Inventory::unavailable(provider,"invalid_response")),
                Err(state)=>Inventory::unavailable(provider,state)
            },
            Provider::OpenAiCompatible=>match get(client,&format!("{base}/v1/models")) {
                Ok(data)=>parse_openai_compatible(&data).unwrap_or_else(||Inventory::unavailable(provider,"invalid_response")),
                Err(state)=>Inventory::unavailable(provider,state)
            },
        }
    }

    pub(super) fn inspect_custom(provider:Provider,address:std::net::SocketAddr)->Inventory {
        if !custom_discovery::allowed_endpoint(address) {
            return Inventory::unavailable(provider,"unavailable");
        }
        let Ok(client)=client() else {
            return Inventory::unavailable(provider,"unavailable");
        };
        inspect_at(&client,provider,address)
    }

    pub fn inspect()->Vec<Inventory> {
        let providers=[(Provider::Ollama,11434),(Provider::LmStudio,1234),(Provider::OpenAiCompatible,8080)];
        let Ok(client)=client() else {
            return providers.into_iter().map(|(p,_)|Inventory::unavailable(p,"unavailable")).collect();
        };
        providers.into_iter().map(|(provider,port)|
            inspect_at(&client,provider,std::net::SocketAddr::from(([127,0,0,1],port)))).collect()
    }
    #[cfg(test)]
    mod tests {
        use super::*;
        use std::{io::{Read,Write},net::TcpListener,thread};
        #[test]
        fn refuses_redirects_and_oversized_responses() {
            for response in [
                "HTTP/1.1 302 Found\r\nLocation: http://127.0.0.1:1/\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_owned(),
                format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",MAX_BODY+1),
            ] {
                let listener=TcpListener::bind("127.0.0.1:0").unwrap();
                let url=format!("http://{}/fixture",listener.local_addr().unwrap());
                let worker=thread::spawn(move||{
                    let (mut socket,_)=listener.accept().unwrap();
                    socket.set_read_timeout(Some(Duration::from_secs(2))).unwrap();
                    // TCP may split even the request line. Force short reads and
                    // drain the bounded headers before closing the Windows socket.
                    let mut reader=std::io::BufReader::with_capacity(8, (&socket).take(2048));
                    let mut request=Vec::new();
                    while !request.ends_with(b"\r\n\r\n") {
                        assert!(std::io::BufRead::read_until(&mut reader,b'\n',&mut request).unwrap()>0);
                    }
                    assert!(request.starts_with(b"GET /fixture "));
                    socket.write_all(response.as_bytes()).unwrap();
                });
                assert!(get(&client().unwrap(),&url).is_err());
                worker.join().unwrap();
            }
        }
    }
}

pub fn inspect_local_services()->Vec<Inventory> {
    #[cfg(any(target_os="linux",target_os="windows",target_os="macos"))]
    {desktop::inspect()}
    #[cfg(not(any(target_os="linux",target_os="windows",target_os="macos")))]
    {Vec::new()}
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ollama_distinguishes_loaded_from_unknown_and_omits_raw_metadata() {
        let revision="a".repeat(64);
        let tags=json!({"models":[{"name":"fixture","size":12345,"digest":revision,
            "details":{"family":"fixture","format":"gguf","quantization_level":"Q4_K_M"},
            "private_path":"/private/path"}]});
        let running=json!({"models":[{"digest":revision}]});
        let a=parse_ollama(&tags,Some(&running)).unwrap();
        assert_eq!(a.models[0].loaded,Some(true));
        assert_eq!(parse_ollama(&tags,None).unwrap().models[0].loaded,None);
        assert_eq!(parse_ollama(&tags,Some(&json!({"models":[]}))).unwrap().models[0].loaded,Some(false));
        assert!(!a.to_json().to_string().contains("/private/path"));
        assert!(parse_ollama(&json!({"data":[]}),None).is_none());
    }
    #[test]
    fn lm_and_generic_preserve_unknown_compatibility() {
        let lm=parse_lm_studio(&json!({"models":[{"key":"fixture","type":"embedding","size_bytes":100,
            "loaded_instances":[]}]})).unwrap();
        assert_eq!(lm.models[0].kind,"embedding");
        assert_eq!(lm.models[0].loaded,Some(false));
        let generic=parse_openai_compatible(&json!({"object":"list","data":[{"object":"model","id":"fixture"}]})).unwrap();
        assert_eq!(generic.models[0].loaded,None);
        assert_eq!(generic.models[0].size_bytes,None);
        assert_eq!(generic.models[0].to_json()["compatibility"],"not_verified");
    }
    #[test]
    fn documented_reported_characteristics_never_become_qualified_evidence() {
        let ollama=parse_ollama(&json!({"models":[{"name":"fixture","size":100,
            "details":{"parameter_size":"26B-A4B","format":"gguf","quantization_level":"Q4_K_M"},
            "max_context_length":999,"capabilities":{"vision":true}}]}),None).unwrap();
        let o=&ollama.models[0];
        assert_eq!(o.parameters_reported.as_deref(),Some("26B-A4B"));
        assert_eq!(o.max_context_tokens,None);
        assert_eq!(o.vision_reported,None);
        let lm=parse_lm_studio(&json!({"models":[{
            "key":"fixture","type":"llm","format":"gguf","params_string":"26B-A4B",
            "quantization":{"name":"Q4_K_M","bits_per_weight":4.5},"max_context_length":262144,
            "capabilities":{"vision":true,"trained_for_tool_use":false},
            "loaded_instances":[{"id":"private-id","config":{"context_length":4096}}],
            "description":"private description","path":"/private/path"
        }]})).unwrap();
        let m=&lm.models[0];
        assert_eq!(m.max_context_tokens,Some(262144));
        assert_eq!(m.bits_per_weight_reported.as_deref(),Some("4.5"));
        assert_eq!(m.vision_reported,Some(true));
        assert_eq!(m.tool_use_reported,Some(false));
        assert_eq!(m.format.as_deref(),Some("gguf"));
        assert_eq!(m.to_json()["characteristics_source"],"provider_reported");
        assert_eq!(m.to_json()["compatibility"],"not_verified");
        let text=lm.to_json().to_string();
        for secret in ["private-id","private description","/private/path","4096"] {
            assert!(!text.contains(secret));
        }
    }

    #[test]
    fn malformed_optional_fields_stay_unknown_and_embedding_capabilities_are_not_assumed() {
        let lm=parse_lm_studio(&json!({"models":[
            {"key":"invalid","type":"llm","size_bytes":9007199254740992u64,"format":"unexpected",
             "params_string":"bad\nlabel","max_context_length":0,
             "quantization":{"bits_per_weight":-2},"capabilities":{"vision":"true","trained_for_tool_use":1}},
            {"key":"embedding","type":"embedding","max_context_length":2048,
             "capabilities":{"vision":true,"trained_for_tool_use":true}}
        ]})).unwrap();
        let m=&lm.models[0];
        assert_eq!(m.size_bytes,None);
        assert_eq!(m.format,None);
        assert_eq!(m.parameters_reported,None);
        assert_eq!(m.max_context_tokens,None);
        assert_eq!(m.bits_per_weight_reported,None);
        assert_eq!(m.vision_reported,None);
        assert_eq!(m.tool_use_reported,None);
        assert_eq!(lm.models[1].vision_reported,None);
        assert_eq!(lm.models[1].tool_use_reported,None);
    }

    #[test]
    fn hub_never_confuses_catalogue_metadata_with_download_permission() {
        assert!(parse_hub_metadata(&json!({"id":"../unsafe"})).is_none());
        let model=parse_hub_metadata(&json!({"id":"example/fixture","sha":"a".repeat(40),
            "pipeline_tag":"text-generation","gated":false})).unwrap();
        assert_eq!(model["download_authorized"],false);
        assert_eq!(model["compatibility"],"not_verified");
    }
}

pub mod catalogue;

#[cfg(any(target_os = "linux", target_os = "windows", target_os = "macos"))]
pub mod catalogue_https;

pub mod model_staging;
pub mod hub_artifacts;

pub mod shortlist;
