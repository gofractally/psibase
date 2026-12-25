//! Wallet approves the exact payment. Both actions succeed or fail together.
//! A view holds one prepared snapshot plus the confirmed changes since it.
use give_client_api::{self as api, live as view, ApiHandler};
use give_core::{Campaign, Desk, GiveUi, Receipt, GIVE, PAGE, PSI};
use psibase::UiEvents;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, live::Live, names::kept, Error, Remote, Result,
};
use psio::to_pssz;
use tokens_client_api as wallet;

psio_pql_macros::pql_query! {
    mod snapshot,
    schema = "api/node.bin",
    scalars(AccountNumber = psibase::AccountNumber),
    query = "query { desk { precision campaigns { id owner title story goal raised closed } receipts { id campaign donor amount } } }",
}

fn unpack(bytes: &[u8]) -> Result<Desk> {
    let desk = match snapshot::read(bytes).map_err(|_| Error::new("Unreadable campaign page"))? {
        snapshot::Answer::Data { errors, .. } if !errors.is_empty() => {
            return Err(Error::new(errors[0].message.clone()))
        }
        snapshot::Answer::Data {
            data: Some(data), ..
        } => data.desk,
        snapshot::Answer::Refused(why) => return Err(Error::new(why)),
        _ => return Err(Error::new("The app and its service use different versions")),
    };
    Ok(Desk {
        precision: desk.precision,
        campaigns: desk
            .campaigns
            .into_iter()
            .map(|c| Campaign {
                id: c.id,
                owner: c.owner,
                title: c.title,
                story: c.story,
                goal: c.goal,
                raised: c.raised,
                closed: c.closed,
            })
            .collect(),
        receipts: desk
            .receipts
            .into_iter()
            .map(|r| Receipt {
                id: r.id,
                campaign: r.campaign,
                donor: r.donor,
                amount: r.amount,
            })
            .collect(),
    })
}

fn project(page: &Desk) -> view::Root {
    view::Root(view::Desk {
        user: host::user(),
        precision: page.precision,
        campaigns: page
            .campaigns
            .iter()
            .map(|c| view::Campaign {
                id: c.id,
                owner: kept::written(c.owner.value),
                title: c.title.clone(),
                story: c.story.clone(),
                goal: c.goal,
                raised: c.raised,
                closed: c.closed,
            })
            .collect(),
        receipts: page
            .receipts
            .iter()
            .map(|r| view::Receipt {
                id: r.id,
                campaign: r.campaign,
                donor: kept::written(r.donor.value),
                amount: r.amount,
            })
            .collect(),
    })
}

async fn publish(page: &Desk, query: &[u8], user: &str, block: u32, followed: bool) -> Result<()> {
    let root = kept::worded_now(|| project(page)).await?;
    if host::user() != user {
        return Err(Error::new("Account changed"));
    }
    let answer = psio::graphql::service::answer(&root, query, &Default::default());
    pcp::rt::next(to_pssz(&Live {
        block,
        pending: false,
        followed,
        answer,
    }))
}

fn own() -> Result<()> {
    if host::service() != api::SERVICE
        || host::origin() != api::SERVICE
        || !envelope::is_view(&host::sender())
    {
        return Err(Error::new("Only the campaign view may request this"));
    }
    Ok(())
}

fn signed() -> Result<String> {
    own()?;
    let user = host::user();
    if user.is_empty() {
        return Err(Error::of(kind::NOT_SIGNED_IN, "Sign in through Home first"));
    }
    Ok(user)
}

async fn act(method: &str, data: Vec<u8>) -> Result<String> {
    signed()?;
    let mut tx = host::transaction();
    tx.add(method, data);
    Ok(tx.submit().await?.id)
}

