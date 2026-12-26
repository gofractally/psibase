//! A share permits discovery of a specific model. The separate, in-memory
//! grant for that model and app authorizes actual inference.
use super::*;

#[derive(Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Model {
    pub(super) station: Station,
    pub(super) apps: Vec<String>,
}

#[derive(Default, Clone, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Catalog {
    pub(super) models: Vec<Model>,
}
table!(Catalog, persistent, u8, |_row| 0);

impl Catalog {
    pub(super) fn get(&self, key: &str) -> Option<&Station> {
        self.models.iter().map(|m| &m.station).find(|s| s.id == key)
    }

    pub(super) fn shared<'a>(&'a self, app: &'a str) -> impl Iterator<Item = &'a Station> {
        self.models
            .iter()
            .filter(move |m| m.station.connected && m.apps.iter().any(|a| a == app))
            .map(|m| &m.station)
    }

    pub(super) fn permits(&self, scope: &Scope) -> bool {
        self.shared(&scope.app).any(|s| s.id == scope.connection)
    }

    pub(super) fn select(&self, app: &str, request: &Value) -> Result<Station> {
        let mut matches = self.shared(app).filter(|s| {
            request["provider"] == s.provider
                && (request["connection"].is_null() || request["connection"] == s.id)
                && [&request["model"], &request["input"]["model"]]
                    .into_iter()
                    .all(|v| v.is_null() || v == "default" || v == &s.model)
        });
        let Some(model) = matches.next() else {
            return Err(denied(
                "Choose a model shared with this app. Refresh the model list in Home.",
            ));
        };
        if matches.next().is_some() {
            return Err(denied("Choose a specific shared model for this request."));
        }
        Ok(model.clone())
    }

    pub(super) fn bind(&mut self, next: &Station, upgrade_from: Option<&str>) -> Result<()> {
        // A provider slot holds one credential and destination. Never move
        // an existing approval onto a replacement key or local endpoint.
        self.models
            .retain(|m| m.station.provider != next.provider || m.station.origin == next.origin);
        for m in &mut self.models {
            let s = &mut m.station;
            if s.provider == next.provider && s.version != next.version {
                // A confirmed extension of the same Vault key keeps discovery
                // preferences. A fresh key must be shared explicitly again.
                if upgrade_from != Some(s.version.as_str()) {
                    m.apps.clear();
                }
                s.version = next.version.clone();
                s.id = id()?;
            }
        }
        Ok(())
    }
    pub(super) fn add(&mut self, next: Station) -> Result<()> {
        if next.model.is_empty() {
            return Err(reject());
        }
        self.bind(&next, None)?;
        let mut apps = vec![];
        if let Some(i) = self
            .models
            .iter()
            .position(|m| m.station.provider == next.provider && m.station.model == next.model)
        {
            apps = self.models.remove(i).apps;
        }
        if self.models.len() >= 64 {
            return Err(denied("Remove a model before adding another."));
        }
        self.models.push(Model {
            station: next,
            apps,
        });
        Ok(())
    }

    pub(super) fn set_share(&mut self, app: &str, ids: &[String]) -> Result<()> {
        if app == SERVICE
            || app == envelope::HOST
            || pcp::names::AccountNumber::from_text(app).is_none()
        {
            return Err(denied("Enter a valid app account."));
        }
        if ids.len() > self.models.len()
            || ids
                .iter()
                .any(|k| !self.get(k).is_some_and(|s| s.connected))
        {
            return Err(denied(
                "The selected models changed. Refresh and try again.",
            ));
        }
        for m in &mut self.models {
            m.apps.retain(|a| a != app);
            if ids.contains(&m.station.id) {
                if m.apps.len() >= 128 {
                    return Err(denied(
                        "Review apps sharing this model before adding another.",
                    ));
                }
                m.apps.push(app.to_string());
                m.apps.sort_unstable();
            }
        }
        Ok(())
    }
}

pub(super) struct Sharing {
    pub app: String,
    pub options: Vec<Value>,
    pub expires: u64,
}

