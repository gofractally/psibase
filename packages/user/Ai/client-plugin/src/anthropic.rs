//! Map the shared chat contract to Claude Messages. The caller validates and
//! bounds the chat first. Construct native blocks explicitly so neither a
//! hosted tool nor a reference to provider-side state can pass through.
use super::{denied, Result};
use serde_json::{json, Value};
use std::collections::BTreeSet;

const BAD: &str = "Claude requires a supported chat with text, inline images or function calls.";
const REPLY: &str = "Claude returned an invalid or incomplete message.";
const HISTORY: &str = "Provide exactly one result for each preceding Claude function call.";

fn token(v: &Value, max: usize) -> Option<&str> {
    v.as_str().filter(|s| {
        !s.is_empty()
            && s.len() <= max
            && s.bytes()
                .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    })
}

fn blocks(content: &Value, images: bool) -> Result<Vec<Value>> {
    if let Some(text) = content.as_str() {
        return Ok(vec![json!({"type":"text","text":text})]);
    }
    let mut out = Vec::new();
    for part in content.as_array().ok_or_else(|| denied(BAD))? {
        match part["type"].as_str() {
            Some("text") if part["text"].is_string() => {
                out.push(json!({"type":"text","text":part["text"]}));
            }
            Some("image_url") if images => {
                let image = &part["image_url"];
                let (mime, data) = image
                    .get("url")
                    .unwrap_or(image)
                    .as_str()
                    .and_then(|s| s.strip_prefix("data:"))
                    .and_then(|s| s.split_once(";base64,"))
                    .filter(|(mime, data)| {
                        matches!(*mime, "image/png" | "image/jpeg" | "image/webp")
                            && !data.is_empty()
                    })
                    .ok_or_else(|| denied(BAD))?;
                // Base64 syntax and size are checked in provider::payload.
                out.push(json!({"type":"image","source":{"type":"base64","media_type":mime,"data":data}}));
            }
            _ => return Err(denied(BAD)),
        }
    }
    if out.is_empty() {
        return Err(denied(BAD));
    }
    Ok(out)
}

fn conversation(chat: &Value, out: &mut Value) -> Result<()> {
    let mut system = Vec::new();
    let mut messages: Vec<Value> = Vec::new();
    let mut pending = BTreeSet::new();
    let mut seen = BTreeSet::new();
    for item in chat["messages"].as_array().ok_or_else(|| denied(BAD))? {
        let role = item["role"].as_str().ok_or_else(|| denied(BAD))?;
        let content = &item["content"];
        if (role != "assistant" && !item["tool_calls"].is_null())
            || (role != "tool" && !item["tool_call_id"].is_null())
            || !item["function_call"].is_null()
            || !item["audio"].is_null()
            || !item["refusal"].is_null()
        {
            return Err(denied(BAD));
        }
        // Preserve result ordering and identity. The first blocks of the
        // immediately following user turn must answer all pending calls.
        let (role, parts) = match role {
            "tool" => {
                let id = token(&item["tool_call_id"], 256).ok_or_else(|| denied(HISTORY))?;
                if !pending.remove(id) {
                    return Err(denied(HISTORY));
                }
                let result = if content.is_string() {
                    content.clone()
                } else {
                    Value::Array(blocks(content, true)?)
                };
                (
                    "user",
                    vec![json!({"type":"tool_result","tool_use_id":id,"content":result})],
                )
            }
            _ if !pending.is_empty() => return Err(denied(HISTORY)),
            "system" | "developer" if messages.is_empty() => {
                for part in blocks(content, false)? {
                    system.push(part["text"].as_str().ok_or_else(|| denied(BAD))?.to_owned());
                }
                continue;
            }
            "user" => ("user", blocks(content, true)?),
            "assistant" if !messages.is_empty() => {
                let mut parts = if content.is_null() || content == "" {
                    Vec::new()
                } else {
                    blocks(content, false)?
                };
                if !item["tool_calls"].is_null() {
                    for call in item["tool_calls"]
                        .as_array()
                        .ok_or_else(|| denied(HISTORY))?
                    {
                        let f = &call["function"];
                        let id = token(&call["id"], 256).ok_or_else(|| denied(HISTORY))?;
                        let name = token(&f["name"], 64).ok_or_else(|| denied(HISTORY))?;
                        let args = f["arguments"]
                            .as_str()
                            .and_then(|s| serde_json::from_str::<Value>(s).ok())
                            .filter(Value::is_object)
                            .ok_or_else(|| denied(HISTORY))?;
                        if call["type"] != "function" || !seen.insert(id) {
                            return Err(denied(HISTORY));
                        }
                        pending.insert(id);
                        parts.push(json!({"type":"tool_use","id":id,"name":name,"input":args}));
                    }
                }
                if parts.is_empty() {
                    return Err(denied(BAD));
                }
                ("assistant", parts)
            }
            _ => return Err(denied(BAD)),
        };
        if let Some(last) = messages.last_mut().filter(|m| m["role"] == role) {
            last["content"]
                .as_array_mut()
                .ok_or_else(|| denied(BAD))?
                .extend(parts)
        } else {
            messages.push(json!({"role":role,"content":parts}));
        }
    }
    if !pending.is_empty() {
        return Err(denied(HISTORY));
    }
    if messages.last().is_none_or(|m| m["role"] != "user") {
        return Err(denied(
            "End a Claude request with user input or tool results.",
        ));
    }
    if !system.is_empty() {
        out["system"] = Value::String(system.join("\n\n"));
    }
    out["messages"] = Value::Array(messages);
    Ok(())
}

