//! Tickets' single model for the web and terminal. The broker supplies
//! every identity. Cross-app actions remain with the owning plugin.
#[path = "tickets_node.rs"]
mod node;
#[path = "tickets_pass.rs"]
pub mod pass;
#[path = "tickets_picture.rs"]
pub mod picture;
use api::{ApiHandler, Price};
use nft_client_api as nft;
use picture::Pending;
use psibase_client_plugin::{self as pcp, envelope, host, kind, live::Live, Error, Remote, Result};
use psio::to_pssz;
pub use tickets_client_api as api;
use tokens_client_api as wallet;

struct Tickets;
fn own() -> Result<()> {
    if host::service() != api::SERVICE
        || host::origin() != api::SERVICE
        || !envelope::is_view(&host::sender())
    {
        return Err(Error::new("Only the Tickets view may make this request"));
    }
    Ok(())
}
fn signed() -> Result<String> {
    own()?;
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "Sign in to use Tickets"));
    }
    Ok(user)
}
fn nft() -> nft::api::Proxy<Remote> {
    nft::api::Proxy(Remote::new(nft::SERVICE))
}
fn wallet() -> wallet::api::Proxy<Remote> {
    wallet::api::Proxy(Remote::new(wallet::SERVICE))
}
fn commitment(key: &[u8]) -> Result<()> {
    if !matches!(key.len(), 0 | 32) {
        return Err(Error::new("The device commitment must be 32 bytes"));
    }
    Ok(())
}
async fn act(method: &str, data: Vec<u8>) -> Result<String> {
    let mut tx = host::transaction();
    tx.add(method, data);
    let pending = Pending::start();
    let applied = tx.submit().await?;
    pending.included(if method == "bind" {
        applied.block.as_ref().map(|b| b.number)
    } else {
        None
    });
    Ok(applied.id)
}
async fn finish(tx: host::SharedTransaction, ready: Result<()>) -> Result<String> {
    if let Err(e) = ready {
        let _ = tx.drop().await;
        return Err(e);
    }
    let pending = Pending::start();
    let applied = tx.submit().await?;
    pending.included(applied.block.as_ref().map(|b| b.number));
    Ok(applied.id)
}
async fn take(tx: &host::SharedTransaction, id: u32, key: Vec<u8>) -> Result<()> {
    nft()
        .accept(tx.handle(), id, "Accept ticket".to_string())
        .await?;
    if !key.is_empty() {
        tx.add("bind", to_pssz(&(id, 0u64, key))).await?
    }
    Ok(())
}
fn quotes(prices: Vec<Price>) -> Vec<tickets_core::Price> {
    prices
        .into_iter()
        .map(|p| tickets_core::Price {
            token: p.token,
            amount: p.amount,
        })
        .collect()
}

