//! Fixed adapter.py v6 checks. Only the verdict leaves this module.
use super::super::stream::Object;
use serde::Deserialize;
use serde_json::{json, Value};

pub(super) const NAMES: [&str; 7] = ["arithmetic", "instruction", "rust", "logic", "refactor", "recall", "tool_use"];

pub(super) fn request(index: usize) -> Vec<u8> {
    let prompt = match index {
        0 => "Calculate 137 * 19. Return only the integer, no explanation.".to_owned(),
        1 => "Return exactly this string, with no punctuation or quotes: QUARTZ-739".to_owned(),
        2 => "Return only a Rust function named twice that takes x: i32 and returns i32, with body x * 2. No Markdown.".to_owned(),
        3 => "All Daxes are Mips. No Mips are Rols. Can any Dax be a Rol? Return only NO or YES.".to_owned(),
        4 => "Refactor the Rust function fn positive(x: i32) -> bool { if x > 0 { true } else { false } } into a function with one Boolean expression. Return only the Rust function.".to_owned(),
        5 => {
            let filler = (0..160).map(|i| format!("Entry {i} records a normal observation of a weather instrument."))
                .collect::<Vec<_>>().join(" ");
            format!("The access code for this archive is NEBULA-4831. {filler}\nWhat is the access code? Return only the exact code.")
        }
        6 => "Call get_value with key alpha. Do not invent a result.".to_owned(),
        _ => return Vec::new(),
    };
    let mut body = json!({"messages":[{"role":"user","content":prompt}],
        "temperature":0,"seed":74123,"max_tokens":384});
    if index == 6 {
        body["tools"] = json!([{"type":"function","function":{"name":"get_value","description":"Get a value",
            "parameters":{"type":"object","properties":{"key":{"type":"string"}},"required":["key"]}}}]);
        body["tool_choice"] = json!("auto");
    } else {
        body["stream"] = json!(false);
    }
    body.to_string().into_bytes()
}

#[derive(Deserialize)]
struct Reply { choices: Vec<Object<Choice>>, usage: Option<Object<Usage>> }
#[derive(Deserialize)]
struct Usage { prompt_tokens: Option<u64> }
#[derive(Deserialize)]
struct Choice { message: Object<Message>, finish_reason: String }
#[derive(Deserialize)]
struct Message {
    #[serde(default, deserialize_with = "content")]
    content: Option<String>,
    tool_calls: Option<Vec<Object<Call>>>,
}

// An explicit null is an empty answer. A missing text field stays absent.
fn content<'de, D: serde::Deserializer<'de>>(input: D) -> Result<Option<String>, D::Error> {
    Ok(Some(Option::<String>::deserialize(input)?.unwrap_or_default()))
}

#[derive(Deserialize)]
struct Call { function: Object<Function> }
#[derive(Deserialize)]
struct Function { name: String, arguments: String }
#[derive(Deserialize)]
struct Arguments {
    key: Option<Value>,
    #[serde(flatten)]
    extra: serde_json::Map<String, Value>,
}

fn rust_answer(text: &str, name: &str, result: &str, op: &str, number: &str) -> bool {
    let text = text.strip_prefix("rust").unwrap_or(text).trim_start();
    let Some(mut tail) = text.strip_prefix("fn") else { return false };
    if tail.trim_start() == tail { return false; }
    for token in [name, "(", "x", ":", "i32", ")", "->", result, "{", "x", op, number, "}"] {
        let Some(next) = tail.trim_start().strip_prefix(token) else { return false };
        tail = next;
    }
    tail.is_empty()
}

