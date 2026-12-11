use crate::{
    services::{packages, transact},
    AccountNumber, ActionFormatter, SchemaFetcher, ServiceSchema, SignedTransaction, TransactionTrace,
};
use anyhow::Context;
use async_graphql::{InputObject, SimpleObject};
use async_trait::async_trait;
use custom_error::custom_error;

use indicatif::ProgressBar;
use reqwest::Url;
use serde::{de::DeserializeOwned, Deserialize, Serialize};
use std::io::Write;
use std::str::FromStr;

custom_error! { Error
    Message{message:String}                         = "{message}",
    ExecutionFailed{message:String}    = "{message}",
    UnknownTraceFormat = "Unknown trace format",
    NoDomain = "Virtual hosting requires a URL with a domain name",
    GraphQLError{message: String} = "{message}",
    GraphQLWrongResponse = "Missing field `data` in graphql response",
    MissingContentType = "HTTP response has no Content-Type",
    WrongContentType{ty:String} = "HTTP response has unexpected Content-Type: {ty}",
}

pub async fn as_text(builder: reqwest::RequestBuilder) -> Result<String, anyhow::Error> {
    let mut response = builder.send().await?;
    if response.status().is_client_error() {
        response = response.error_for_status()?;
    }
    if response.status().is_server_error() {
        return Err(anyhow::Error::new(Error::Message {
            message: response.text().await?,
        }));
    }
    Ok(response.text().await?)
}

pub async fn as_json<T: DeserializeOwned>(
    builder: reqwest::RequestBuilder,
) -> Result<T, anyhow::Error> {
    Ok(serde_json::de::from_str(&as_text(builder).await?)?)
}

async fn as_json_or_pssz<T: psio::pssz::PsszPack<psio::Pssz> + psio::pssz::PsszUnpack<psio::Pssz> + DeserializeOwned>(
    builder: reqwest::RequestBuilder,
) -> Result<T, anyhow::Error> {
    let mut response = builder.send().await?;
    if response.status().is_client_error() {
        response = response.error_for_status()?;
    }
    if response.status().is_server_error() {
        return Err(anyhow::Error::new(Error::Message {
            message: response.text().await?,
        }));
    }
    match response.headers().get("Content-Type") {
        Some(ty) => {
            if ty == "application/json" {
                Ok(serde_json::de::from_str(&response.text().await?)?)
            } else if ty == "application/octet-stream" {
                Ok(psio::from_pssz::<T>(response.bytes().await?.as_ref())?)
            } else {
                Err(Error::WrongContentType {
                    ty: ty.to_str()?.to_string(),
                })?
            }
        }
        None => Err(Error::MissingContentType)?,
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, SimpleObject, InputObject)]
#[serde(rename_all = "camelCase")]
#[graphql(input_name = "TaposRefBlockInput")]
pub struct TaposRefBlock {
    pub ref_block_suffix: u32,
    pub ref_block_index: u8,
}

async fn get_tapos_for_head_impl(
    base_url: &Url,
    client: reqwest::Client,
) -> Result<TaposRefBlock, anyhow::Error> {
    as_json(client.get(base_url.join("common/tapos/head")?)).await
}

pub async fn get_tapos_for_head(
    base_url: &Url,
    client: reqwest::Client,
) -> Result<TaposRefBlock, anyhow::Error> {
    get_tapos_for_head_impl(base_url, client)
        .await
        .context("Failed to get tapos for head block")
}

#[derive(Debug, Copy, Clone)]
pub enum TraceFormat {
    Error,
    Stack,
    Full,
    Json,
    /// The whole reply of the push (`PushReply`) as JSON: the level, the
    /// outcome, the block the transaction is in, and the trace.
    Reply,
}

impl TraceFormat {
    pub async fn error_for_trace<'a, F: SchemaFetcher>(
        &self,
        trace: TransactionTrace,
        progress: Option<&ProgressBar>,
        afmt: &ActionFormatter<'a, F>,
    ) -> Result<(), anyhow::Error> {
        match self {
            TraceFormat::Full => {
                let _ = afmt.prepare_transaction_trace(&trace).await;
                progress.suspend(|| -> Result<(), anyhow::Error> {
                    println!("{}", afmt.display_transaction_trace(&trace));
                    Ok(std::io::stdout().flush()?)
                })?
            }
            TraceFormat::Json => {
                let _ = afmt.prepare_transaction_trace(&trace).await;
                progress.suspend(|| -> Result<(), anyhow::Error> {
                    trace.write_json_pretty(afmt, std::io::stdout().lock())?;
                    println!("");
                    Ok(std::io::stdout().flush()?)
                })?
            }
            _ => {}
        }
        if let Some(e) = &trace.error {
            let e = e.to_string_lossy();
            if !e.is_empty() {
                let message = match self {
                    TraceFormat::Error => e.to_string(),
                    TraceFormat::Stack => {
                        let _ = afmt.prepare_transaction_error_stack(&trace).await;
                        trace.fmt_stack(afmt)
                    }
                    TraceFormat::Full => e.to_string(),
                    TraceFormat::Json => e.to_string(),
                    TraceFormat::Reply => e.to_string(),
                };
                Err(Error::ExecutionFailed { message })?;
            }
        }
        Ok(())
    }
}

