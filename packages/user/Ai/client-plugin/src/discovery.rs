//! Provider inventory is private to the AI settings view. Inference callers
//! see only the selections explicitly shared with them through the catalog.
use super::*;
use std::collections::BTreeSet;

const MAX_MODELS: usize = 2048;
const MAX_PAGES: usize = 16;
const INVALID: &str =
    "This server returned an unreadable model list. You can enter a model ID manually.";

impl Station {
    pub(super) fn list_path(&self) -> &'static str {
        match self.provider.as_str() {
            "gemini" => "/v1beta/openai/models",
            _ => "/v1/models",
        }
    }

    pub(super) fn saved_connection(provider: &str, state: &Value) -> Result<Self> {
        let mut s =
            Self::connection(&json!({"provider":provider,"origin":state["policy"]["origin"]}))?;
        if !s.matches(state) {
            return Err(denied("Check this connection in Vault."));
        }
        s.version = label(state, "version", 160)?;
        Ok(s)
    }

    pub(super) fn listing_allowed(&self, state: &Value) -> bool {
        self.matches(state)
            && (state["policy"]["routes"] == self.policy()["routes"]
                || self.native_api(state).is_some())
    }
}

async fn connection(provider: &str) -> Result<(Station, &'static str)> {
    if provider == apple::PROVIDER {
        return Ok((apple::connection().await?, "apple"));
    }
    let state = credential(provider, json!({"action":"status"})).await?;
    let s = Station::saved_connection(provider, &state)?;
    if !s.listing_allowed(&state) {
        return Err(denied("Allow model listing in Vault first."));
    }
    let api = s.native_api(&state).unwrap_or("compatible");
    Ok((s, api))
}

// Send only an opaque, escaped cursor back to the same exact GET endpoint.
// Neither a returned URL nor a Link header can select the next request.
fn escape(cursor: &str) -> String {
    use std::fmt::Write;
    let mut result = String::new();
    for b in cursor.bytes() {
        if b.is_ascii_alphanumeric() || b"-._~".contains(&b) {
            result.push(char::from(b));
        } else {
            let _ = write!(result, "%{b:02X}");
        }
    }
    result
}

fn clean_id(id: &str) -> bool {
    id.trim() == id
        && !id.is_empty()
        && id.len() <= 160
        && !["sk-", "xai-", "AIza"]
            .iter()
            .any(|prefix| id.starts_with(prefix))
        && !id
            .chars()
            .any(|c| c.is_control() || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}'))
}

#[derive(Default)]
struct Listing {
    rows: Vec<Value>,
    ids: BTreeSet<String>,
    cursors: BTreeSet<String>,
    truncated: bool,
}
impl Listing {
    fn page(&mut self, station: &Station, reply: &Value) -> Result<Option<String>> {
        match reply["status"].as_u64() {
            Some(200) => (),
            Some(401 | 403) => {
                return Err(denied(
                    "The provider denied model listing. Check the key and its permissions.",
                ))
            }
            Some(404 | 405 | 501) => return Err(denied(
                "This server does not offer model listing here. You can enter a model ID manually.",
            )),
            Some(429) => {
                return Err(denied(
                    "The provider limited model requests. Try again later.",
                ))
            }
            _ => {
                return Err(denied(
                    "The model list is unavailable. Check the connection and try again.",
                ))
            }
        }
        let text = reply["body"]
            .as_str()
            .filter(|s| s.len() <= LIMIT)
            .ok_or_else(|| denied(INVALID))?;
        let page: Value = serde_json::from_str(text).map_err(|_| denied(INVALID))?;
        let data = page["data"].as_array().ok_or_else(|| denied(INVALID))?;
        for row in data {
            let Some(raw) = row["id"].as_str() else {
                continue;
            };
            let id = if station.provider == "gemini" {
                raw.strip_prefix("models/").unwrap_or(raw)
            } else {
                raw
            };
            if !clean_id(id) || !self.ids.insert(id.to_owned()) {
                continue;
            }
            if self.rows.len() >= MAX_MODELS {
                self.truncated = true;
                return Ok(None);
            }
            let name = label(row, "display_name", 200)
                .or_else(|_| label(row, "name", 200))
                .unwrap_or_else(|_| id.into());
            let mut model = json!({"id":id,"name":name});
            let facts = metadata::extract(&station.provider, row, pcp::now_ms());
            if !facts.is_null() {
                model["facts"] = facts;
            }
            self.rows.push(model);
        }
        if page["has_more"] != true {
            return Ok(None);
        }
        let param = if station.provider == "claude" {
            "after_id"
        } else {
            "after"
        };
        let last = label(&page, "last_id", 512).map_err(|_| denied(INVALID))?;
        if !self.cursors.insert(last.clone()) {
            return Err(denied(INVALID));
        }
        if self.cursors.len() >= MAX_PAGES || self.rows.len() >= MAX_MODELS {
            self.truncated = true;
            return Ok(None);
        }
        Ok(Some(format!(
            "{}?{}={}",
            station.list_path(),
            param,
            escape(&last)
        )))
    }
}