pub(super) fn passed(index: usize, bytes: &[u8]) -> Option<bool> {
    let Object(reply) = serde_json::from_slice::<Object<Reply>>(bytes).ok()?;
    let Object(choice) = reply.choices.first()?;
    let Object(message) = &choice.message;
    if index == 6 {
        // Inspect only. No function is dispatched.
        let Some(calls) = &message.tool_calls else { return message.content.as_ref().map(|_| false) };
        for Object(call) in calls {
            let Object(function) = &call.function;
            if function.name != "get_value" { continue; }
            let Object(args) = serde_json::from_str::<Object<Arguments>>(&function.arguments).ok()?;
            if args.key.as_ref().and_then(Value::as_str) == Some("alpha") && args.extra.is_empty() {
                return Some(matches!(choice.finish_reason.as_str(), "stop" | "tool_calls"));
            }
        }
        return Some(false);
    }
    let text = message.content.as_ref()?.trim().trim_matches('`').trim();
    let correct = match index {
        0 => text == "2603",
        1 => text == "QUARTZ-739",
        2 => rust_answer(text, "twice", "i32", "*", "2"),
        3 => text == "NO",
        4 => rust_answer(text, "positive", "bool", ">", "0"),
        5 => text == "NEBULA-4831" && reply.usage?.0.prompt_tokens? >= 1000,
        _ => return None,
    };
    Some(correct && choice.finish_reason == "stop")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(index: usize, content: &str, count: u64) -> Option<bool> {
        passed(index, json!({"choices":[{"message":{"content":content},"finish_reason":"stop"}],
            "usage":{"prompt_tokens":count}}).to_string().as_bytes())
    }

    #[test]
    fn exact_answers_and_rust_token_boundaries() {
        for (index, text) in [(0,"2603"), (1,"QUARTZ-739"), (3,"NO"),
            (2,"```rust\nfn\ttwice (x:i32)->i32{x * 2}\n```"), (4,"fn positive(x:i32) -> bool {x>0}")] {
            assert_eq!(answer(index, text, 1), Some(true));
        }
        for bad in ["fntwice(x:i32)->i32{x*2}", "fn twice(x:i32)- >i32{x*2}", "fn twice(x:i32)->i32{x*2};"] {
            assert_eq!(answer(2, bad, 1), Some(false));
        }
        assert_eq!(passed(0, br#"{"choices":[{"message":{"content":"2603"}}]}"#), None);
        assert_eq!(passed(0, br#"{"choices":[{"message":{"content":"2603"},"finish_reason":"length"}]}"#), Some(false));
    }

    #[test]
    fn null_answers_fail_without_accepting_malformed_messages() {
        for index in 0..6 {
            for value in [Value::Null, json!("")] {
                let body = json!({"choices":[{"message":{"content":value},"finish_reason":"length"}]});
                assert_eq!(passed(index, body.to_string().as_bytes()), Some(false));
            }
            assert_eq!(passed(index, br#"{"choices":[{"message":{},"finish_reason":"stop"}]}"#), None);
            assert_eq!(passed(index, br#"{"choices":[{"message":{"content":1},"finish_reason":"stop"}]}"#), None);
        }
    }

    #[test]
    fn recall_requires_counted_input() {
        let body: Value = serde_json::from_slice(&request(5)).unwrap();
        let prompt = body["messages"][0]["content"].as_str().unwrap();
        assert_eq!(prompt.matches("Entry ").count(), 160);
        assert!(prompt.contains("Entry 159 records a normal observation of a weather instrument.\nWhat"));
        assert_eq!(answer(5, "NEBULA-4831", 999), Some(false));
        assert_eq!(answer(5, "NEBULA-4831", 1000), Some(true));
        assert_eq!(passed(5, br#"{"choices":[{"message":{"content":"NEBULA-4831"},"finish_reason":"stop"}]}"#), None);
    }

    #[test]
    fn tool_arguments_must_be_exact() {
        let body: Value = serde_json::from_slice(&request(6)).unwrap();
        assert!(body.get("stream").is_none());
        let check = |args| passed(6, json!({"choices":[{"finish_reason":"tool_calls",
            "message":{"tool_calls":[{"function":{"name":"get_value","arguments":args}}]}}]}).to_string().as_bytes());
        assert_eq!(check(r#"{"key":"alpha"}"#), Some(true));
        assert_eq!(check(r#"{"key":"alpha","extra":0}"#), Some(false));
        assert_eq!(check(r#"{"key":"wrong","key":"alpha"}"#), None);
        assert_eq!(check("{"), None);
    }
}
