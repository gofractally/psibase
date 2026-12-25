//! Apple Intelligence runs in the native Safari extension, with no URL,
//! HTTP credentials or Vault setup. Only the AI owner can probe availability.
//! App callers see their saved selections, even with the AI window closed.
use super::*;

pub(super) const PROVIDER: &str = "apple";
pub(super) const MODEL: &str = "apple-on-device";
pub(super) const ORIGIN: &str = "on-device";
const UNAVAILABLE: &str = "Check the Psibase AI extension in Safari or your web app settings and enable Apple Intelligence on this Mac.";
const BAD_INPUT: &str = "Apple Intelligence accepts short text messages without tools or images.";

fn station(version: String) -> Result<Station> {
    Ok(Station {
        id: id()?,
        provider: PROVIDER.into(),
        model: MODEL.into(),
        origin: ORIGIN.into(),
        version,
        connected: true,
    })
}

// A successful probe enables the picker for the current session. Once
// selected, the catalog persists this binding along with the model shares.
pub(super) fn version(c: &Catalog) -> Result<Option<String>> {
    if let Some(model) = c.models.iter().find(|m| m.station.provider == PROVIDER) {
        return Ok(Some(model.station.version.clone()));
    }
    board(|b, _| Ok(b.apple_setup.clone()))
}

pub(super) async fn connection() -> Result<Station> {
    let version = version(&current().await?)?
        .ok_or_else(|| denied("Connect Apple Intelligence in AI first."))?;
    station(version)
}

async fn native(request: Value) -> Result<Value> {
    let data = json!({"action":"onDevice","request":request}).to_string();
    let raw = host::http_credential(data)
        .await
        .map_err(|_| denied(UNAVAILABLE))?;
    parse(&raw).map_err(|_| denied(UNAVAILABLE))
}

// The bridge can only supply known public diagnostics. It must never
// return an arbitrary native error containing the prompt to an app.
fn failure(value: &Value) -> Error {
    let reason = value.as_str().unwrap_or_default();
    match reason {
        "This Mac does not support Apple Intelligence."
        | "Enable Apple Intelligence in System Settings."
        | "Wait for Apple Intelligence to finish downloading its model."
        | "The request exceeds the on-device model's context. Use a shorter prompt or smaller selection."
        | "Apple Intelligence could not produce the requested response format."
        | "Apple Intelligence declined this request."
        | "Apple Intelligence does not support this language or locale."
        | "Apple Intelligence is busy. Try again shortly."
        | "Apple Intelligence could not complete this request." => denied(reason),
        _ => denied(UNAVAILABLE),
    }
}

async fn check() -> Result<()> {
    let status = native(json!({"action":"status"})).await?;
    if status["available"] != true || status.get("error").is_some() {
        return Err(failure(&status["reason"]));
    }
    Ok(())
}

pub(super) async fn connect(config: &Value) -> Result<String> {
    if config.get("origin").is_some_and(|v| v != ORIGIN)
        || config.get("model").is_some_and(|v| v != MODEL)
    {
        return Err(denied("Choose the on-device Apple Intelligence model."));
    }
    let before = version(&current().await?)?;
    check().await?;
    if before != version(&current().await?)? {
        return Err(reject());
    }
    let key = match before {
        Some(key) => key,
        None => board(|b, _| {
            let key = id()?;
            b.apple_setup = Some(key.clone());
            Ok(key)
        })?,
    };
    if config.get("model").is_some() {
        discovery::add(&json!({
            "provider":PROVIDER,"origin":ORIGIN,"version":key,"models":[MODEL]
        }))
        .await?;
    }
    Ok(json!({"ready":true}).to_string())
}

pub(super) async fn list(s: &Station) -> Result<String> {
    check().await?;
    let mut row = json!({"id":MODEL,"name":"Apple Intelligence"});
    metadata::attach(&mut row, PROVIDER, MODEL, &Value::Null);
    Ok(
        json!({"models":[row],"version":s.version,"truncated":false,"partialMetadata":false})
            .to_string(),
    )
}

