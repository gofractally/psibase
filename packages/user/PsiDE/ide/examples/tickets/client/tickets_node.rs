//! All node and wallet reads are typed selections compiled with this crate.
use psibase_client_plugin::{host, live, Error, Result};
use tickets_client_api::live::Token;
use tickets_core::{Desk, Event, Listing, Price, Receipt, Scan, Stats, Ticket, Usher};

psio_pql_macros::pql_query! {
    mod snapshot,
    schema = "api/node.bin",
    scalars(AccountNumber = psibase::AccountNumber),
    query = r#"query($after: UInt64!) {
        desk(after:$after) {
            events { id organizer title venue zone starts ends sale capacity issued revision prices { token amount } }
            tickets { id event serial owner offered revision key context used }
            listings { id event seller revision prices { token amount } }
            ushers { event account }
            stats { event admitted }
        }
    }"#,
}
psio_pql_macros::pql_query! {
    mod body,
    schema = "api/node.bin",
    query = "query($id:UInt64!, $revision:UInt64!) { brochure(id:$id,revision:$revision) }",
}
psio_pql_macros::pql_query! {
    mod bodies,
    schema = "api/node.bin",
    query = "query($ids:[UInt64!]!, $revision:UInt64!) { brochures(ids:$ids,revision:$revision) }",
}
psio_pql_macros::pql_query! {
    mod door,
    schema = "api/node.bin",
    query = "query($event:UInt64!, $id:Int!) { scan(event:$event,id:$id) {event id revision key context used eligible} }",
}
psio_pql_macros::pql_query! {
    mod admitted,
    schema = "api/node.bin",
    scalars(AccountNumber = psibase::AccountNumber),
    query = "query($event:UInt64!, $id:Int!) { receipt(event:$event,id:$id) {event id usher scan used block} }",
}
psio_pql_macros::pql_query! {
    mod money,
    schema = "../../Tokens/client-plugin/api/schema.bin",
    query = "query($ids:[Int!]!) { tokens(ids:$ids){ id label precision } }",
}

macro_rules! read {
    ($module:ident,$bytes:expr) => {{
        match $module::read($bytes).map_err(|_| Error::new("Could not read the prepared answer"))? {
            $module::Answer::Data { errors, .. } if !errors.is_empty() => {
                return Err(Error::new(errors[0].message.clone()))
            }
            $module::Answer::Data {
                data: Some(data), ..
            } => data,
            $module::Answer::Refused(why) => return Err(Error::new(why)),
            _ => return Err(Error::new("The service and app use different versions")),
        }
    }};
}

pub fn request(after: u64) -> Vec<u8> {
    snapshot::Variables { after }
        .request()
        .expect("fixed cursor")
}
pub fn unpack(bytes: &[u8]) -> Result<Desk> {
    let desk = read!(snapshot, bytes).desk;
    Ok(Desk {
        events: desk
            .events
            .into_iter()
            .map(|e| Event {
                id: e.id,
                organizer: e.organizer,
                title: e.title,
                venue: e.venue,
                zone: e.zone,
                starts: e.starts,
                ends: e.ends,
                sale: e.sale,
                capacity: e.capacity,
                issued: e.issued,
                revision: e.revision,
                prices: e
                    .prices
                    .into_iter()
                    .map(|p| Price {
                        token: p.token,
                        amount: p.amount,
                    })
                    .collect(),
            })
            .collect(),
        tickets: desk
            .tickets
            .into_iter()
            .map(|t| Ticket {
                id: t.id,
                event: t.event,
                serial: t.serial,
                owner: t.owner,
                offered: t.offered,
                revision: t.revision,
                key: t.key,
                context: t.context,
                used: t.used,
            })
            .collect(),
        listings: desk
            .listings
            .into_iter()
            .map(|l| Listing {
                id: l.id,
                event: l.event,
                seller: l.seller,
                revision: l.revision,
                prices: l
                    .prices
                    .into_iter()
                    .map(|p| Price {
                        token: p.token,
                        amount: p.amount,
                    })
                    .collect(),
            })
            .collect(),
        ushers: desk
            .ushers
            .into_iter()
            .map(|u| Usher {
                event: u.event,
                account: u.account,
            })
            .collect(),
        stats: desk
            .stats
            .into_iter()
            .map(|s| Stats {
                event: s.event,
                admitted: s.admitted,
            })
            .collect(),
    })
}

pub async fn brochure(id: u64, revision: u64) -> Result<Option<String>> {
    let request = body::Variables { id, revision }
        .request()
        .map_err(Error::new)?;
    let reply = host::query_as(host::PQL, request).await?;
    Ok(read!(body, &reply).brochure)
}
pub async fn brochures(ids: &[u64], revision: u64) -> Result<Vec<Option<String>>> {
    if let [id] = ids {
        return Ok(vec![brochure(*id, revision).await?]);
    }
    let request = bodies::Variables {
        ids: ids.to_vec(),
        revision,
    }
    .request()
    .map_err(Error::new)?;
    let reply = host::query_as(host::PQL, request).await?;
    read!(bodies, &reply)
        .brochures
        .filter(|texts| texts.len() == ids.len())
        .ok_or_else(|| Error::new("Incomplete brochure batch"))
}
pub async fn scan(event: u64, id: u32) -> Result<Option<Scan>> {
    let request = door::Variables { event, id }
        .request()
        .map_err(Error::new)?;
    let reply = host::query_as(host::PQL, request).await?;
    Ok(read!(door, &reply).scan.map(|s| Scan {
        event: s.event,
        id: s.id,
        revision: s.revision,
        key: s.key,
        context: s.context,
        used: s.used,
        eligible: s.eligible,
    }))
}
pub async fn receipt(event: u64, id: u32) -> Result<Option<Receipt>> {
    let request = admitted::Variables { event, id }
        .request()
        .map_err(Error::new)?;
    let reply = host::query_as(host::PQL, request).await?;
    Ok(read!(admitted, &reply).receipt.map(|s| Receipt {
        event: s.event,
        id: s.id,
        usher: s.usher,
        scan: s.scan,
        used: s.used,
        block: s.block,
    }))
}

pub async fn tokens(ids: Vec<u32>) -> Result<Vec<Token>> {
    let body = money::Variables { ids }.request().map_err(Error::new)?;
    let mut stream = live::open("tokens", body);
    let row = stream
        .next()
        .await
        .ok_or_else(|| Error::new("Wallet unavailable"))??;
    let data = read!(money, &row.answer);
    Ok(data
        .tokens
        .into_iter()
        .flatten()
        .flatten()
        .map(|t| Token {
            id: t.id,
            label: t.label,
            precision: t.precision,
        })
        .collect())
}

psio_pql_macros::pql_query! {
    mod staff,
    schema = "api/node.bin",
    scalars(AccountNumber=psibase::AccountNumber),
    query = "query($event:UInt64!,$after:UInt64!) { roster(event:$event,after:$after) {event account} }",
}
pub async fn roster(event: u64, after: u64) -> Result<Vec<Usher>> {
    let request = staff::Variables { event, after }
        .request()
        .map_err(Error::new)?;
    let reply = host::query_as(host::PQL, request).await?;
    Ok(read!(staff, &reply)
        .roster
        .into_iter()
        .map(|u| Usher {
            event: u.event,
            account: u.account,
        })
        .collect())
}