impl ApiHandler for Tickets {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        if host::sender() != envelope::HOST {
            return Err(Error::new("The broker signs you in"));
        }
        picture::login();
        Ok(())
    }
    async fn pql(&self, query: Vec<u8>) -> Result<Vec<u8>> {
        own()?;
        picture::pql(query).await
    }
    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        own()?;
        picture::live(query).await
    }
    async fn create(
        &self,
        title: String,
        venue: String,
        zone: String,
        starts: u32,
        ends: u32,
        sale: u32,
        capacity: u32,
        prices: Vec<Price>,
        brochure: String,
    ) -> Result<String> {
        signed()?;
        act(
            "create",
            to_pssz(&(
                title,
                venue,
                zone,
                starts,
                ends,
                sale,
                capacity,
                quotes(prices),
                brochure,
            )),
        )
        .await
    }
    async fn assign(&self, event: u64, account: String, active: bool) -> Result<String> {
        signed()?;
        let who = host::account_of(account.trim().trim_start_matches('@'))
            .await?
            .ok_or_else(|| Error::new("That account is not registered"))?;
        act(
            "assign",
            to_pssz(&(event, psibase::AccountNumber::new(who.value), active)),
        )
        .await
    }
    async fn candidate(&self) -> Result<u32> {
        signed()?;
        Ok(u32::from_le_bytes(random_bytes()?).max(1))
    }
    async fn buy(
        &self,
        event: u64,
        id: u32,
        revision: u64,
        resale: bool,
        token: u32,
        amount: u64,
        key: Vec<u8>,
    ) -> Result<u32> {
        let user = signed()?;
        commitment(&key)?;
        if id == 0 {
            return Err(Error::new("Choose a nonzero NFT number"));
        }
        // Obtain both decisions before asking either plugin to spend
        // its one-time approval on the shared transaction.
        nft()
            .prepare_accept(id, "Accept ticket".to_string())
            .await?;
        let written = wallet().to_decimal(token, amount).await?;
        let tx = host::open_transaction().await?;
        let ready = async {
            tx.add("open", to_pssz(&(token,))).await?;
            if !wallet()
                .request_payment(
                    tx.handle(),
                    token,
                    written,
                    wallet::Address::own(&user),
                    wallet::Address::held(api::SERVICE, &user, 16),
                    format!("Ticket {id} for event {event}"),
                    None,
                    "/".into(),
                )
                .await?
            {
                return Err(Error::of(kind::DECLINED, "Payment declined"));
            }
            tx.add(
                "buy",
                to_pssz(&(event, id, revision, resale, token, amount)),
            )
            .await?;
            take(&tx, id, key).await
        }
        .await;
        finish(tx, ready).await?;
        Ok(id)
    }
    async fn send(&self, id: u32, to: String) -> Result<String> {
        signed()?;
        let recipient = to.trim().trim_start_matches('@');
        host::account_of(recipient)
            .await?
            .ok_or_else(|| Error::new("That account is not registered"))?;
        let tx = host::open_transaction().await?;
        let ready = nft()
            .offer(tx.handle(), id, recipient.into(), "Ticket gift".into())
            .await;
        finish(tx, ready).await
    }
    async fn accept(&self, id: u32, key: Vec<u8>) -> Result<String> {
        signed()?;
        commitment(&key)?;
        let tx = host::open_transaction().await?;
        let ready = take(&tx, id, key).await;
        finish(tx, ready).await
    }
    async fn list(&self, id: u32, prices: Vec<Price>) -> Result<String> {
        signed()?;
        let tx = host::open_transaction().await?;
        let ready = async {
            nft()
                .offer(
                    tx.handle(),
                    id,
                    api::SERVICE.to_string(),
                    "List ticket for resale".into(),
                )
                .await?;
            tx.add("list", to_pssz(&(id, quotes(prices)))).await
        }
        .await;
        finish(tx, ready).await
    }
    async fn withdraw(&self, id: u32) -> Result<String> {
        signed()?;
        let tx = host::open_transaction().await?;
        let ready = nft()
            .withdraw(tx.handle(), id, "Withdraw ticket".into())
            .await;
        finish(tx, ready).await
    }
    async fn bind(&self, id: u32, revision: u64, key: Vec<u8>) -> Result<String> {
        signed()?;
        commitment(&key)?;
        act("bind", to_pssz(&(id, revision, key))).await
    }
    async fn consume(&self, event: u64, code: Vec<u8>) -> Result<String> {
        signed()?;
        let who = pcp::rt::user_number().value;
        let pass = pass::Presentation::decode(&code)?;
        let id = pass.id;
        let context = picture::context(event, id).await?;
        let evidence = pass.evidence(event, &context)?;
        let scan = u64::from_le_bytes(random_bytes()?).max(1);
        let mut tx = host::transaction();
        tx.add("consume", to_pssz(&(event, id, pass.issued, scan)));
        tx.evidence("verify-tkt", evidence.claim, evidence.proof);
        let pending = Pending::start();
        match tx.submit().await {
            Ok(sent) if sent.block.as_ref().is_some_and(|b| b.number > 0) => {
                pending.included(None);
            }
            Err(e)
                if [
                    kind::CHAIN,
                    kind::DECLINED,
                    kind::NOT_SIGNED_IN,
                    kind::OUT_OF_FUEL,
                    kind::KEY_REPLACED,
                ]
                .contains(&e.kind()) =>
            {
                return Err(if e.text().contains("code expired") {
                    Error::new("Code expired · Ask for a refresh")
                } else {
                    e
                });
            }
            _ => {
                // A lost response can be reconciled only with the exact
                // attempt. Someone else's success is never an admission.
                if !picture::receipt(event, id).await?.is_some_and(|r| {
                    r.event == event
                        && r.id == id
                        && r.scan == scan
                        && r.usher.value == who
                        && r.block > 0
                }) {
                    return Err(Error::of(
                        kind::UNKNOWN_OUTCOME,
                        "Admission unconfirmed. Do not admit.",
                    ));
                }
                pending.included(None);
            }
        }
        Ok("Admit one".into())
    }
}
/// `n` bytes of the host's randomness (WASI `random_get`, which every
/// host of client plugins gives).
#[cfg(target_arch = "wasm32")]
fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    #[link(wasm_import_module = "wasi_snapshot_preview1")]
    extern "C" {
        fn random_get(buffer: *mut u8, length: usize) -> i32;
    }
    let mut bytes = [0u8; N];
    if unsafe { random_get(bytes.as_mut_ptr(), bytes.len()) } != 0 {
        return Err(Error::new("the host gave no randomness"));
    }
    Ok(bytes)
}

#[cfg(not(target_arch = "wasm32"))]
fn random_bytes<const N: usize>() -> Result<[u8; N]> {
    use std::io::Read;
    let mut bytes = [0u8; N];
    std::fs::File::open("/dev/urandom")
        .and_then(|mut f| f.read_exact(&mut bytes))
        .map_err(|_| Error::new("no randomness"))?;
    Ok(bytes)
}

pcp::export! {
    contract: 2,
    interfaces:[api::api::Tag],tables:[],
    dispatch: |m: pcp::Incoming| async move {
        if let Some(result)=client_picture::host_message(&m){return result}
        api::api_dispatch(&Tickets,&m.method,&m.body).await
    },
}
