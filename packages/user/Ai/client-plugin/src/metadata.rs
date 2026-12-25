//! Only typed, normalized model facts cross the inter-app boundary. Live
//! fields override the bundled, exact-ID catalog. Unknown is never zero.
use super::*;

#[derive(PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct ModelFacts {
    data: String,
}
table!(ModelFacts, persistent, u8, |_row| 0);

pub(super) struct Observations {
    pub version: String,
    pub by_model: BTreeMap<String, Value>,
}

pub(super) async fn read() -> Result<Value> {
    match Table::<ModelFacts>::new().get(&0).await? {
        Some(row) => serde_json::from_str(&row.data).map_err(|_| reject()),
        None => Ok(json!({})),
    }
}

// Never store the full provider directory. Match selected entries against
// the exact credential version and persist facts alongside the catalog.
fn selected(c: &Catalog, old: &Value) -> Result<Value> {
    board(|b, _| {
        let mut updated = json!({});
        for entry in &c.models {
            let s = &entry.station;
            let current = b
                .observations
                .get(&s.provider)
                .filter(|o| o.version == s.version)
                .and_then(|o| o.by_model.get(&s.model))
                .unwrap_or(&old[&s.id]);
            if !current.is_null() {
                updated[&s.id] = current.clone();
            }
        }
        Ok(updated)
    })
}

pub(super) async fn save(c: &Catalog) -> Result<()> {
    let old = read().await?;
    let next = selected(c, &old)?;
    let mut batch = pcp::Batch::new().put(c);
    if next != old {
        batch = batch.put(&ModelFacts {
            data: next.to_string(),
        });
    }
    if !batch.commit().await? {
        return Err(reject());
    }
    Ok(())
}

// Refresh is independent of the user's catalog edits. Two provider lists
// can finish together when the user switches providers in the picker.
// An older response can never undo a concurrent share or model removal.
pub(super) async fn refresh() -> Result<()> {
    for _ in 0..3 {
        let Some(c) = Table::<Catalog>::new().get(&0).await? else {
            return Ok(());
        };
        let old = Table::<ModelFacts>::new().get(&0).await?;
        let before = match &old {
            Some(row) => serde_json::from_str(&row.data).map_err(|_| reject())?,
            None => json!({}),
        };
        let next = selected(&c, &before)?;
        if before == next {
            return Ok(());
        }
        let saved = ModelFacts {
            data: next.to_string(),
        };
        if pcp::Batch::new()
            .put_if(&c, Some(&c))
            .put_if(&saved, old.as_ref())
            .commit()
            .await?
        {
            return Ok(());
        }
    }
    // A competing writer won. Keep the newer selection and retry on refresh.
    Ok(())
}

const KEYS: [&str; 5] = ["chat", "tools", "vision", "structuredOutput", "reasoning"];
const LIMITS: [&str; 3] = ["contextWindow", "maxInputTokens", "maxOutputTokens"];
thread_local! {
    static CATALOG: Value=serde_json::from_str(include_str!("model-catalog.json")).expect("checked model catalog");
}

fn fallback(provider: &str, model: &str) -> Value {
    CATALOG.with(|rows| {
        rows.as_array()
            .unwrap()
            .iter()
            .find(|r| {
                r["provider"] == provider
                    && r["ids"].as_array().unwrap().iter().any(|id| id == model)
            })
            .cloned()
            .unwrap_or_default()
    })
}

// UTC calendar date for time-limited published prices and API observations.
fn day(ms: u64) -> String {
    let mut days = (ms / 86_400_000).min(2_932_896);
    let mut year = 1970;
    let leap = |y: u64| y % 4 == 0 && (y % 100 != 0 || y % 400 == 0);
    loop {
        let n = 365 + u64::from(leap(year));
        if days < n {
            break;
        }
        days -= n;
        year += 1;
    }
    let mut month = 1;
    for n in [
        31,
        28 + u64::from(leap(year)),
        31,
        30,
        31,
        30,
        31,
        31,
        30,
        31,
        30,
        31,
    ] {
        if days < n {
            break;
        }
        days -= n;
        month += 1;
    }
    format!("{year:04}-{month:02}-{:02}", days + 1)
}

