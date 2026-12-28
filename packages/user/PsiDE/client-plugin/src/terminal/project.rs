//! Local input checks only. Never use a matching digest as a claim that
//! a package was rebuilt or that a network still serves the same ABI.
use super::{host, read, Error, Folder, Progress, Result, Value};

const WEB: &[u8] = include_bytes!("../../../templates/react/pside.lock");
const RUST: &[u8] = include_bytes!("../../../templates/rust/pside.lock");
const CPP: &[u8] = include_bytes!("../../../templates/cpp/pside.lock");
const CARGO: &[u8] = include_bytes!("../../../ide/examples/tickets/pside.lock");

fn describe(pin: &[u8]) -> Result<String> {
    let pin: Value = serde_json::from_slice(pin).map_err(|_| Error::new("Invalid bundled pin."))?;
    Ok(format!(
        "{}  {}",
        pin["profile"].as_str().unwrap_or(""),
        pin["sdk"].as_str().unwrap_or("")
    ))
}

pub(super) fn sdk() -> Result<Progress> {
    let mut lines = vec!["SDK pins bundled with this PsiDE plugin".into()];
    for pin in [WEB, RUST, CPP, CARGO] {
        lines.push(describe(pin)?);
    }
    Ok(Progress::done(lines))
}

async fn json(files: &Folder, path: &str) -> Result<Value> {
    let file = files
        .get(path)
        .ok_or_else(|| Error::new(format!("Missing {path}.")))?;
    serde_json::from_slice(&read(file).await?).map_err(|_| Error::new(format!("Invalid {path}.")))
}

async fn project_pin(files: &Folder) -> Result<&'static [u8]> {
    // Keep selection aligned with ide/provenance.mjs::profile.
    let project = json(files, "pside.json").await?;
    let pin = if project.get("selfHost").is_some() {
        return Err(Error::new("Use PsiDE or psidk for self-hosted projects."));
    } else if project.get("cargo").is_some() {
        CARGO
    } else {
        match (project.get("rust"), project.get("cpp")) {
            (Some(_), Some(_)) => return Err(Error::new("Use one module language per project.")),
            (Some(_), None) => RUST,
            (None, Some(_)) => CPP,
            (None, None) => WEB,
        }
    };
    for key in ["entry", "rust", "cpp"] {
        if key == "entry" || project.get(key).is_some() {
            let path = project[key]
                .as_str()
                .ok_or_else(|| Error::new(format!("Missing {key} in pside.json.")))?;
            if !files.contains_key(path) {
                return Err(Error::new(format!(
                    "Missing source file for {key} in pside.json."
                )));
            }
        }
    }
    if files.contains_key("pside.lock")
        && json(files, "pside.lock").await?
            != serde_json::from_slice::<Value>(pin)
                .map_err(|_| Error::new("Invalid bundled pin."))?
    {
        return Err(Error::new("The project's pside.lock differs from the bundled SDK. Use the matching SDK or review and upgrade the project in PsiDE."));
    }
    Ok(pin)
}

pub(super) async fn export_pin(files: &Folder) -> Result<Progress> {
    let pin = project_pin(files).await?;
    let file = host::save_file("pside.lock")
        .await?
        .ok_or_else(|| Error::new("Save cancelled."))?;
    host::write_file(file.handle, 0, pin.to_vec()).await?;
    host::finish_file(file.handle).await?;
    Ok(Progress::done(vec![format!("Saved {}", describe(pin)?)]))
}

pub(super) async fn inspect(files: &Folder, audit: bool) -> Result<Progress> {
    let mut lines = Vec::new();
    if audit {
        let pin = project_pin(files).await?;
        if !files.contains_key("pside.lock") {
            return Err(Error::new(
                "Missing pside.lock. Run clpsi pside lock PROJECT -o pside.lock.",
            ));
        }
        let path = if files.contains_key("psibase.json") {
            "psibase.json"
        } else {
            "release/psibase.json"
        };
        let manifest = json(files, path).await?;
        let account = manifest["account"]
            .as_str()
            .filter(|name| psibase_client_plugin::envelope::valid_app(name))
            .ok_or_else(|| Error::new("Invalid account in psibase.json."))?;
        lines.push(format!(
            "@{account} · {} files · source entry and manifest found",
            files.len()
        ));
        lines.push(describe(pin)?);
    }
    if !files.contains_key("dependencies.lock") {
        if files
            .keys()
            .any(|path| path.starts_with("deps/") && path.ends_with("/contract.json"))
        {
            return Err(Error::new(
                "Missing dependencies.lock for local interfaces.",
            ));
        }
        lines.push("No dependency pins.".into());
    } else {
        let lock = json(files, "dependencies.lock").await?;
        let invalid = || Error::new("Invalid dependencies.lock.");
        let interfaces = lock["interfaces"].as_object().ok_or_else(invalid)?;
        let libraries = lock["libraries"].as_object().ok_or_else(invalid)?;
        if lock["format"] != 1 || interfaces.len() > 128 || libraries.len() > 128 {
            return Err(invalid());
        }
        lines.push(format!(
            "{} pinned interfaces · {} pinned libraries",
            interfaces.len(),
            libraries.len()
        ));
        for (account, item) in interfaces {
            if psibase::AccountNumber::from_exact(account).is_err() {
                return Err(invalid());
            }
            let path = format!("deps/{account}/contract.json");
            let bytes = read(
                files
                    .get(&path)
                    .ok_or_else(|| Error::new(format!("Missing {path}.")))?,
            )
            .await?;
            let digest = psio::to_hex_lower(ipfs_core::sha256(&bytes));
            if item["sha256"] != digest {
                return Err(Error::new(format!("Changed contract for @{account}.")));
            }
            let schema: Value = serde_json::from_slice(&bytes)
                .map_err(|_| Error::new(format!("Invalid {path}.")))?;
            if schema["service"] != *account {
                return Err(Error::new(format!("Wrong service in {path}.")));
            }
            let mut methods = Vec::new();
            for method in item["methods"].as_array().ok_or_else(invalid)? {
                let name = method.as_str().ok_or_else(invalid)?;
                if name.is_empty()
                    || !name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
                    || schema["actions"].get(name).is_none()
                {
                    return Err(Error::new(format!(
                        "Unknown method in dependency @{account}."
                    )));
                }
                methods.push(name);
            }
            lines.push(format!("@{account}  {}  {digest}", methods.join(", ")));
        }
        for (id, pin) in libraries {
            if id.is_empty()
                || id.len() > 63
                || !id
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
                || !id.as_bytes()[0].is_ascii_alphabetic()
                || !pin["publisher"]
                    .as_str()
                    .is_some_and(|s| psibase::AccountNumber::from_exact(s).is_ok())
            {
                return Err(invalid());
            }
            let digest = fingerprint(files, &format!("libraries/{id}/")).await?;
            if pin["sha256"] != digest {
                return Err(Error::new(format!("Missing or modified library {id}.")));
            }
            lines.push(format!("{id}  {digest}"));
        }
    }
    lines.push(
        "Local checks only. Use psidk for a full audit or network compatibility checks.".into(),
    );
    Ok(Progress::done(lines))
}

