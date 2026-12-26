//! Wallet approves the exact payment. Both actions succeed or fail together.
//! A view holds one prepared snapshot plus the confirmed changes since it.
use give_client_api::{self as api, live as view, ApiHandler};
use give_core::{Campaign, GiveUi, Receipt, GIVE, PAGE, PSI};
use psibase::UiEvents;
use psibase_client_plugin::{
    self as pcp, envelope, host, kind, live::Live, names::kept, Error, Remote, Result,
};
use psio::to_pssz;
use tokens_client_api as wallet;

psio_pql_macros::pql_query! {
    mod both,
    schema = "api/node.bin",
    scalars(AccountNumber = psibase::AccountNumber),
    query = "query($before:Int!,$mine:Boolean!,$id:Int!) { desk(before:$before,mine:$mine,id:$id) { precision campaigns { id owner title goal raised closed } receipts { id campaign donor amount } } }",
}
psio_pql_macros::pql_query! {
    mod summaries,
    schema = "api/node.bin",
    scalars(AccountNumber = psibase::AccountNumber),
    query = "query($before:Int!,$mine:Boolean!,$id:Int!) { desk(before:$before,mine:$mine,id:$id) { precision campaigns { id owner title goal raised closed } } }",
}
psio_pql_macros::pql_query! {
    mod gifts,
    schema = "api/node.bin",
    scalars(AccountNumber = psibase::AccountNumber),
    query = "query($before:Int!,$mine:Boolean!) { desk(before:$before,mine:$mine) { precision receipts { id campaign donor amount } } }",
}
psio_pql_macros::pql_query! {
    mod metadata,
    schema = "api/node.bin",
    query = "query { desk { precision } }",
}
psio_pql_macros::pql_query! {
    mod text,
    schema = "api/node.bin",
    query = "query($id:Int!) { story(id:$id) }",
}

macro_rules! read {
    ($module:ident,$bytes:expr) => {{
        match $module::read($bytes).map_err(|_| Error::new("Unreadable campaign page"))? {
            $module::Answer::Data { errors, .. } if !errors.is_empty() => {
                return Err(Error::new(errors[0].message.clone()))
            }
            $module::Answer::Data {
                data: Some(data), ..
            } => data,
            $module::Answer::Refused(why) => return Err(Error::new(why)),
            _ => return Err(Error::new("The app and service use different versions")),
        }
    }};
}

#[derive(Default)]
struct Desk {
    precision: u8,
    campaigns: Vec<Campaign>,
    receipts: Vec<Receipt>,
    story: Option<String>,
}

struct Window {
    filter: view::Filter,
    campaigns: bool,
    receipts: bool,
}
impl Window {
    fn body(&self) -> Result<Vec<u8>> {
        let view::Filter { before, mine, id } = self.filter;
        match (self.campaigns, self.receipts) {
            (true, true) => both::Variables { before, mine, id }.request(),
            (true, false) => summaries::Variables { before, mine, id }.request(),
            (false, true) => gifts::Variables { before, mine }.request(),
            _ => metadata::Variables {}.request(),
        }
        .map_err(Error::new)
    }
    fn unpack(&self, bytes: &[u8]) -> Result<Desk> {
        macro_rules! campaigns {
            ($rows:expr) => {
                $rows
                    .into_iter()
                    .map(|c| Campaign {
                        id: c.id,
                        owner: c.owner,
                        title: c.title,
                        goal: c.goal,
                        raised: c.raised,
                        closed: c.closed,
                    })
                    .collect()
            };
        }
        macro_rules! receipts {
            ($rows:expr) => {
                $rows
                    .into_iter()
                    .map(|r| Receipt {
                        id: r.id,
                        campaign: r.campaign,
                        donor: r.donor,
                        amount: r.amount,
                    })
                    .collect()
            };
        }
        let mut page = Desk::default();
        match (self.campaigns, self.receipts) {
            (true, true) => {
                let d = read!(both, bytes).desk;
                page.precision = d.precision;
                page.campaigns = campaigns!(d.campaigns);
                page.receipts = receipts!(d.receipts);
            }
            (true, false) => {
                let d = read!(summaries, bytes).desk;
                page.precision = d.precision;
                page.campaigns = campaigns!(d.campaigns);
            }
            (false, true) => {
                let d = read!(gifts, bytes).desk;
                page.precision = d.precision;
                page.receipts = receipts!(d.receipts);
            }
            _ => page.precision = read!(metadata, bytes).desk.precision,
        }
        Ok(page)
    }
    fn includes(&self, id: u32, account: u64) -> bool {
        (self.filter.before == 0 || id < self.filter.before)
            && (!self.filter.mine || account == kept::me())
    }
    fn fold(&self, page: &mut Desk, event: GiveUi) -> bool {
        match event {
            GiveUi::Created { campaign } => {
                if !self.campaigns
                    || !self.includes(campaign.id, campaign.owner.value)
                    || (self.filter.id != 0 && self.filter.id != campaign.id)
                    || page.campaigns.first().is_some_and(|c| c.id >= campaign.id)
                {
                    return false;
                }
                page.campaigns.insert(0, campaign);
                page.campaigns.truncate(PAGE);
                true
            }
            GiveUi::Closed { campaign } => {
                if let Some(c) = page
                    .campaigns
                    .iter_mut()
                    .find(|c| c.id == campaign && !c.closed)
                {
                    c.closed = true;
                    true
                } else {
                    false
                }
            }
            GiveUi::Donated {
                receipt,
                raised,
                closed,
            } => {
                let mut changed = false;
                if let Some(c) = page
                    .campaigns
                    .iter_mut()
                    .find(|c| c.id == receipt.campaign && c.raised < raised)
                {
                    c.raised = raised;
                    c.closed = closed;
                    changed = true;
                }
                if self.receipts
                    && self.includes(receipt.id, receipt.donor.value)
                    && page.receipts.first().is_none_or(|r| r.id < receipt.id)
                {
                    page.receipts.insert(0, receipt);
                    page.receipts.truncate(PAGE);
                    changed = true;
                }
                changed
            }
        }
    }
}