pub(super) async fn current() -> Result<Catalog> {
    let catalog = match Table::<Catalog>::new().get(&0).await? {
        Some(saved) => saved,
        // A previously connected model is private until explicitly shared.
        None => Catalog {
            models: Table::<Station>::new()
                .get(&0)
                .await?
                .into_iter()
                .map(|station| Model {
                    station,
                    apps: vec![],
                })
                .collect(),
        },
    };
    let active = board(|b, _| Ok(b.sync(catalog.clone())))?;
    for (provider, key) in active {
        abort(&provider, &key).await;
    }
    Ok(catalog)
}

// Only the owner view may edit the catalog. Serialize edits across the
// asynchronous table operations, including replies to sharing prompts.
pub(super) async fn edit(update: impl FnOnce(&mut Catalog) -> Result<()>) -> Result<()> {
    board(|b, _| {
        if b.editing {
            return Err(denied("Wait for the current model change to finish."));
        }
        b.editing = true;
        Ok(())
    })?;
    let result = async {
        let mut saved = current().await?;
        update(&mut saved)?;
        metadata::save(&saved).await?;
        let active = board(|b, _| Ok(b.sync(saved)))?;
        for (provider, key) in active {
            abort(&provider, &key).await;
        }
        Ok(())
    }
    .await;
    board(|b, _| {
        b.editing = false;
        result
    })
}

pub(super) fn describe(station: &Station, state: &Value, private: bool) -> Value {
    let mut row = station.config();
    let saved = if station.provider == apple::PROVIDER {
        station.model == apple::MODEL
            && station.origin == apple::ORIGIN
            && !station.version.is_empty()
    } else {
        station.matches(state) && state["version"] == station.version
    };
    row["ready"] = json!(saved && station.connected);
    if let Some(left) = state["remaining"].as_u64() {
        row["remaining"] = json!(left.min(72));
    }
    if private {
        row["saved"] = json!(saved);
        row["connected"] = json!(station.connected);
        row["id"] = json!(station.id);
    } else {
        row.as_object_mut().unwrap().remove("origin");
    }
    row
}

pub(super) async fn available(app: &str, ask: bool) -> Result<String> {
    let catalog = current().await?;
    let shared: Vec<_> = catalog.shared(app).collect();
    let prompt = ask && shared.is_empty();
    let targets = if prompt {
        catalog
            .models
            .iter()
            .map(|m| &m.station)
            .filter(|s| s.connected)
            .collect()
    } else {
        shared
    };
    let facts = metadata::read().await?;
    let mut rows = Vec::new();
    let mut states = BTreeMap::new();
    for s in targets {
        if s.provider == apple::PROVIDER {
            // Keep the shared list offline and silent. Only an explicit
            // AI setup action or approved inference contacts the extension.
            states.insert(s.provider.clone(), Value::Null);
        } else if !states.contains_key(&s.provider) {
            let state = credential(&s.provider, json!({"action":"status"}))
                .await
                .unwrap_or_default();
            states.insert(s.provider.clone(), state);
        }
        let mut row = describe(s, &states[&s.provider], prompt);
        metadata::annotate(&mut row, s, &facts);
        if row["ready"] == true {
            rows.push(row);
        }
    }
    if current().await? != catalog {
        return Err(reject());
    }
    if prompt && !rows.is_empty() {
        let key = board(|b, now| {
            if b.declined.contains_key(app) {
                return Err(Error::of(kind::DECLINED, "Model sharing declined."));
            }
            if let Some((key, _)) = b.sharing.iter().find(|(_, q)| q.app == app) {
                return Ok(key.clone());
            }
            if b.sharing.len() >= 16 {
                return Err(reject());
            }
            let key = id()?;
            b.sharing.insert(
                key.clone(),
                Sharing {
                    app: app.to_owned(),
                    options: rows,
                    expires: now + 3 * MINUTE,
                },
            );
            Ok(key)
        })?;
        let _ = host::present("request", key.clone()).await;
        return Err(Error::needs_user(
            SERVICE,
            &key,
            "Choose models to share with this app.",
        ));
    }
    let mut result = rows
        .first()
        .cloned()
        .unwrap_or_else(|| json!({"ready":false}));
    result["models"] = json!(rows);
    Ok(result.to_string())
}

pub(super) fn selected(connections: &str) -> Result<Vec<String>> {
    if connections.len() > 4096 {
        return Err(reject());
    }
    serde_json::from_str(connections).map_err(|_| reject())
}
