//! Preview reads only chosen files. Publication checks the supplied CID,
//! rechecks each file as it is streamed into Files, then uses the same
//! App Store and transaction approvals as the browser.
use super::{choose, read, Error, Progress, PsiDE, PsiDEHandler, Result, Value};
use crate::{activate, check_file, check_target, own_view, Listing};
use ipfs_core::{Cid, APP_MANIFEST};
use psibase_client_plugin::{envelope, host};
use std::cell::RefCell;
use std::collections::VecDeque;

struct Pending {
    account: String,
    folder: String,
    total: u64,
    cid: String,
    listing: Option<Listing>,
    files: VecDeque<(String, host::Picked, [u8; 32])>,
}

// Only a command from this view can continue a publication. No persisted
// authority across plugin restarts. A failure discards the continuation.
thread_local! { static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) }; }

pub(super) async fn begin(account: String, publish: Option<String>) -> Result<Progress> {
    own_view()?;
    PENDING.with(|p| p.take());
    if !envelope::valid_app(&account) {
        return Err(Error::new("Choose the app account."));
    }
    if publish.is_some() {
        check_target(&account, "release")?;
    }
    let files = choose("Choose a built release folder").await?;
    if !files.contains_key(APP_MANIFEST) || !files.contains_key("site/index.html") {
        return Err(Error::new(
            "Choose a release containing psibase.json and site/index.html.",
        ));
    }
    let mut total = 0;
    for (path, f) in &files {
        let top = path.split('/').next().unwrap_or_default();
        if top == "server"
            && !matches!(
                path.as_str(),
                "server/service.wasm"
                    | "server/service.schema.json"
                    | "server/query.wasm"
                    | "server/query.schema.json"
            )
        {
            return Err(Error::new("This App Store command supports a site, server/service.wasm and an optional server/query.wasm (+1), each with its schema. Multi-account releases require separate approvals."));
        }
        let allowed = ipfs_core::APP_RESERVED.contains(&top)
            || matches!(
                top,
                "site" | "source" | "schema" | "interfaces" | "client-plugin"
            )
            || path == "build-profile.json";
        if !allowed
            || f.size > ipfs_client_api::apps::MAX_FILE as u64
            || matches!(
                path.rsplit('.')
                    .next()
                    .unwrap_or_default()
                    .to_ascii_lowercase()
                    .as_str(),
                "key" | "pem" | "p12" | "pfx"
            )
        {
            return Err(Error::new(
                "Supply a built site with only release files up to 1 MiB each.",
            ));
        }
        total += f.size;
    }
    let mut listing = None;
    let mut entries = Vec::new();
    let mut pending = VecDeque::new();
    for (path, file) in &files {
        let bytes = read(file).await?;
        check_file(&account, path, &bytes, total)?;
        if path == APP_MANIFEST {
            let manifest: Value =
                serde_json::from_slice(&bytes).map_err(|_| Error::new("Invalid manifest."))?;
            for module in ["service", "query"] {
                let wasm = format!("server/{module}.wasm");
                let declared = manifest["code"].get(&wasm).is_some();
                if declared != files.contains_key(&wasm)
                    || declared != files.contains_key(&format!("server/{module}.schema.json"))
                {
                    return Err(Error::new(
                        "Each declared service needs its matching Wasm and schema.",
                    ));
                }
            }
        } else if path == "profile.json" {
            let text =
                std::str::from_utf8(&bytes).map_err(|_| Error::new("Invalid profile.json."))?;
            let profile = psibase::app_profile::AppProfile::parse(text)
                .map_err(|_| Error::new("Invalid profile.json."))?;
            listing = Some(Listing {
                title: profile.name,
                summary: profile.summary,
                category: profile.category,
            });
        }
        let digest = ipfs_core::sha256(&bytes);
        entries.push((path.clone(), Cid::raw(digest), file.size));
        pending.push_back((path.clone(), file.clone(), digest));
    }
    let root = ipfs_core::build_folders(&entries, &[])
        .map_err(Error::new)?
        .pop()
        .ok_or_else(|| Error::new("Empty release."))?
        .cid;
    let cid = root.to_string();
    let mut lines = vec![format!(
        "@{account} · {} files · {total} bytes · {cid}",
        entries.len()
    )];
    let Some(reviewed) = publish else {
        if let Some(card) = listing {
            lines.push(format!("Listing {:?} · {:?}", card.title, card.category));
        }
        lines.extend(
            entries
                .iter()
                .map(|(path, _, size)| format!("{size:>8}  {path:?}")),
        );
        lines.push(format!(
            "Preview only. To submit for approval, repeat with --publish {cid}"
        ));
        return Ok(Progress::done(lines));
    };
    if reviewed != cid {
        return Err(Error::new(
            "The folder differs from the reviewed CID. Preview it again.",
        ));
    }
    let folder = format!("release-{}", psio::to_hex_lower(root.to_bytes()));
    check_target(&account, &folder)?;
    PENDING.with(|p| {
        p.replace(Some(Pending {
            account,
            folder,
            total,
            cid,
            listing,
            files: pending,
        }))
    });
    Ok(Progress::more(lines))
}

pub(super) async fn next() -> Result<Progress> {
    own_view()?;
    let mut state = PENDING
        .with(|p| p.take())
        .ok_or_else(|| Error::new("No deployment in progress."))?;
    check_target(&state.account, &state.folder)?;
    if let Some((path, file, digest)) = state.files.pop_front() {
        let bytes = read(&file).await?;
        if ipfs_core::sha256(&bytes) != digest {
            return Err(Error::new("A file changed. Preview the release again."));
        }
        PsiDE
            .stage(
                state.account.clone(),
                state.folder.clone(),
                path.clone(),
                bytes,
                state.total,
            )
            .await?;
        PENDING.with(|p| p.replace(Some(state)));
        return Ok(Progress::more(vec![format!("Staged {path:?}")]));
    }
    let cid = activate(state.account, state.folder, state.listing, Some(&state.cid)).await?;
    Ok(Progress::done(vec![format!("Published {cid}")]))
}