impl FromStr for TraceFormat {
    type Err = anyhow::Error;
    fn from_str(s: &str) -> Result<Self, anyhow::Error> {
        match s {
            "error" => Ok(TraceFormat::Error),
            "stack" => Ok(TraceFormat::Stack),
            "full" => Ok(TraceFormat::Full),
            "json" => Ok(TraceFormat::Json),
            "reply" => Ok(TraceFormat::Reply),
            _ => Err(Error::UnknownTraceFormat)?,
        }
    }
}

pub struct HttpSchemaFetcher<'a> {
    pub client: &'a reqwest::Client,
    pub base_url: &'a reqwest::Url,
}

#[async_trait(?Send)]
impl<'a> SchemaFetcher for HttpSchemaFetcher<'a> {
    async fn fetch_schema(&self, service: AccountNumber) -> Result<ServiceSchema, anyhow::Error> {
        as_json(
            self.client.get(
                packages::SERVICE
                    .url(self.base_url)?
                    .join(&format!("/schema?service={service}"))?,
            ),
        )
        .await
    }
}

trait OptionProgressBar {
    fn suspend<F: FnOnce() -> R, R>(&self, f: F) -> R;
}

impl OptionProgressBar for Option<&ProgressBar> {
    fn suspend<F: FnOnce() -> R, R>(&self, f: F) -> R {
        if let Some(progress) = self {
            progress.suspend(f)
        } else {
            f()
        }
    }
}

/// A block named in a [`PushReply`].
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, Serialize, Deserialize)]
pub struct PushBlock {
    pub number: u32,
    /// 64 lower-case hex digits.
    pub id: String,
}

/// The reply to `push_transaction` once the transaction is accepted
/// (status 200): the Rust twin of `SystemService::PushReply`, members in
/// its order (packages/system/Transact/PUSH-LEVELS.md,
/// gofractally/psibase#2419).
///
/// `outcome` is `"ok"` when `level` was reached. Any other outcome
/// (`"trial_failed"`, `"failed"`, `"expired"`) means it was not, and
/// `error` says why.
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, Serialize, Deserialize)]
pub struct PushReply {
    /// `"none"`, `"speculative"`, `"block"` or `"final"`.
    /// `speculative` is a PROVISIONAL accepted: it looks good to this node;
    /// forwarded; waiting to hear from the producers. The trial passed on
    /// this node and the transaction was sent to the producers; it is not
    /// in a block and this node may be the only holder; wait for `block`
    /// or `final` if it must survive this node stopping
    /// (packages/system/Transact/PUSH-LEVELS.md).
    pub level: String,
    pub outcome: String,
    /// The transaction id, 64 lower-case hex digits.
    pub id: String,
    /// `speculative` only: the head the trial ran against.
    #[serde(default)]
    pub head: Option<PushBlock>,
    /// `block`, `final`: the block the transaction is in.
    #[serde(default)]
    pub block: Option<PushBlock>,
    /// Of the trial (`speculative`) or of the application in the block.
    #[serde(default)]
    pub trace: Option<TransactionTrace>,
    /// Present iff `outcome` is not `"ok"`.
    #[serde(default)]
    pub error: Option<String>,
}

/// Answered when a block containing the transaction is published: a query
/// or a push sent after the answer sees it.
pub const PUSH_LEVEL_BLOCK: &str = "block";
/// Answered when that block is irreversible.
pub const PUSH_LEVEL_FINAL: &str = "final";