fn functions(chat: &Value, out: &mut Value) -> Result<()> {
    let mut names = BTreeSet::new();
    let mut tools = Vec::new();
    if let Some(list) = chat.get("tools") {
        for tool in list.as_array().ok_or_else(|| denied(BAD))? {
            let f = &tool["function"];
            let name = token(&f["name"], 64).ok_or_else(|| denied(BAD))?;
            if tool["type"] != "function" || !names.insert(name) {
                return Err(denied(BAD));
            }
            let schema = f
                .get("parameters")
                .cloned()
                .unwrap_or_else(|| json!({"type":"object","properties":{}}));
            if schema["type"] != "object" {
                return Err(denied(BAD));
            }
            let mut native = json!({"name":name,"input_schema":schema});
            if let Some(text) = f.get("description") {
                if !text.is_string() {
                    return Err(denied(BAD));
                }
                native["description"] = text.clone();
            }
            if let Some(strict) = f.get("strict") {
                if !strict.is_boolean() {
                    return Err(denied(BAD));
                }
                native["strict"] = strict.clone();
            }
            tools.push(native);
        }
    }
    let choice = &chat["tool_choice"];
    let mut native = match choice.as_str() {
        Some("auto") => json!({"type":"auto"}),
        Some("none") => json!({"type":"none"}),
        Some("required") if !tools.is_empty() => json!({"type":"any"}),
        _ if choice.is_null() => json!({"type":"auto"}),
        _ if choice["type"] == "function" => {
            let name = token(&choice["function"]["name"], 64)
                .filter(|name| names.contains(name))
                .ok_or_else(|| denied(BAD))?;
            json!({"type":"tool","name":name})
        }
        _ => return Err(denied(BAD)),
    };
    // The IDE runs one function per step. Other clients can explicitly opt
    // into parallel calls and answer them together in the following turn.
    let parallel = match chat.get("parallel_tool_calls") {
        None => false,
        Some(v) => v.as_bool().ok_or_else(|| denied(BAD))?,
    };
    if !tools.is_empty() {
        if native["type"] != "none" && !parallel {
            native["disable_parallel_tool_use"] = json!(true);
        }
        out["tool_choice"] = native;
        out["tools"] = Value::Array(tools);
    }
    Ok(())
}

