//! Terminal commands share the same owner checks and persistent catalog as the AI view.
//! Never impersonate a requesting app or hand an API key to a command.
use super::*;

pub(super) fn help() -> Progress {
    Progress::done(
        [
            "clpsi ai models",
            "clpsi ai share APP PROVIDER/MODEL",
            "clpsi ai unshare APP PROVIDER/MODEL",
            "clpsi ai connect PROVIDER MODEL [--origin http://127.0.0.1:PORT]",
            "clpsi ai disconnect PROVIDER",
            "Use --origin only for a local model server. Enter credentials only in Vault.",
            "Connections require a host with Vault HTTP support. You can also use AI in Home.",
            "Share a model with an app, then ask from that app and review the inference request.",
        ]
        .map(String::from)
        .to_vec(),
    )
}

pub(super) fn models(catalog: &Catalog) -> Progress {
    let mut lines = Vec::new();
    for row in &catalog.models {
        let station = &row.station;
        // This is the saved catalog. Readiness needs a separate Vault request.
        let sharing = if !station.connected {
            "disconnected".into()
        } else if row.apps.is_empty() {
            "private".into()
        } else {
            format!("shared with {}", row.apps.join(", "))
        };
        lines.push(format!(
            "{}/{}  {}",
            station.provider, station.model, sharing
        ));
    }
    if lines.is_empty() {
        lines.push("No models saved in this client.".into());
    }
    Progress::done(lines)
}

// Resolve and update within the same catalog edit. Do not replace unrelated shares
// with a stale list captured before an asynchronous table read.
fn change(catalog: &mut Catalog, app: &str, model: &str, add: bool) -> Result<()> {
    let mut matched = catalog
        .models
        .iter()
        .map(|m| &m.station)
        .filter(|s| model == format!("{}/{}", s.provider, s.model));
    let station = matched
        .next()
        .ok_or_else(|| denied("Choose a saved model from clpsi ai models."))?;
    if matched.next().is_some() {
        return Err(denied("Choose an unambiguous provider/model pair."));
    }
    if add && !station.connected {
        return Err(denied("Connect the model before sharing it."));
    }
    let mut ids: Vec<_> = catalog
        .shared(app)
        .filter(|s| s.id != station.id)
        .map(|s| s.id.clone())
        .collect();
    if add {
        ids.push(station.id.clone());
    }
    catalog.set_share(app, &ids)
}

pub(super) async fn sharing(app: String, model: String, add: bool) -> Result<Progress> {
    owner()?;
    edit(|c| change(c, &app, &model, add)).await?;
    Ok(Progress::done(vec![if add {
        "Model shared. Inference still requires approval."
    } else {
        "Model removed from this app’s shared set."
    }
    .into()]))
}

fn config(provider: String, model: String, origin: Option<String>) -> Result<Value> {
    slot(&provider)?;
    if (provider == "local") != origin.is_some() {
        return Err(denied(
            "Supply --origin only for a local server, including the port.",
        ));
    }
    let cfg = json!({"provider":provider, "model":model, "origin":origin});
    label(&cfg, "model", 160)?;
    Station::provider_origin(&provider, &cfg)?;
    Ok(cfg)
}
fn connection_error() -> Error {
    denied("AI needs Vault HTTP support and your approval. Open AI in Home to manage browser credentials.")
}

pub(super) async fn connect(
    provider: String,
    model: String,
    origin: Option<String>,
) -> Result<Progress> {
    owner()?;
    let config = config(provider, model, origin)?;
    let reply = Ai
        .connect(config.to_string())
        .await
        .map_err(|_| connection_error())?;
    if parse(&reply)?["ready"] != true {
        return Err(connection_error());
    }
    Ok(Progress::done(vec![
        "Model connected. Use clpsi ai share APP PROVIDER/MODEL to share it.".into(),
    ]))
}

pub(super) async fn disconnect(provider: String) -> Result<Progress> {
    owner()?;
    slot(&provider)?;
    Ai.forget_provider(provider)
        .await
        .map_err(|_| connection_error())?;
    Ok(Progress::done(vec!["Provider disconnected.".into()]))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fixture(provider: &str, model: &str) -> Station {
        Station::from_config(&json!({"provider":provider,"model":model})).unwrap()
    }
    #[test]
    fn sharing_is_explicit_and_preserves_the_other_app_and_model() {
        let mut cat = Catalog::default();
        cat.add(fixture("openai", "same")).unwrap();
        cat.add(fixture("grok", "same")).unwrap();
        assert!(change(&mut cat, "editor", "same", true).is_err());
        assert!(change(&mut cat, SERVICE, "openai/same", true).is_err());
        change(&mut cat, "editor", "openai/same", true).unwrap();
        change(&mut cat, "editor", "grok/same", true).unwrap();
        change(&mut cat, "game", "grok/same", true).unwrap();
        change(&mut cat, "editor", "grok/same", false).unwrap();
        assert_eq!(
            cat.shared("editor")
                .map(|s| s.provider.as_str())
                .collect::<Vec<_>>(),
            ["openai"]
        );
        assert_eq!(cat.shared("game").count(), 1);
        assert_eq!(
            models(&cat).lines,
            [
                "openai/same  shared with editor",
                "grok/same  shared with game"
            ]
        );
    }

    #[test]
    fn a_model_name_cannot_impersonate_another_provider() {
        let mut cat = Catalog::default();
        cat.add(fixture("grok", "openai/test")).unwrap();
        assert!(change(&mut cat, "editor", "openai/test", true).is_err());
        assert!(change(&mut cat, "editor", "grok/openai/test", true).is_ok());
        cat.models[0].station.connected = false;
        assert!(change(&mut cat, "game", "grok/openai/test", true).is_err());
    }

    #[test]
    fn terminal_uses_the_provider_route_policy() {
        let cfg = |p: &str, o: Option<&str>| {
            config(p.into(), "test".into(), o.map(String::from))
                .and_then(|v| Station::from_config(&v))
        };
        assert!(cfg("local", Some("http://127.0.0.1:1111")).is_ok());
        assert!(cfg("local", Some("http://example.org:1111")).is_err());
        assert!(cfg("openai", Some("http://localhost:1111")).is_err());
        assert!(cfg("local", None).is_err());
        assert!(cfg("other", None).is_err());
    }
}