fn price_for(mut p: Value, now: u64) -> Value {
    if p.is_null() {
        p = json!({"input":null,"output":null,"asOf":null,"source":null,"note":null});
    }
    if p["next"]["from"]
        .as_str()
        .is_some_and(|d| d <= day(now).as_str())
    {
        let next = p.as_object_mut().unwrap().remove("next").unwrap();
        p["input"] = next["input"].clone();
        p["output"] = next["output"].clone();
        p["note"] = json!("Scheduled rate from the published price list.");
        p["effectiveFrom"] = next["from"].clone();
    }
    p["currency"] = json!("USD");
    p["unit"] = json!("millionTokens");
    p
}
pub(super) fn attach(row: &mut Value, provider: &str, id: &str, facts: &Value) {
    let published = fallback(provider, id);
    let source = match (facts["observedAt"].is_number(), published.is_object()) {
        (true, true) => "Provider API and published data",
        (true, false) => "Provider API",
        (false, true) => "Published data",
        _ => "Unknown",
    };
    row["metadataSource"] = json!(source);
    row["observedAt"] = facts["observedAt"].clone();
    for key in LIMITS {
        row[key] = facts.get(key).unwrap_or(&published[key]).clone();
    }
    row["capabilities"] = json!({});
    for key in KEYS {
        row["capabilities"][key] = facts["capabilities"]
            .get(key)
            .unwrap_or(&published["capabilities"][key])
            .clone();
    }
    let p = facts.get("pricing").unwrap_or(&published["pricing"]);
    row["pricing"] = price_for(p.clone(), pcp::now_ms());
    if let Some(v) = facts.get("maxContextWindow") {
        row["maxContextWindow"] = v.clone();
    }
}
pub(super) fn annotate(row: &mut Value, station: &Station, stored: &Value) {
    attach(row, &station.provider, &station.model, &stored[&station.id]);
}

fn cap(f: &mut Value, name: &str, value: bool) {
    f["capabilities"][name] = json!(value);
}
fn positive(v: &Value) -> Option<u64> {
    v.as_u64().filter(|n| *n > 0 && *n <= u32::MAX as u64)
}
fn flag(x: &Value) -> Option<bool> {
    x.as_bool().or_else(|| x["supported"].as_bool())
}

// xAI quotes cents per 100 million tokens. Require both prices, since
// merging one side of a quote with a different tariff would be misleading.
fn grok_price(raw: &Value, now: u64) -> Option<Value> {
    let rate = |k: &str| raw[k].as_u64().map(|v| v as f64 / 10000.);
    let input = rate("prompt_text_token_price")?;
    let output = rate("completion_text_token_price")?;
    let mut price =
        json!({"input":input,"output":output,"asOf":day(now),"source":"xAI API","note":null});
    if let Some(min) = positive(&raw["long_context_threshold"]) {
        let long = |k: &str, base: f64| rate(k).filter(|v| *v > 0.).unwrap_or(base);
        price["longContext"] = json!({"minInputTokens":min,
            "input":long("prompt_text_token_price_long_context",input),
            "output":long("completion_text_token_price_long_context",output)});
        price["note"] = json!(format!("Long-context rates from {min} input tokens."));
    }
    Some(price)
}