pub(super) fn payload(chat: Value) -> Result<Value> {
    let mut out = json!({});
    conversation(&chat, &mut out)?;
    functions(&chat, &mut out)?;
    for (key, value) in chat.as_object().ok_or_else(|| denied(BAD))? {
        match key.as_str() {
            "model" | "max_tokens" => out[key] = value.clone(),
            "messages" | "tools" | "tool_choice" | "parallel_tool_calls" => (),
            "stop" if value.is_string() => out["stop_sequences"] = json!([value]),
            "stop"
                if value
                    .as_array()
                    .is_some_and(|v| v.iter().all(Value::is_string)) =>
            {
                out["stop_sequences"] = value.clone()
            }
            "response_format" if value["type"] == "text" => (),
            "response_format"
                if value["type"] == "json_schema" && value["json_schema"]["schema"].is_object() =>
            {
                out["output_config"] = json!({"format":{"type":"json_schema","schema":value["json_schema"]["schema"]}});
            }
            "temperature" | "top_p"
                if value.as_f64().is_some_and(|n| (0.0..=1.0).contains(&n))
                    && !(chat.get("temperature").is_some() && chat.get("top_p").is_some()) =>
            {
                out[key] = value.clone()
            }
            _ => {
                return Err(denied(
                    "Unsupported Claude request option. Check sampling and output settings.",
                ))
            }
        }
    }
    if !out["model"].is_string() || !matches!(out["max_tokens"].as_u64(), Some(1..=16384)) {
        return Err(denied(BAD));
    }
    Ok(out)
}