struct Give;
impl ApiHandler for Give {
    async fn login(&self, _user: String, _service: String, _chain: String) -> Result<()> {
        if host::sender() != envelope::HOST {
            return Err(Error::new("Only Home may change accounts"));
        }
        Ok(())
    }
    async fn pql(&self, query: Vec<u8>) -> Result<Vec<u8>> {
        own()?;
        host::query_as(host::PQL, query).await
    }
    async fn live(&self, query: Vec<u8>) -> Result<Live> {
        own()?;
        let user = host::user();
        let body = snapshot::Variables {}.request().map_err(Error::new)?;
        // Home permits guests to query public rows, but reserves event
        // subscriptions for signed-in accounts. Hold a snapshot until the
        // view closes or Home starts a fresh session after sign-in.
        if user.is_empty() {
            let bytes = host::query_as(host::PQL, body).await?;
            publish(&unpack(&bytes)?, &query, &user, 0, false).await?;
            return std::future::pending().await;
        }
        // The subscription belongs to this request. Closing it or switching
        // accounts drops both the stream and the view's local page.
        'refresh: loop {
            let mut stream = host::subscribe_pql(body.clone());
            let mut page = Desk::default();
            let mut ready = false;
            let mut following = false;
            while let Some(update) = stream.next().await {
                let update = update?;
                if let Some(bytes) = update.answer {
                    page = unpack(&bytes)?;
                    ready = true;
                    following = false;
                } else {
                    if !ready {
                        return Err(Error::new("Missing initial campaign page"));
                    }
                    let mut changed = !following;
                    following = true;
                    for body in update.events {
                        let Some((service, index, data)) = event_wire::unpack_body(&body) else {
                            continue;
                        };
                        if service != GIVE.value || index >= 64 {
                            continue;
                        }
                        match GiveUi::decode(1u64 << index, data) {
                            Some(GiveUi::Closed { campaign }) => {
                                if let Some(c) =
                                    page.campaigns.iter_mut().find(|c| c.id == campaign)
                                {
                                    c.closed = true;
                                    changed = true;
                                }
                            }
                            Some(GiveUi::Donated {
                                receipt,
                                raised,
                                closed,
                            }) => {
                                if let Some(c) =
                                    page.campaigns.iter_mut().find(|c| c.id == receipt.campaign)
                                {
                                    c.raised = raised;
                                    c.closed = closed;
                                }
                                page.receipts.retain(|r| r.id != receipt.id);
                                page.receipts.insert(0, receipt);
                                page.receipts.truncate(PAGE);
                                changed = true;
                            }
                            // Stories can be large. Fetch once on creation, never per block.
                            Some(GiveUi::Created { .. }) | None => continue 'refresh,
                        }
                    }
                    if !changed {
                        continue;
                    }
                }
                publish(&page, &query, &user, update.block, following).await?;
            }
            return Err(Error::new("Campaign subscription ended. Reopen the app."));
        }
    }
    async fn create(&self, title: String, story: String, goal: u64) -> Result<String> {
        act("create", to_pssz(&(title, story, goal))).await
    }
    async fn close(&self, campaign: u32) -> Result<String> {
        act("close", to_pssz(&(campaign,))).await
    }
    async fn donate(&self, campaign: u32, owner: String, amount: u64) -> Result<String> {
        let user = signed()?;
        let wallet = wallet::api::Proxy(Remote::new(wallet::SERVICE));
        let written = wallet.to_decimal(PSI, amount).await?;
        let tx = host::open_transaction().await?;
        let ready = async {
            if !wallet
                .request_payment(
                    tx.handle(),
                    PSI,
                    written,
                    wallet::Address::own(&user),
                    wallet::Address::own(&owner),
                    format!("Campaign {campaign}"),
                    None,
                    "/".into(),
                )
                .await?
            {
                return Err(Error::of(kind::DECLINED, "Donation declined"));
            }
            tx.add("donate", to_pssz(&(campaign, amount))).await?;
            Ok(())
        }
        .await;
        if let Err(e) = ready {
            let _ = tx.drop().await;
            return Err(e);
        }
        Ok(tx.submit().await?.id)
    }
}

pcp::export! {
    contract: 2,
    interfaces:[api::api::Tag], tables:[],
    dispatch: |m: pcp::Incoming| async move {
        api::api_dispatch(&Give,&m.method,&m.body).await
    },
}