pub(super) fn extract(provider: &str, raw: &Value, now: u64) -> Value {
    let mut f = json!({});
    for (dest, fields) in [
        (
            "contextWindow",
            &[
                "context_length",
                "context_window",
                "max_model_len",
                "max_context_length",
            ][..],
        ),
        ("maxInputTokens", &["max_input_tokens", "inputTokenLimit"]),
        (
            "maxOutputTokens",
            &["max_output_tokens", "outputTokenLimit"],
        ),
    ] {
        if let Some(n) = fields.iter().find_map(|k| positive(&raw[*k])) {
            f[dest] = json!(n);
        }
    }
    let capabilities = &raw["capabilities"];
    for (target, fields) in [
        (
            "tools",
            &[
                "tools",
                "tool_use",
                "function_calling",
                "trained_for_tool_use",
            ][..],
        ),
        ("vision", &["vision", "image_input"]),
        ("reasoning", &["reasoning", "thinking"]),
        (
            "structuredOutput",
            &["structured_outputs", "structured_output"],
        ),
        ("chat", &["chat", "chat_completion"]),
    ] {
        if let Some(v) = fields.iter().find_map(|k| flag(&capabilities[*k])) {
            cap(&mut f, target, v);
        }
    }
    if let Some(params) = raw["supported_parameters"].as_array() {
        if params.iter().any(|p| p == "tools") {
            cap(&mut f, "tools", true);
        }
        if params.iter().any(|p| p == "structured_outputs") {
            cap(&mut f, "structuredOutput", true);
        }
    }
    if let Some(input) = raw["input_modalities"].as_array() {
        cap(&mut f, "vision", input.iter().any(|v| v == "image"));
    }
    match provider {
        "claude" => {
            if let Some(v) = positive(&raw["max_tokens"]) {
                f["maxOutputTokens"] = json!(v);
            }
        }
        "gemini" => {
            if let Some(methods) = raw["supportedGenerationMethods"].as_array() {
                cap(
                    &mut f,
                    "chat",
                    methods.iter().any(|v| v == "generateContent"),
                );
            }
        }
        "grok" => {
            if let Some(price) = grok_price(raw, now) {
                f["pricing"] = price;
            }
            if capabilities["reasoning_effort"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
            {
                cap(&mut f, "reasoning", true);
            }
        }
        "local" => {
            if let Some(tags) = capabilities.as_array() {
                for (field, tag) in [
                    ("chat", "completion"),
                    ("vision", "vision"),
                    ("tools", "tools"),
                    ("reasoning", "thinking"),
                ] {
                    cap(&mut f, field, tags.iter().any(|v| v == tag));
                }
            }
            if let Some(n) = raw["model_info"]
                .as_object()
                .and_then(|o| o.iter().find(|(k, _)| k.ends_with(".context_length")))
                .and_then(|(_, n)| positive(n))
            {
                f["maxContextWindow"] = json!(n);
            }
            if let Some(n) = positive(&raw["max_context_length"]) {
                f["maxContextWindow"] = json!(n);
            }
            if let Some(n) = positive(&raw["active_context"]) {
                f["contextWindow"] = json!(n);
            }
            if capabilities["reasoning"]["allowed_options"].is_array() {
                cap(&mut f, "reasoning", true);
            }
        }
        _ => (),
    }
    if matches!(
        raw["type"].as_str(),
        Some("embedding" | "embeddings" | "image" | "decision")
    ) {
        cap(&mut f, "chat", false);
    }
    if f == json!({}) {
        return Value::Null;
    }
    f["observedAt"] = json!(now);
    f
}

// Optional, strict filter for callers that do not want to implement the
// matching rules themselves. An explicit requirement needs a known value.
pub(super) fn filter(available: &str, requirements: &str) -> Result<String> {
    let specs = parse(requirements)?;
    let bad = || denied("Invalid model requirements.");
    let conditions = specs.as_object().ok_or_else(bad)?;
    for (key, v) in conditions {
        let valid = match key.as_str() {
            "minContextWindow" | "minInputTokens" | "minOutputTokens" => positive(v).is_some(),
            "maxInputPrice" | "maxOutputPrice" => v.as_f64().is_some_and(|n| n >= 0.),
            k => KEYS.contains(&k) && v.is_boolean(),
        };
        if !valid {
            return Err(bad());
        }
    }
    let data: Value = serde_json::from_str(available).map_err(|_| reject())?;
    let rows: Vec<_> = data["models"]
        .as_array()
        .ok_or_else(reject)?
        .iter()
        .filter(|row| {
            conditions.iter().all(|(key, expected)| {
                let meets = |v: &Value| v.as_u64().is_some_and(|n| n >= expected.as_u64().unwrap());
                match key.as_str() {
                    "minContextWindow" => meets(&row["contextWindow"]),
                    "minInputTokens" => meets(&row["maxInputTokens"]),
                    "minOutputTokens" => meets(&row["maxOutputTokens"]),
                    "maxInputPrice" | "maxOutputPrice" => {
                        let k = if key == "maxInputPrice" {
                            "input"
                        } else {
                            "output"
                        };
                        let p = &row["pricing"];
                        let tier = &p["longContext"];
                        let long = tier["minInputTokens"].as_u64().is_some_and(|min| {
                            specs["minInputTokens"].as_u64().unwrap_or(0) >= min
                        });
                        let quote = if long { &tier[k] } else { &p[k] };
                        quote
                            .as_f64()
                            .is_some_and(|n| n <= expected.as_f64().unwrap())
                    }
                    k => row["capabilities"][k] == *expected,
                }
            })
        })
        .collect();
    Ok(json!({"ready":!rows.is_empty(),"models":rows}).to_string())
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(provider: &str, model: &str, source: Value) -> Value {
        let mut row = json!({"provider":provider,"model":model});
        attach(
            &mut row,
            provider,
            model,
            &extract(provider, &source, 1_798_156_800_000),
        );
        row
    }
    #[test]
    fn reviewed_ids_are_unique_and_sources_are_pinned() {
        let mut ids = std::collections::BTreeSet::new();
        CATALOG.with(|all| {
            for r in all.as_array().unwrap() {
                assert!(
                    r["provider"] == apple::PROVIDER
                        || CLOUD.contains(&r["provider"].as_str().unwrap())
                );
                assert!(r["sources"]
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|s| s.as_str().unwrap().starts_with("https://")));
                for id in r["ids"].as_array().unwrap() {
                    assert!(ids.insert(format!("{}:{}", r["provider"], id)));
                    assert!(id.as_str().is_some_and(|s| !s.contains('*')));
                }
                for k in KEYS {
                    assert!(r["capabilities"][k].is_boolean() || r["capabilities"][k].is_null());
                }
            }
        });
        let other = entry("local", "gpt-5.4-mini", json!({}));
        assert_eq!(other["pricing"]["input"], Value::Null);
        assert_eq!(other["capabilities"]["tools"], Value::Null);
        assert!(entry("openai", "gpt-5.4-mini-private", json!({}))["contextWindow"].is_null());
    }
    #[test]
    fn provider_fields_override_only_published_values_they_report() {
        let r = entry(
            "claude",
            "claude-sonnet-5-6",
            json!({"max_input_tokens":32000,"max_tokens":16384,"capabilities":{"image_input":{"supported":false},"thinking":{"supported":true}},"sensitive":"secret"}),
        );
        assert_eq!(r["maxInputTokens"], 32000);
        assert_eq!(r["maxOutputTokens"], 16384);
        assert_eq!(r["capabilities"]["vision"], false);
        assert_eq!(r["capabilities"]["tools"], true);
        assert!(r["pricing"]["input"].is_number());
        assert!(!r.to_string().contains("secret"));
        let gemini = entry(
            "gemini",
            "new",
            json!({"inputTokenLimit":123,"outputTokenLimit":45,"supportedGenerationMethods":["embedContent"]}),
        );
        assert_eq!(gemini["capabilities"]["chat"], false);
        assert_eq!(gemini["maxInputTokens"], 123);
        assert!(gemini["contextWindow"].is_null());
    }
    #[test]
    fn known_values_and_thresholds_required_for_filters() {
        let a = entry(
            "grok",
            "unlisted",
            json!({"context_length":500000,"max_input_tokens":450000,"prompt_text_token_price":12500,"completion_text_token_price":45000,"long_context_threshold":200000,"prompt_text_token_price_long_context":25000,"completion_text_token_price_long_context":90000,"capabilities":{"tools":true}}),
        );
        assert_eq!(a["pricing"]["input"], 1.25);
        assert_eq!(a["pricing"]["output"], 4.5);
        let b = entry(
            "local",
            "custom",
            json!({"max_model_len":65536,"capabilities":{"tools":true}}),
        );
        let set = json!({"models":[a,b]}).to_string();
        let count = |v: Value| {
            parse(&filter(&set, &v.to_string()).unwrap()).unwrap()["models"]
                .as_array()
                .unwrap()
                .len()
        };
        assert_eq!(count(json!({"tools":true})), 2);
        assert_eq!(count(json!({"tools":true,"minContextWindow":65537})), 1);
        assert_eq!(count(json!({"maxInputPrice":1.25,"maxOutputPrice":4.5})), 1);
        assert_eq!(
            count(json!({"maxInputPrice":1.25,"minInputTokens":200000})),
            0
        );
        assert_eq!(
            count(json!({"maxOutputPrice":9,"minInputTokens":200000})),
            1
        );
        assert_eq!(count(json!({"maxInputPrice":0})), 0);
        assert_eq!(count(json!({"vision":false})), 0);
        for s in [
            r#"{"maxInputPrice":-1}"#,
            r#"{"vision":"true"}"#,
            r#"{"bad":false}"#,
            "[]",
        ] {
            assert!(filter(&set, s).is_err());
        }
    }
    #[test]
    fn date_based_rates_apply_only_at_boundary() {
        let jan = 1_798_761_600_000;
        assert_eq!(day(jan - 1), "2026-12-31");
        assert_eq!(day(jan), "2027-01-01");
        let base = json!({"input":1,"output":3,"next":{"input":2,"output":6,"from":"2027-01-01"}});
        assert_eq!(price_for(base.clone(), jan - 1)["input"], 1);
        assert_eq!(price_for(base, jan)["input"], 2);
    }
}