pub(super) async fn list(provider: &str) -> Result<String> {
    let (station, api) = connection(provider).await?;
    if provider == apple::PROVIDER {
        return apple::list(&station).await;
    }
    let mut listing = Listing::default();
    let mut next = Some(station.list_path().to_owned());
    while let Some(path) = next {
        let reply=credential(provider,json!({"action":"request","method":"GET","path":path,
            "version":station.version,"job":id()?})).await.map_err(|_|denied(
                "Could not reach the model list. Check Vault access, the server address and browser permissions."))?;
        next = listing.page(&station, &reply)?;
    }
    let complete = local::enrich(&station, api, &mut listing.rows, pcp::now_ms()).await;
    let mut by_model = BTreeMap::new();
    for row in &mut listing.rows {
        let model = label(row, "id", 160)?;
        let observed = row
            .as_object_mut()
            .unwrap()
            .remove("facts")
            .unwrap_or_default();
        metadata::attach(row, provider, &model, &observed);
        if !observed.is_null() {
            by_model.insert(model, observed);
        }
    }
    let selected = board(|b, _| {
        b.observations.insert(
            provider.into(),
            metadata::Observations {
                version: station.version.clone(),
                by_model,
            },
        );
        Ok(b.catalog
            .models
            .iter()
            .any(|m| m.station.provider == provider && m.station.version == station.version))
    })?;
    if selected {
        metadata::refresh().await?;
    }
    Ok(json!({"models":listing.rows,"truncated":listing.truncated,"partialMetadata":!complete,"version":station.version}).to_string())
}

fn select(config: &Value, s: &Station) -> Result<Vec<Station>> {
    if config["version"] != s.version
        || config["origin"] != s.origin
        || config["provider"] != s.provider
    {
        return Err(denied("This connection changed. Refresh the model list."));
    }
    let models = config["models"]
        .as_array()
        .filter(|a| !a.is_empty() && a.len() <= 64)
        .ok_or_else(|| denied("Select between 1 and 64 models."))?;
    let mut seen = BTreeSet::new();
    let mut chosen = Vec::new();
    for model in models {
        let value = model
            .as_str()
            .filter(|m| clean_id(m))
            .ok_or_else(|| denied("Choose a valid model ID."))?;
        if s.provider == apple::PROVIDER && value != apple::MODEL {
            return Err(denied(
                "Only the on-device Apple Intelligence model is available.",
            ));
        }
        if seen.insert(value) {
            chosen.push(Station {
                id: id()?,
                model: value.into(),
                ..s.clone()
            });
        }
    }
    Ok(chosen)
}