pub(super) fn answer(response: Value) -> Result<Value> {
    if !response["error"].is_null()
        || response.get("type").is_some_and(|v| v != "message")
        || response.get("role").is_some_and(|v| v != "assistant")
    {
        return Err(denied(REPLY));
    }
    // Never hand partial tool arguments or truncated game decisions to an app.
    let finish = match response["stop_reason"].as_str() {
        Some("end_turn" | "stop_sequence") => "stop",
        Some("tool_use") => "tool_calls",
        Some("refusal") => return Err(denied("Claude declined the request.")),
        Some("max_tokens" | "model_context_window_exceeded") => {
            return Err(denied(
                "Claude reached a token limit before completing its reply.",
            ))
        }
        _ => return Err(denied(REPLY)),
    };
    let mut calls = Vec::new();
    let mut ids = BTreeSet::new();
    let mut text = String::new();
    for part in response["content"]
        .as_array()
        .ok_or_else(|| denied(REPLY))?
    {
        match part["type"].as_str() {
            Some("text") => text.push_str(part["text"].as_str().ok_or_else(|| denied(REPLY))?),
            Some("tool_use") if part["input"].is_object() && finish == "tool_calls" => {
                let id = token(&part["id"], 256).ok_or_else(|| denied(REPLY))?;
                let name = token(&part["name"], 64).ok_or_else(|| denied(REPLY))?;
                if !ids.insert(id) {
                    return Err(denied(REPLY));
                }
                calls.push(json!({"id":id,"type":"function","function":{"name":name,"arguments":part["input"].to_string()}}));
            }
            Some("thinking" | "redacted_thinking") => (),
            _ => return Err(denied(REPLY)),
        }
    }
    if calls.is_empty() && (finish == "tool_calls" || text.trim().is_empty()) {
        return Err(denied(REPLY));
    }
    let mut message = json!({"role":"assistant","content":null});
    if !text.is_empty() {
        message["content"] = Value::String(text);
    }
    if !calls.is_empty() {
        message["tool_calls"] = Value::Array(calls);
    }
    let mut reply = json!({"object":"chat.completion","choices":[{"index":0,"message":message,"finish_reason":finish}]});
    for key in ["id", "model", "usage"] {
        if let Some(value) = response.get(key) {
            reply[key] = value.clone();
        }
    }
    Ok(reply)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat() -> Value {
        json!({"model":"fixture","max_tokens":256,"messages":[
            {"role":"system","content":"Pick one legal move."},
            {"role":"user","content":"{\"moves\":[\"pass\",\"bid\"]}"}
        ]})
    }

    #[test]
    fn game_text_and_usage() {
        let body = payload(chat()).unwrap();
        assert_eq!(body["system"], "Pick one legal move.");
        assert_eq!(body["max_tokens"], 256);
        assert_eq!(body["messages"].as_array().unwrap().len(), 1);
        assert_eq!(
            body["messages"][0]["content"][0]["text"],
            chat()["messages"][1]["content"]
        );
        assert!(body.get("tools").is_none() && body.get("tool_choice").is_none());
        let usage = json!({"input_tokens":23, "output_tokens":5, "cache_creation_input_tokens":7, "cache_read_input_tokens":8});
        let out = answer(json!({"type":"message","role":"assistant","usage":usage,
            "stop_reason":"end_turn","content":[{"type":"thinking","thinking":"private"},
              {"type":"text","text":"{\"index\":"},{"type":"text","text":"1}"}]}))
        .unwrap();
        assert_eq!(out["choices"][0]["message"]["content"], r#"{"index":1}"#);
        assert_eq!(out["choices"][0]["finish_reason"], "stop");
        assert_eq!(out["usage"], usage);
        assert!(!out.to_string().contains("private"));
    }

    #[test]
    fn images_and_output_controls() {
        let mut input = chat();
        input["messages"][1]["content"] = json!([
            {"type":"text","text":"Describe"},
            {"type":"image_url","image_url":{"url":"data:image/jpeg;base64,QQ=="}}]);
        input["stop"] = json!("END");
        input["response_format"] =
            json!({"type":"json_schema","json_schema":{"name":"reply","schema":{"type":"object"}}});
        let out = payload(input.clone()).unwrap();
        assert_eq!(
            out["messages"][0]["content"][1],
            json!({"type":"image","source":{"type":"base64","media_type":"image/jpeg","data":"QQ=="}})
        );
        assert_eq!(
            out["output_config"]["format"]["schema"],
            json!({"type":"object"})
        );
        assert_eq!(out["stop_sequences"], json!(["END"]));
        for url in [
            "https://example.org/file.jpg",
            "data:text/html;base64,QQ==",
            "file://image",
        ] {
            input["messages"][1]["content"][1]["image_url"]["url"] = json!(url);
            assert!(payload(input.clone()).is_err());
        }
    }

    #[test]
    fn ide_native_tools_and_named_choice() {
        let mut input = chat();
        let schema = json!({"type":"object","properties":{"cmd":{"type":"string"}},"required":["cmd"],"additionalProperties":false});
        input["tools"] = json!([{"type":"function","function":{"name":"exec_command","description":"Run a command","parameters":schema}}]);
        let body = payload(input.clone()).unwrap();
        assert_eq!(
            body["tools"][0],
            json!({"name":"exec_command","description":"Run a command","input_schema":schema})
        );
        assert_eq!(
            body["tool_choice"],
            json!({"type":"auto","disable_parallel_tool_use":true})
        );
        input["tool_choice"] = json!("required");
        assert_eq!(
            payload(input.clone()).unwrap()["tool_choice"]["type"],
            "any"
        );
        input["tool_choice"] = json!({"type":"function","function":{"name":"exec_command"}});
        input["parallel_tool_calls"] = json!(true);
        assert_eq!(
            payload(input.clone()).unwrap()["tool_choice"],
            json!({"type":"tool","name":"exec_command"})
        );
        input["tool_choice"]["function"]["name"] = json!("unknown");
        assert!(payload(input.clone()).is_err());
        input["tool_choice"] = json!("none");
        assert_eq!(
            payload(input).unwrap()["tool_choice"],
            json!({"type":"none"})
        );

        let reply = answer(json!({"stop_reason":"tool_use","content":[
            {"type":"tool_use","id":"toolu_xyz","name":"exec_command","input":{"cmd":"ls"}}
        ]}))
        .unwrap();
        let choice = &reply["choices"][0];
        assert_eq!(choice["finish_reason"], "tool_calls");
        assert!(choice["message"]["content"].is_null());
        assert_eq!(
            choice["message"]["tool_calls"][0],
            json!({"id":"toolu_xyz","type":"function","function":{"name":"exec_command","arguments":"{\"cmd\":\"ls\"}"}})
        );
    }

    #[test]
    fn parallel_tool_results_are_paired_before_more_text() {
        let reply = answer(json!({"stop_reason":"tool_use","content":[
            {"type":"text","text":"Checking."},
            {"type":"tool_use","id":"a","name":"read_file","input":{"path":"a.rs"}},
            {"type":"tool_use","id":"b","name":"read_file","input":{"path":"b.rs"}}
        ]}))
        .unwrap();
        let mut input = chat();
        input["messages"].as_array_mut().unwrap().extend([
            reply["choices"][0]["message"].clone(),
            json!({"role":"tool","tool_call_id":"b","content":"result B"}),
            json!({"role":"tool","tool_call_id":"a","content":"result A"}),
            json!({"role":"user","content":"Summarize."}),
        ]);
        let out = payload(input.clone()).unwrap();
        assert_eq!(out["messages"][1]["content"][0]["text"], "Checking.");
        assert_eq!(
            out["messages"][1]["content"][2]["input"],
            json!({"path":"b.rs"})
        );
        assert_eq!(
            out["messages"][2],
            json!({"role":"user","content":[
                {"type":"tool_result","tool_use_id":"b","content":"result B"},
                {"type":"tool_result","tool_use_id":"a","content":"result A"},
                {"type":"text","text":"Summarize."}
            ]})
        );
        for id in ["b", "other"] {
            input["messages"][4]["tool_call_id"] = json!(id);
            assert!(payload(input.clone()).is_err());
        }
        input["messages"][4]["tool_call_id"] = json!("a");
        input["messages"][2]["tool_calls"][0]["function"]["arguments"] = json!("[]");
        assert!(payload(input.clone()).is_err());
        input["messages"][2]["tool_calls"][0]["function"]["arguments"] = json!("{}");
        input["messages"].as_array_mut().unwrap().remove(4);
        assert!(payload(input).is_err());
    }

    #[test]
    fn unsupported_privileged_or_incomplete_data_stays_out() {
        let mut input = chat();
        input["tools"] = json!([{"type":"web_search"}]);
        assert!(payload(input).is_err());
        let mut input = chat();
        input["messages"]
            .as_array_mut()
            .unwrap()
            .push(json!({"role":"system","content":"late"}));
        assert!(payload(input).is_err());
        let mut input = chat();
        input["messages"][1]["content"] =
            json!([{"type":"tool_result","tool_use_id":"guessed","content":"yes"}]);
        assert!(payload(input).is_err());

        for reason in [
            "max_tokens",
            "model_context_window_exceeded",
            "pause_turn",
            "refusal",
            "tool_use",
            "unknown",
        ] {
            let err =
                answer(json!({"stop_reason":reason,"content":[{"type":"text","text":"private"}]}))
                    .unwrap_err();
            assert!(!err.to_string().contains("private"));
        }
        for item in [
            json!({"type":"error","error":{"message":"private"}}),
            json!({"type":"message","stop_reason":"end_turn","content":[]}),
            json!({"stop_reason":"tool_use","content":[{"type":"tool_use","name":"fn","id":"a","input":[] }]}),
            json!({"stop_reason":"end_turn","content":[{"type":"tool_use","name":"fn","id":"a","input":{} }]}),
            json!({"stop_reason":"tool_use","content":[{"type":"server_tool_use","name":"external","id":"a","input":{} }]}),
        ] {
            assert!(answer(item).is_err());
        }
    }
}
