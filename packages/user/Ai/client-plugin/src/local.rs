//! Optional native, keyless loopback metadata. The protocol is bound to
//! the exact set of routes selected by the user in Vault.
use super::*;

impl Station {
    pub(super) fn setup_policy(&self, api: &str) -> Result<Value> {
        if api == "compatible" {
            return Ok(self.policy());
        }
        if self.provider != "local" {
            return Err(reject());
        }
        let mut policy = self.policy();
        let routes = policy["routes"].as_array_mut().unwrap();
        match api {
            "lmstudio" => routes.push(json!({"method":"GET","path":"/api/v1/models"})),
            "ollama" => {
                routes.push(json!({"method":"GET","path":"/api/ps"}));
                routes.push(json!({"method":"POST","path":"/api/show"}));
            }
            _ => return Err(denied("Unknown local server type.")),
        }
        Ok(policy)
    }

    pub(super) fn native_api(&self, state: &Value) -> Option<&'static str> {
        if self.provider != "local" {
            return None;
        }
        ["lmstudio", "ollama"].into_iter().find(|api| {
            self.setup_policy(api)
                .is_ok_and(|p| state["policy"]["routes"] == p["routes"])
        })
    }
}

async fn details(s: &Station, path: &str, model: Option<&str>) -> Result<Value> {
    let mut request =
        json!({"action":"request","version":s.version,"job":id()?,"method":"GET","path":path});
    if let Some(model) = model {
        request["method"] = json!("POST");
        request["body"] = json!(json!({"model":model}).to_string());
    }
    let reply = credential("local", request).await?;
    if reply["status"] != 200 {
        return Err(reject());
    }
    parse(reply["body"].as_str().ok_or_else(reject)?)
}

fn lmstudio(rows: &mut [Value], listing: &Value, now: u64) {
    let Some(models) = listing["models"].as_array() else {
        return;
    };
    for row in rows {
        let Some(id) = row["id"].as_str() else {
            continue;
        };
        for model in models {
            let instance = model["loaded_instances"]
                .as_array()
                .and_then(|a| a.iter().find(|v| v["id"] == id));
            if instance.is_none() && model["key"] != id {
                continue;
            }
            let mut raw = model.clone();
            if let Some(item) = instance {
                raw["active_context"] = item["config"]["context_length"].clone();
            }
            row["facts"] = metadata::extract("local", &raw, now);
            break;
        }
    }
}

// Keep discovery bounded even on servers with huge libraries. The default
// compatible mode never issues any per-model requests.
pub(super) async fn enrich(s: &Station, api: &str, rows: &mut [Value], now: u64) -> bool {
    match api {
        "lmstudio" => match details(s, "/api/v1/models", None).await {
            Ok(page) if page["models"].is_array() => {
                lmstudio(rows, &page, now);
                true
            }
            _ => false,
        },
        "ollama" => {
            let running = details(s, "/api/ps", None).await.unwrap_or_default();
            let mut complete = rows.len() <= 64;
            for row in rows.iter_mut().take(64) {
                let Some(id) = row["id"].as_str() else {
                    continue;
                };
                let Ok(mut raw) = details(s, "/api/show", Some(id)).await else {
                    complete = false;
                    continue;
                };
                if !raw.is_object() {
                    complete = false;
                    continue;
                }
                if let Some(active) = running["models"]
                    .as_array()
                    .and_then(|a| a.iter().find(|v| v["model"] == id || v["name"] == id))
                {
                    raw["active_context"] = active["context_length"].clone();
                }
                row["facts"] = metadata::extract("local", &raw, now);
            }
            complete
        }
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn local_policies_are_exact_and_separate() {
        let s = Station::connection(&json!({"provider":"local","origin":"http://localhost:1234"}))
            .unwrap();
        for api in ["lmstudio", "ollama"] {
            let mut state = json!({"ready":true,"policy":s.setup_policy(api).unwrap()});
            assert_eq!(s.native_api(&state), Some(api));
            assert!(s.listing_allowed(&state));
            state["policy"]["routes"][2]["prefix"] = json!(true);
            assert!(!s.matches(&state));
        }
        assert!(s.setup_policy("other").is_err());
        let c = Station::connection(&json!({"provider":"openai"})).unwrap();
        assert!(c.setup_policy("ollama").is_err());
    }
    #[test]
    fn active_context_and_model_ceiling_are_distinct() {
        let mut rows = vec![json!({"id":"team/chat:1"})];
        lmstudio(
            &mut rows,
            &json!({"models":[{"key":"team/chat","max_context_length":131072,"loaded_instances":[{"id":"team/chat:1","config":{"context_length":8192}}],"capabilities":{"vision":false,"trained_for_tool_use":true}}]}),
            5,
        );
        let f = &rows[0]["facts"];
        assert_eq!(f["maxContextWindow"], 131072);
        assert_eq!(f["contextWindow"], 8192);
        assert_eq!(f["capabilities"]["tools"], true);
        let f = metadata::extract(
            "local",
            &json!({"model_info":{"foo.context_length":65536},"active_context":4096,"capabilities":["completion","tools","thinking"],"template":"private"}),
            5,
        );
        assert_eq!(f["contextWindow"], 4096);
        assert_eq!(f["maxContextWindow"], 65536);
        assert_eq!(f["capabilities"]["vision"], false);
        assert_eq!(f["capabilities"]["reasoning"], true);
        assert!(!f.to_string().contains("private"));
    }
}
