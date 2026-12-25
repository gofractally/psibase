//! Build self-contained, bounded requests before asking permission. No app
//! supplies a URL, header, credential name, provider file or hosted tool.
use super::{denied, Result, Scope, Station, LIMIT};
use serde_json::{json, Value};

const CHAT: &str = "messages tools tool_choice parallel_tool_calls response_format reasoning_effort max_tokens max_completion_tokens temperature top_p stop seed logit_bias logprobs top_logprobs frequency_penalty presence_penalty";
const RESPONSES: &str = "instructions input tools tool_choice parallel_tool_calls text reasoning max_output_tokens max_tool_calls temperature top_p truncation";
const BAD: &str =
    "Use one self-contained model request with text, inline images or app-defined function tools.";

fn check(v: &Value, depth: u8) -> Result<()> {
    if depth > 60 {
        return Err(denied(BAD));
    }
    if let Some(obj) = v.as_object() {
        if [
            "file_id",
            "file_url",
            "audio_id",
            "item_reference",
            "previous_response_id",
            "conversation",
        ]
        .iter()
        .any(|k| obj.contains_key(*k))
            || matches!(
                v["type"].as_str(),
                Some(
                    "item_reference"
                        | "input_file"
                        | "file"
                        | "computer_call"
                        | "mcp_call"
                        | "web_search_call"
                        | "file_search_call"
                )
            )
            || obj.get("audio").is_some_and(|a| a.get("id").is_some())
        {
            return Err(denied(BAD));
        }
        if let Some(url) = obj.get("image_url") {
            let raw = url
                .get("url")
                .unwrap_or(url)
                .as_str()
                .ok_or_else(|| denied(BAD))?;
            let (prefix, b64) = raw.split_once(",").ok_or_else(|| denied(BAD))?;
            let bytes = b64.trim_end_matches('=');
            if !matches!(
                prefix,
                "data:image/png;base64" | "data:image/jpeg;base64" | "data:image/webp;base64"
            ) || bytes.is_empty()
                || b64.len() - bytes.len() > 2
                || !bytes
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/'))
            {
                return Err(denied(BAD));
            }
        }
        for field in obj.values() {
            check(field, depth + 1)?;
        }
    }
    if let Some(items) = v.as_array() {
        for item in items {
            check(item, depth + 1)?;
        }
    }
    Ok(())
}

pub(super) fn payload(input: &Value, s: &Station, scope: &Scope) -> Result<String> {
    let responses = scope.format == "responses";
    let allowed = if responses { RESPONSES } else { CHAT };
    let mut obj = input.as_object().ok_or_else(|| denied(BAD))?.clone();
    if obj.remove("stream").is_some_and(|x| x != false)
        || obj.remove("store").is_some_and(|x| x != false)
    {
        return Err(denied(BAD));
    }
    obj.remove("model");
    if obj
        .keys()
        .any(|k| !allowed.split_ascii_whitespace().any(|key| key == k))
    {
        return Err(denied(BAD));
    }
    if let Some(tools) = obj.get("tools") {
        let list = tools.as_array().ok_or_else(|| denied(BAD))?;
        if list.iter().any(|v| v["type"] != "function") {
            return Err(denied(BAD));
        }
    }
    if let Some(choice) = obj.get("tool_choice") {
        if !matches!(choice.as_str(), Some("none" | "auto" | "required"))
            && choice["type"] != "function"
        {
            return Err(denied(BAD));
        }
    }
    let messages = if responses {
        let data = &input["input"];
        if !data.is_array() && !data.is_string() {
            return Err(denied(BAD));
        }
        data
    } else {
        let data = &input["messages"];
        if !data.is_array() {
            return Err(denied(BAD));
        }
        data
    };
    check(messages, 0)?;
    if obj.contains_key("max_tokens") && obj.contains_key("max_completion_tokens") {
        return Err(denied(BAD));
    }
    let limit = if responses {
        "max_output_tokens"
    } else if obj.contains_key("max_completion_tokens")
        || (s.provider == "openai" && !obj.contains_key("max_tokens"))
    {
        "max_completion_tokens"
    } else {
        "max_tokens"
    };
    if !matches!(
        obj.entry(limit).or_insert(json!(4096)).as_u64(),
        Some(1..=16384)
    ) {
        return Err(denied("Select a model output limit of 1 to 16384 tokens."));
    }
    obj.insert("model".into(), json!(&s.model));
    if s.provider == "openai" {
        obj.insert("store".into(), json!(false));
    }
    // Keep app-facing Chat Completions portable across providers.
    if matches!(s.provider.as_str(), "claude" | "gemini" | "grok") {
        let dest = if s.provider == "grok" {
            "max_completion_tokens"
        } else {
            "max_tokens"
        };
        let value = obj.remove(limit).ok_or_else(|| denied(BAD))?;
        obj.insert(dest.into(), value);
    }
    let mut payload = Value::Object(obj);
    if s.provider == super::apple::PROVIDER {
        super::apple::validate(&payload)?;
    }
    if s.provider == "claude" {
        payload = super::anthropic::payload(payload)?;
    }
    let body = payload.to_string();
    if body.len() > LIMIT {
        return Err(denied("AI requests are limited to 1 MiB."));
    }
    Ok(body)
}

pub(super) fn answer(status: u32, body: String) -> Result<String> {
    if !(200..300).contains(&status) {
        return Err(denied(match status {
            401 | 403 => "Model access denied. Check your credential in Vault.",
            429 => "Provider request limit reached. Check your quota.",
            400 | 404 | 422 => "Check the model ID and request format in AI.",
            _ => "The model provider could not complete this request.",
        }));
    }
    if body.len() > LIMIT {
        return Err(denied("Model response exceeded 1 MiB."));
    }
    let result: Value =
        serde_json::from_str(&body).map_err(|_| denied("Expected a JSON model response."))?;
    if !result.is_object() || !result["error"].is_null() {
        return Err(denied("Model provider returned an error."));
    }
    Ok(body)
}

// Limit output before dispatch. Exact input size is known only once the
// provider replies. Keep smaller explicit model limits unchanged.
pub(super) fn cap(body: String, remaining: Option<u64>) -> Result<String> {
    let Some(left) = remaining else {
        return Ok(body);
    };
    let mut v: Value = serde_json::from_str(&body).map_err(|_| denied(BAD))?;
    for field in ["max_tokens", "max_output_tokens", "max_completion_tokens"] {
        if let Some(n) = v[field].as_u64() {
            v[field] = json!(n.min(left));
            return Ok(v.to_string());
        }
    }
    Err(denied(BAD))
}