// See ide/files.mjs::fingerprint. JS compares UTF-16 code units, and
// JSON.stringify emits exactly this compact list of pairs without a newline.
async fn fingerprint(files: &Folder, prefix: &str) -> Result<String> {
    let mut list = Vec::new();
    for (path, f) in files.range(prefix.to_string()..) {
        let Some(relative) = path.strip_prefix(prefix) else {
            break;
        };
        list.push((
            relative,
            psio::to_hex_lower(ipfs_core::sha256(&read(f).await?)),
        ));
    }
    if list.is_empty() {
        return Err(Error::new("Empty project or missing library."));
    }
    list.sort_by(|a, b| a.0.encode_utf16().cmp(b.0.encode_utf16()));
    Ok(psio::to_hex_lower(ipfs_core::sha256(
        &serde_json::to_vec(&list)
            .map_err(|_| Error::new("Unable to encode the source fingerprint."))?,
    )))
}

// Check the component-to-source mapping before hashing as in ide/layout.mjs.
// No module or script from the project is executed.
fn check_components(project: &Value, files: &Folder, account: &str) -> Result<()> {
    let Some(parts) = project.get("components") else {
        return Ok(());
    };
    let invalid = || Error::new("Invalid application component in pside.json.");
    let parts = parts
        .as_array()
        .filter(|v| (1..=64).contains(&v.len()))
        .ok_or_else(invalid)?;
    let mut seen = std::collections::BTreeSet::new();
    let mut ui = false;
    for part in parts {
        let source = part["source"].as_str().ok_or_else(invalid)?;
        let lang = part["language"].as_str().ok_or_else(invalid)?;
        let suffix = match lang {
            "rust" => ".rs",
            "cpp" => ".cpp",
            "tsx" => ".tsx",
            _ => return Err(invalid()),
        };
        if !files.contains_key(source) || !seen.insert(source) || !source.ends_with(suffix) {
            return Err(Error::new(
                "A component source is missing, repeated or has the wrong extension.",
            ));
        }
        if !part["dependencies"]
            .as_array()
            .is_some_and(|d| d.iter().all(|v| v.as_str().is_some_and(|s| !s.is_empty())))
            || !part["account"]
                .as_str()
                .is_some_and(|name| psibase::AccountNumber::from_exact(name).is_ok())
        {
            return Err(invalid());
        }
        match part["role"].as_str() {
            Some("ui") => ui |= project["entry"] == source && part["account"] == account,
            Some("module") if project[lang] == source && part["account"] == account => {}
            Some("service" | "query" | "verify" | "plugin" | "api" | "types" | "cli") => {}
            _ => return Err(invalid()),
        }
    }
    if !ui {
        return Err(Error::new(
            "The UI component must match the app entry point.",
        ));
    }
    Ok(())
}

pub(super) async fn preflight(mut files: Folder) -> Result<String> {
    // The SDK snapshot excludes hidden entries and generated dependency trees.
    files.retain(|name, _| {
        !name
            .split('/')
            .any(|part| part.starts_with('.') || matches!(part, "node_modules" | "target"))
    });
    let mut total = 0;
    for (path, file) in &files {
        total += file.size;
        if total > 64 * 1024 * 1024 || files.len() > 4096 {
            return Err(Error::new(
                "The source snapshot exceeds 64 MiB or 4,096 files.",
            ));
        }
        if path.len() > 512
            || path.split('/').count() > 12
            || path.split('/').any(|part| {
                part.len() > 255
                    || part.trim() != part
                    || part.contains(':')
                    || part == "__proto__"
                    || part.rsplit_once('.').is_some_and(|(_, ext)| {
                        matches!(
                            ext.to_ascii_lowercase().as_str(),
                            "pem" | "pfx" | "p12" | "key"
                        )
                    })
            })
        {
            return Err(Error::new(
                "Remove nonportable paths and key material from the source folder.",
            ));
        }
    }
    inspect(&files, true).await?;
    let project = json(&files, "pside.json").await?;
    let manifest = json(
        &files,
        if files.contains_key("psibase.json") {
            "psibase.json"
        } else {
            "release/psibase.json"
        },
    )
    .await?;
    check_components(
        &project,
        &files,
        manifest["account"].as_str().unwrap_or_default(),
    )?;
    fingerprint(&files, "").await
}