fn project(page: &Desk) -> view::Root {
    view::Root(
        view::Desk {
            selection: Default::default(),
            user: host::user(),
            precision: page.precision,
            campaigns: page
                .campaigns
                .iter()
                .map(|c| view::Campaign {
                    id: c.id,
                    owner: kept::written(c.owner.value),
                    title: c.title.clone(),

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
        },
        page.story.clone(),
    )
}

async fn publish(
    page: &Desk,
    query: &[u8],
    user: &str,
    block: u32,
    followed: bool,
    last: &mut Option<Vec<u8>>,
) -> Result<()> {
    let root = kept::worded_now(|| project(page)).await?;
    if host::user() != user {
        return Err(Error::new("Account changed"));
    }
    let answer = psio::graphql::service::answer(&root, query, &Default::default());
    // A donation can change a summary without affecting e.g. a title-only selection.
    if last.as_ref() == Some(&answer) {
        return Ok(());
    }
    let item = Live {
        block,
        pending: false,
        followed,
        answer,
    };
    pcp::rt::next(to_pssz(&item))?;
    *last = Some(item.answer);
    Ok(())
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
        let mut last = None;
        let probe = view::Root::default();
        let _ = psio::graphql::service::answer(&probe, &query, &Default::default());
        let fields = &probe.0.selection;
        if fields.conflict.get() || (fields.story.get().is_some() && fields.filter.get().is_some())
        {
            return Err(Error::new("Subscribe separately to each page and story"));
        }
        if let Some(id) = fields.story.get() {
            let body = text::Variables { id }.request().map_err(Error::new)?;
            let bytes = host::query_as(host::PQL, body).await?;
            let page = Desk {
                story: read!(text, &bytes).story,
                ..Default::default()
            };
            publish(&page, &query, &user, 0, false, &mut last).await?;
            return std::future::pending().await;
        }
        let window = Window {
            filter: fields.filter.get().unwrap_or_default(),
            campaigns: fields.campaigns.get(),
            receipts: fields.receipts.get(),
        };
        let body = window.body()?;
        // Home permits guests to query public rows, but reserves event
        // subscriptions for signed-in accounts. Hold a snapshot until the
        // view closes or Home starts a fresh session after sign-in.
        if user.is_empty() || (!window.campaigns && !window.receipts) {
            let bytes = host::query_as(host::PQL, body).await?;
            publish(&window.unpack(&bytes)?, &query, &user, 0, false, &mut last).await?;
            return std::future::pending().await;
        }
        // The subscription belongs to this request. Closing it or switching
        // accounts drops both the stream and the view's local page.
        'refresh: loop {
            let mut stream = host::subscribe_pql(body.clone());
            let mut page = Desk::default();
            let mut ready = false;

            while let Some(update) = stream.next().await {
                let update = update?;
                let following = update.answer.is_none();
                if let Some(bytes) = update.answer {
                    page = window.unpack(&bytes)?;
                    ready = true;
                } else {
                    if !ready {
                        return Err(Error::new("Missing initial campaign page"));
                    }
                    let mut changed = false;
                    for body in update.events {
                        let Some((service, index, data)) = event_wire::unpack_body(&body) else {
                            continue;
                        };
                        if service != GIVE.value || index >= 64 {
                            continue;
                        }
                        match GiveUi::decode(1u64 << index, data) {
                            Some(event) => changed |= window.fold(&mut page, event),
                            None => continue 'refresh,
                        }
                    }
                    if !changed {
                        continue;
                    }
                }
                publish(&page, &query, &user, update.block, following, &mut last).await?;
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