// Match Engine.swift before showing the caller's approval prompt. An app
// can't silently attach files, images or function descriptions to a chat.
pub(super) fn validate(input: &Value) -> Result<()> {
    let bad = || denied(BAD_INPUT);
    let obj = input.as_object().ok_or_else(bad)?;
    if obj.keys().any(|key| {
        !matches!(
            key.as_str(),
            "model" | "messages" | "max_tokens" | "max_completion_tokens" | "response_format"
        )
    }) || input["model"] != MODEL
        || obj.get("response_format").is_some_and(|f| {
            !f.as_object().is_some_and(|o| o.len() == 1)
                || !matches!(f["type"].as_str(), Some("text" | "json_object"))
        })
    {
        return Err(bad());
    }
    let messages = input["messages"]
        .as_array()
        .filter(|a| (1..=16).contains(&a.len()) && a.last().is_some_and(|m| m["role"] == "user"))
        .ok_or_else(bad)?;
    let mut bytes = 0;
    for (index, m) in messages.iter().enumerate() {
        if !m.as_object().is_some_and(|o| o.len() == 2)
            || !(matches!(m["role"].as_str(), Some("assistant" | "user"))
                || index == 0 && m["role"] == "system")
        {
            return Err(bad());
        }
        bytes += m["content"]
            .as_str()
            .filter(|s| !s.trim().is_empty())
            .ok_or_else(bad)?
            .len();
    }
    if bytes > 11_200 || json!({"action":"infer","input":input}).to_string().len() > 32_768 {
        return Err(denied(
            "Shorten your Apple Intelligence request to 11,200 bytes or less.",
        ));
    }
    Ok(())
}

pub(super) async fn infer(body: &str) -> Result<String> {
    let input = parse(body)?;
    let response = native(json!({"action":"infer","input":input})).await?;
    answer(&response)
}