async fn push_transaction_impl<'a, F: SchemaFetcher>(
    base_url: &Url,
    client: reqwest::Client,
    packed: Vec<u8>,
    fmt: TraceFormat,
    console: bool,
    progress: Option<&ProgressBar>,
    wait_for: &str,
    afmt: &ActionFormatter<'a, F>,
) -> Result<(), anyhow::Error> {
    let wait_for = format!("?wait_for={wait_for}");

    // A node that ends the wait itself (503, `lost` or `wait_ended`) is an
    // error here with the node's words: nothing is known of the
    // transaction.
    let reply: PushReply = as_json_or_pssz(
        client
            .post(
                transact::SERVICE
                    .url(base_url)?
                    .join("/push_transaction")?
                    .join(&wait_for)?,
            )
            .header("Content-Type", "application/octet-stream")
            .header("Accept", "application/octet-stream")
            .body(packed),
    )
    .await?;
    if matches!(fmt, TraceFormat::Reply) {
        progress.suspend(|| -> Result<(), anyhow::Error> {
            println!("{}", serde_json::to_string_pretty(&reply)?);
            Ok(std::io::stdout().flush()?)
        })?;
    }
    let failed = reply.outcome != "ok";
    let why = || {
        let words = reply.error.clone().unwrap_or_default();
        if words.is_empty() {
            format!("the transaction was not applied ({})", reply.outcome)
        } else {
            words
        }
    };
    let Some(trace) = reply.trace.clone() else {
        // (`expired`, or a trace too large to be sent)
        return if failed { Err(Error::ExecutionFailed { message: why() })? } else { Ok(()) };
    };
    if console {
        progress.suspend(|| {
            print!("{}", trace.console());
            std::io::stdout().flush()
        })?;
    }
    let traced_error = trace.error.as_ref().is_some_and(|e| !e.to_string_lossy().is_empty());
    fmt.error_for_trace(trace, progress, afmt).await?;
    if failed && !traced_error {
        Err(Error::ExecutionFailed { message: why() })?;
    }
    Ok(())
}

pub async fn push_transaction<'a, F: SchemaFetcher + 'a>(
    base_url: &Url,
    client: reqwest::Client,
    packed: Vec<u8>,
    fmt: TraceFormat,
    console: bool,
    progress: Option<&ProgressBar>,
    afmt: &ActionFormatter<'a, F>,
) -> Result<(), anyhow::Error> {
    push_transaction_impl(
        base_url,
        client.clone(),
        packed,
        fmt,
        console,
        progress,
        PUSH_LEVEL_FINAL,
        afmt,
    )
    .await
    .context("Failed to push transaction")?;
    Ok(())
}

pub async fn push_transaction_optimistic<'a, F: SchemaFetcher + 'a>(
    base_url: &Url,
    client: reqwest::Client,
    packed: Vec<u8>,
    fmt: TraceFormat,
    console: bool,
    progress: Option<&ProgressBar>,
    afmt: &ActionFormatter<'a, F>,
) -> Result<(), anyhow::Error> {
    push_transaction_impl(
        base_url,
        client,
        packed,
        fmt,
        console,
        progress,
        PUSH_LEVEL_BLOCK,
        afmt,
    )
    .await
    .context("Failed to push transaction")?;
    Ok(())
}

pub async fn push_transactions<'a, F: SchemaFetcher + 'a>(
    base_url: &Url,
    client: reqwest::Client,
    transaction_groups: Vec<(String, Vec<SignedTransaction>, bool)>,
    fmt: TraceFormat,
    console: bool,
    progress: &ProgressBar,
    afmt: &ActionFormatter<'a, F>,
) -> Result<(), anyhow::Error> {
    let mut n = 0;
    for (label, transactions, carry) in transaction_groups {
        progress.set_message(label);
        if !carry {
            progress.inc(n);
            n = 0;
        }
        for trx in transactions {
            let result = push_transaction(
                base_url,
                client.clone(),
                psio::to_pssz(&trx),
                fmt,
                console,
                Some(progress),
                afmt,
            )
            .await;

            if let Err(err) = result {
                progress.abandon();
                return Err(err);
            }
            progress.inc(n);
            n = 0;
        }
        n += 1;
    }
    progress.inc(n);
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
struct GQLError {
    message: String,
}

#[derive(Deserialize)]
struct QueryRoot<T> {
    data: Option<T>,
    errors: Option<Vec<GQLError>>,
}

pub trait ChainUrl {
    fn url(self, base_url: &reqwest::Url) -> Result<reqwest::Url, anyhow::Error>;
}

impl ChainUrl for AccountNumber {
    fn url(self, base_url: &reqwest::Url) -> Result<reqwest::Url, anyhow::Error> {
        let Some(url::Host::Domain(host)) = base_url.host() else {
            Err(Error::NoDomain)?
        };
        let mut url = base_url.clone();
        url.set_host(Some(&(format!("{}.{}", self, host))))?;
        Ok(url)
    }
}

pub async fn gql_query<T: DeserializeOwned>(
    base_url: &reqwest::Url,
    client: &mut reqwest::Client,
    account: AccountNumber,
    body: String,
) -> Result<T, anyhow::Error> {
    let url = account.url(base_url)?.join("graphql")?;
    let result: QueryRoot<T> = as_json(
        client
            .post(url)
            .header("Content-Type", "application/graphql")
            .body(body),
    )
    .await?;
    if let Some(error) = result.errors {
        Err(Error::GraphQLError {
            message: error.into_iter().next().unwrap().message,
        })?
    }
    let Some(data) = result.data else {
        Err(Error::GraphQLWrongResponse)?
    };
    Ok(data)
}