pub(super) async fn add(config: &Value) -> Result<()> {
    let provider = label(config, "provider", 12)?;
    let (station, _) = connection(&provider).await?;
    let models = select(config, &station)?;
    // A manual ID follows exactly the same validation. Some providers only
    // list public names, and some local servers have no listing endpoint.
    edit(|catalog| {
        if provider == apple::PROVIDER
            && apple::version(catalog)?.as_ref() != Some(&station.version)
        {
            return Err(reject());
        }
        for s in models {
            if !catalog.models.iter().any(|m| {
                m.station.connected
                    && m.station.provider == s.provider
                    && m.station.model == s.model
                    && m.station.origin == s.origin
                    && m.station.version == s.version
            }) {
                catalog.add(s)?;
            }
        }
        Ok(())
    })
    .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn server(provider: &str) -> Station {
        let mut s =
            Station::connection(&json!({"provider":provider,"origin":"http://127.0.0.1:1234"}))
                .unwrap();
        s.version = "saved".into();
        s
    }
    fn reply(body: Value) -> Value {
        json!({"body":body.to_string(),"status":200})
    }
    #[test]
    fn only_explicit_and_exact_listing_routes_enable_get() {
        for provider in CLOUD.into_iter().chain(["local"]) {
            let s = server(provider);
            let old = json!({"ready":true,"version":"old","policy":s.inference_policy()});
            assert!(s.matches(&old));
            assert!(!s.listing_allowed(&old));
            let mut new = json!({"ready":true,"version":"new","policy":s.policy()});
            assert!(s.listing_allowed(&new));
            let route = new["policy"]["routes"]
                .as_array_mut()
                .unwrap()
                .last_mut()
                .unwrap();
            assert_eq!(
                *route,
                json!({"method":"GET","path": if provider=="gemini" {"/v1beta/openai/models"} else {"/v1/models"}})
            );
            route["prefix"] = json!(true);
            assert!(!s.matches(&new));
        }
    }

    #[test]
    fn provider_list_is_normalized_deduplicated_and_private() {
        for provider in CLOUD.into_iter().chain(["local"]) {
            let s = server(provider);
            let mut list = Listing::default();
            let id = if provider == "gemini" {
                "models/example"
            } else {
                "example"
            };
            let body = reply(
                json!({"data":[{"id":id,"display_name":"Example","owned_by":"private-user"},
                {"id":"example"},{"id":"local/team:model"},{"id":""},{"id":null},
                {"id":"sk-credential"},{"id":"\u{202e}flipped"},{"id":"bad\nname"}]}),
            );
            assert_eq!(list.page(&s, &body).unwrap(), None);
            assert_eq!(
                list.rows,
                vec![
                    json!({"id":"example","name":"Example"}),
                    json!({"id":"local/team:model","name":"local/team:model"})
                ]
            );
        }
    }

    #[test]
    fn paginate_only_on_the_original_path_and_bound_work() {
        for (provider, param) in [("claude", "after_id"), ("openai", "after")] {
            let s = server(provider);
            let mut listing = Listing::default();
            let page = reply(
                json!({"data":[{"id":"a"}],"last_id":"x+1&extra=y/2","has_more":true,"next":"https://elsewhere.invalid"}),
            );
            assert_eq!(
                listing.page(&s, &page).unwrap(),
                Some(format!("/v1/models?{param}=x%2B1%26extra%3Dy%2F2"))
            );
            assert!(listing.page(&s, &page).is_err());
            let mut listing = Listing::default();
            for i in 0..MAX_PAGES {
                let p = reply(json!({"data":[{"id":"a"}],"last_id":i.to_string(),"has_more":true}));
                assert_eq!(listing.page(&s, &p).unwrap().is_none(), i + 1 == MAX_PAGES);
            }
            assert!(listing.truncated);
            assert_eq!(listing.rows.len(), 1);
        }
    }

    #[test]
    fn invalid_replies_never_echo_the_server_body() {
        for status in [200, 401, 403, 404, 405, 429, 503] {
            let mut list = Listing::default();
            let error = list
                .page(
                    &server("local"),
                    &json!({"status":status,"body":"sensitive text"}),
                )
                .unwrap_err();
            assert!(!error.to_string().contains("sensitive text"));
        }
    }

    #[test]
    fn selection_bound_to_one_key_and_endpoint() {
        let station = server("local");
        let mut config = json!({"provider":"local","origin":station.origin,"version":station.version,"models":["a","b","a"]});
        let models = select(&config, &station).unwrap();
        assert_eq!(models.len(), 2);
        assert_ne!(models[0].id, models[1].id);
        for k in ["provider", "origin", "version"] {
            let mut c = config.clone();
            c[k] = json!("different");
            assert!(select(&c, &station).is_err());
        }
        config["models"] = json!(["good", ""]);
        assert!(select(&config, &station).is_err());
    }

    #[test]
    fn apple_picker_accepts_only_the_enabled_device_and_model() {
        let s = Station {
            id: id().unwrap(),
            version: "current".into(),
            connected: true,
            provider: apple::PROVIDER.into(),
            model: apple::MODEL.into(),
            origin: apple::ORIGIN.into(),
        };
        let approved = json!({"provider":s.provider, "origin":s.origin,"version":s.version,"models":[s.model]});
        assert_eq!(select(&approved, &s).unwrap().len(), 1);
        for (field, value) in [
            ("version", json!("forgotten")),
            ("origin", json!("https://elsewhere.invalid")),
            ("models", json!([apple::MODEL, "unexpected-model"])),
        ] {
            let mut invalid = approved.clone();
            invalid[field] = value;
            assert!(select(&invalid, &s).is_err());
        }
    }

    #[test]
    fn listing_consent_keeps_shares_but_never_adds_a_placeholder() {
        let mut c = Catalog::default();
        let mut s = server("openai");
        assert!(c.add(s.clone()).is_err());
        c.bind(&s, None).unwrap();
        assert!(c.models.is_empty());
        s.model = "example".into();
        c.add(s.clone()).unwrap();
        c.set_share("editor", &[s.id.clone()]).unwrap();
        let mut updated = s.clone();
        updated.version = "approved".into();
        c.bind(&updated, Some(&s.version)).unwrap();
        assert_ne!(c.shared("editor").next().unwrap().id, s.id);
        assert_eq!(c.shared("editor").next().unwrap().model, "example");
        updated.version = "replaced".into();
        c.bind(&updated, None).unwrap();
        assert_eq!(c.shared("editor").count(), 0);
    }
}