fn answer(response: &Value) -> Result<String> {
    if response.get("error").is_some() {
        return Err(failure(&response["error"]));
    }
    let choice = &response["reply"]["choices"][0];
    let message = &choice["message"];
    let text = message["content"]
        .as_str()
        .filter(|t| {
            !t.trim().is_empty()
                && t.len() <= 32_768
                && message["role"] == "assistant"
                && message["tool_calls"].is_null()
                && message["function_call"].is_null()
        })
        .ok_or_else(reject)?;
    // No native token counters are available. Do not relay arbitrary
    // metadata, unverified usage or tool requests from the bridge.
    let reason = if choice["finish_reason"] == "length" {
        "length"
    } else {
        "stop"
    };
    let normalized = json!({
        "model":MODEL, "object":"chat.completion",
        "choices":[{"index":0,"message":{"role":"assistant","content":text},
            "finish_reason":reason}]
    });
    provider::answer(200, normalized.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn chat(s: &Station) -> Value {
        json!({"connection":s.id, "provider":PROVIDER, "purpose":"Review a short file", "format":"chat",
            "input":{"model":MODEL,"messages":[{"role":"system","content":"Suggest edits."},{"role":"user","content":"Hello"}],
                "response_format":{"type":"json_object"},"max_tokens":1024}})
    }

    #[test]
    fn exact_native_identity_and_published_metadata() {
        let s = station("enabled".into()).unwrap();
        assert!(slot(PROVIDER).is_err());
        assert!(Station::connection(&json!({"provider":PROVIDER})).is_err());
        let mut row = catalog::describe(&s, &Value::Null, false);
        assert_eq!(row["ready"], true);
        assert_eq!(row["formats"], json!(["chat"]));
        assert!(row.get("origin").is_none());
        metadata::annotate(&mut row, &s, &Value::Null);
        assert_eq!(row["pricing"]["input"], 0);
        assert_eq!(row["pricing"]["output"], 0);
        assert_eq!(row["capabilities"]["chat"], true);
        assert_eq!(row["capabilities"]["tools"], false);
        assert_eq!(row["capabilities"]["vision"], false);
        let available = json!({"models":[row]}).to_string();
        let matched = metadata::filter(
            &available,
            r#"{"minContextWindow":4096,"maxInputPrice":0,"maxOutputPrice":0}"#,
        )
        .unwrap();
        assert_eq!(parse(&matched).unwrap()["ready"], true);
        for requirement in [
            r#"{"tools":true}"#,
            r#"{"vision":true}"#,
            r#"{"minOutputTokens":1025}"#,
        ] {
            assert_eq!(
                parse(&metadata::filter(&available, requirement).unwrap()).unwrap()["ready"],
                false
            );
        }
    }

    #[test]
    fn sharing_approval_and_cancellation_are_independent() {
        let s = station("enabled".into()).unwrap();
        let mut b = Board::default();
        b.apple_setup = Some(s.version.clone());
        let mut catalog = Catalog::default();
        catalog.add(s.clone()).unwrap();
        b.sync(catalog.clone());
        assert!(b.apple_setup.is_none());
        assert_eq!(version(&b.catalog).unwrap(), Some(s.version.clone()));
        let request = chat(&s).to_string();
        assert!(b.submit("pside".into(), request.clone(), 0).is_err());
        for who in ["pside", "cryptopoly"] {
            catalog.set_share(who, &[s.id.clone()]).unwrap();
        }
        b.sync(catalog.clone());
        let Accepted::Prompt(key) = b.submit("pside".into(), request.clone(), 1).unwrap() else {
            panic!("A share alone cannot use the model");
        };
        assert!(b.authorize(&key, 12, 300, 100, 2).is_err());
        b.decide(&key, 12, 300, 3).unwrap();
        assert!(matches!(
            b.submit("cryptopoly".into(), request.clone(), 4),
            Ok(Accepted::Prompt(_))
        ));
        let Accepted::Job(job) = b.submit("pside".into(), request.clone(), 5).unwrap() else {
            panic!("Expected an authorized call");
        };
        assert!(b.take("cryptopoly", &job, 6).is_err());
        let task = b.take("pside", &job, 7).unwrap().unwrap();
        assert_eq!(parse(&task.body).unwrap(), chat(&s)["input"]);
        assert!(b.drop_job("pside", &job).unwrap());
        assert!(b.finish("pside", &job, None).is_err());
        assert_eq!(b.usage.values().next().unwrap().unreported, 1);

        let Accepted::Job(job) = b.submit("pside".into(), request.clone(), 8).unwrap() else {
            panic!("Expected second authorized call");
        };
        b.take("pside", &job, 9).unwrap().unwrap();
        catalog.set_share("pside", &[]).unwrap();
        assert_eq!(b.sync(catalog), vec![(PROVIDER.into(), job.clone())]);
        assert!(b.finish("pside", &job, None).is_err());
        assert!(b.submit("pside".into(), request, 10).is_err());
    }

    #[test]
    fn reject_unsupported_requests_before_approval() {
        let s = station("enabled".into()).unwrap();
        let mut b = Board::default();
        b.catalog.add(s.clone()).unwrap();
        b.catalog.set_share("pside", &[s.id.clone()]).unwrap();
        for patch in [
            json!({"tools":[]}),
            json!({"temperature":0.5}),
            json!({"response_format":{"type":"json_schema"}}),
            json!({"messages":[{"role":"user","content":[{"type":"image_url","image_url":"https://example.test"}]}]}),
            json!({"messages":[{"role":"user","content":"hello"},{"role":"system","content":"system"},{"role":"user","content":"hello"}]}),
            json!({"messages":[{"role":"assistant","content":"missing user"}]}),
            json!({"messages":[{"role":"user","content":"é".repeat(5601)}]}),
            json!({"messages":[{"role":"user","content":"x","tool_calls":[]}]}),
            json!({"messages":[{"role":"user","content":"x"}],"model":"arbitrary"}),
            json!({"messages":vec![json!({"role":"user","content":"x"});17]}),
        ] {
            let mut req = chat(&s);
            req["input"]
                .as_object_mut()
                .unwrap()
                .extend(patch.as_object().unwrap().clone());
            assert!(b.submit("pside".into(), req.to_string(), 0).is_err());
        }
        assert!(b.asks.is_empty());
        let mut game = chat(&s);
        game["input"] = json!({"messages":[{"role":"user","content":"Choose a move."}],"max_completion_tokens":256});
        assert!(matches!(
            b.submit("pside".into(), game.to_string(), 0),
            Ok(Accepted::Prompt(_))
        ));
    }

    #[test]
    fn accept_only_text_from_native_replies() {
        let mut input = json!({"reply":{"choices":[{"message":{"role":"assistant","content":"ok"}}],
            "usage":{"input_tokens":40,"output_tokens":2},"unknown":"hidden"}});
        let result = parse(&answer(&input).unwrap()).unwrap();
        assert_eq!(result["choices"][0]["message"]["content"], "ok");
        assert_eq!(result["model"], MODEL);
        assert!(result.get("usage").is_none() && result.get("unknown").is_none());
        input["reply"]["choices"][0]["message"]["tool_calls"] = json!([]);
        assert!(answer(&input).is_err());
        let error = answer(&json!({"error":"raw private content"}))
            .unwrap_err()
            .to_string();
        assert!(!error.contains("private content"));
        let public = "Enable Apple Intelligence in System Settings.";
        assert!(failure(&json!(public)).to_string().contains(public));
    }
}
