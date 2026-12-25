//! The broker delivers the asking plugin's call again after the owner
//! decides. Only the exact request may use the decision, and only once.
use crate::{api::ReleaseRequest, Service};
use psibase::{files_format::Cid, services::ipfs, ServiceWrapper};
use psibase_client_plugin::{self as pcp, envelope, host, kind, table, Error, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};

const STORE: &str = "appstore";
const LIFETIME_MS: u64 = 5 * 60 * 1000;

/// At most one pending or approved release per account. A changed CID,
/// caller or folder invalidates a previous request, including its dialog.
#[derive(Debug, Clone, Default, PartialEq, Eq, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Approval {
    pub request: ReleaseRequest,
    chain: String,
    created: u64,
    choice: Option<bool>,
}
table!(Approval, persistent, String, |row| row
    .request
    .account
    .clone());

impl Approval {
    fn current(&self) -> bool {
        let now = pcp::now_ms();
        self.chain == pcp::rt::chain()
            && self.request.account == host::user()
            && now >= self.created
            && now - self.created < LIFETIME_MS
    }
}

fn unavailable() -> Error {
    Error::of(
        kind::REFUSED,
        "This release request is unavailable or has expired.",
    )
}

fn account() -> Result<String> {
    let account = host::user();
    if account.is_empty() || pcp::rt::chain().is_empty() {
        return Err(Error::of(
            kind::NOT_SIGNED_IN,
            "Sign in to publish a release.",
        ));
    }
    Ok(account)
}

pub async fn pending(id: &str) -> Result<Approval> {
    if host::service() != STORE || host::sender() != "appstore/view" || host::origin() != STORE {
        return Err(unavailable());
    }
    Table::<Approval>::new()
        .get(&account()?)
        .await?
        .filter(|row| row.current() && row.choice.is_none() && row.request.id == id)
        .ok_or_else(unavailable)
}

pub async fn answer(id: String, allow: bool) -> Result<()> {
    let old = pending(&id).await?;
    let next = Approval {
        choice: Some(allow),
        ..old.clone()
    };
    if !Table::<Approval>::new().put_if(&next, Some(&old)).await? {
        return Err(unavailable());
    }
    // A dock retries the suspended call. A standalone approval returns
    // only to the stamped asking app's own root, never a caller-supplied URL.
    let _ = host::dismiss(id.clone()).await;
    let _ = host::dismiss_to(id, old.request.app, "/").await;
    Ok(())
}

async fn present(request: &ReleaseRequest) -> Result<()> {
    let _ = host::present("request", request.id.clone()).await;
    Err(Error::needs_user(
        STORE,
        &request.id,
        "Review this site release in App Store.",
    ))
}

pub async fn request_release(tx: u64, name: String, expected: String) -> Result<()> {
    let app = host::sender();
    if host::service() != STORE
        || !envelope::valid_app(&app)
        || app == STORE
        || app == envelope::HOST
        || app != host::origin()
    {
        return Err(Error::of(
            kind::REFUSED,
            "Only the asking app's own plugin can request a release.",
        ));
    }
    let account = account()?;
    let folder = format!("/apps/{app}/{name}");
    if ipfs::release_path(&folder).is_none()
        || !Cid::parse(&expected).is_some_and(|id| !id.is_raw() && id.to_string() == expected)
    {
        return Err(Error::new(
            "Choose an app release folder and its exact content ID.",
        ));
    }

    let table = Table::<Approval>::new();
    let previous = table.get(&account).await?;
    let mut request = ReleaseRequest {
        account,
        app,
        folder,
        expected,
        id: String::new(),
    };
    if let Some(row) = previous.as_ref() {
        request.id.clone_from(&row.request.id);
        if row.current() && row.request == request {
            let Some(allow) = row.choice else {
                return present(&request).await;
            };
            // A second tab, replacement, or lost transaction can never reuse a
            // decision. Even a failed add consumes the approval.
            if !table.erase_if(&request.account, row).await? || !row.current() {
                return Err(unavailable());
            }
            if !allow {
                return Err(Error::of(kind::DECLINED, "You declined this site release."));
            }
            let action = Service::pack().release(request.folder, request.expected);
            return host::join_transaction(tx)
                .add_allowed(
                    action.method.to_string(),
                    action.rawData,
                    host::Allowed::Once,
                )
                .await;
        }
    }
    request.id = request_id()?;
    let next = Approval {
        request,
        chain: pcp::rt::chain(),
        created: pcp::now_ms(),
        choice: None,
    };
    if !table.put_if(&next, previous.as_ref()).await? || !next.current() {
        return Err(unavailable());
    }
    present(&next.request).await
}

/// A random handle identifies a record and grants no authority itself.
fn request_id() -> Result<String> {
    let mut bytes = [0u8; 16];
    #[cfg(target_arch = "wasm32")]
    {
        #[link(wasm_import_module = "wasi_snapshot_preview1")]
        extern "C" {
            fn random_get(buffer: *mut u8, length: usize) -> i32;
        }
        if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
            return Err(Error::new("The host could not create a request ID."));
        }
    }
    #[cfg(not(target_arch = "wasm32"))]
    {
        use std::io::Read;
        std::fs::File::open("/dev/urandom")
            .and_then(|mut f| f.read_exact(&mut bytes))
            .map_err(|_| Error::new("The host could not create a request ID."))?;
    }
    Ok(bytes.iter().map(|b| format!("{b:02x}")).collect())
}
