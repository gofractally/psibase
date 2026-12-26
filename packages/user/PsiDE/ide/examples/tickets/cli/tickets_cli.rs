//! Live event desk for clpsi. This view never submits actions directly.
//! On a terminal without a private phone key, receiving a ticket leaves
//! it available to prepare later in the installed mobile app.
use pcp::term::{self, view::ApiHandler as ViewHandler, Key, Mouse, Screen};
use psibase_client_plugin::{self as pcp, host, live, Error, Remote, Result};
use ratatui::{
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Paragraph, Wrap},
};
use std::{cell::RefCell, collections::BTreeMap};
use tickets_client_api as api;

psio_pql_macros::pql_query! {
    mod desk,
    schema="../client-plugin/api/schema.bin",
    query=r#"query($after: UInt64!) { desk(after:$after) {
        me events {id title organizer venue zone starts ends capacity issued revision prices {token amount precision label}}
        tickets {id serial event owner offered used revision key}
        listings {id event seller revision prices {token amount precision label}}
        ushers {event account} stats {event admitted}
    }}"#,
}
psio_pql_macros::pql_query! {
    mod brochure,
    schema="../client-plugin/api/schema.bin",
    query="query($id:UInt64!,$revision:UInt64!){brochure(id:$id,revision:$revision)}",
}

psio_pql_macros::pql_query! {
    mod roster,
    schema="../client-plugin/api/schema.bin",
    query="query($event:UInt64!, $after:UInt64!) { roster(event:$event,after:$after){account number} }",
}

struct Order {
    event: u64,
    id: u32,
    revision: u64,
    token: u32,
    amount: u64,
}
#[derive(Default)]
struct Desk {
    screen: Option<Screen>,
    watch: Option<live::Watch>,
    body: Option<live::Watch>,
    events: BTreeMap<u64, u64>,
    orders: Vec<Order>,
    rows: Vec<Line<'static>>,
    detail: Option<String>,
    scroll: u16,
    notice: String,
    input: String,
    working: bool,
    status: String,
    // Keep the chosen NFT across the two approvals, including retries.
    candidate: Option<(u64, u32)>,
}
thread_local! {static DESK:RefCell<Desk>=RefCell::new(Desk::default());}
fn with<T>(f: impl FnOnce(&mut Desk) -> T) -> T {
    DESK.with(|d| f(&mut d.borrow_mut()))
}
fn account(name: &str) -> Span<'static> {
    Span::styled(format!("@{name}"), Style::new().fg(Color::LightCyan))
}
fn heading(s: &str) -> Line<'static> {
    Line::styled(
        s.to_owned(),
        Style::new()
            .fg(Color::LightBlue)
            .add_modifier(Modifier::BOLD),
    )
}
fn price(amount: u64, precision: u8, label: &str) -> String {
    if precision == 0 {
        return format!("{amount} {label}");
    }
    let digits = format!("{amount:0width$}", width = precision as usize + 1);
    let at = digits.len() - precision as usize;
    format!("{}.{} {label}", &digits[..at], &digits[at..])
}
const HELP:&str="read EVENT · buy EVENT TOKEN · resale NFT TOKEN · send NFT ACCOUNT\naccept NFT · list NFT TOKEN=UNITS[,TOKEN=UNITS] · withdraw NFT\nassign EVENT ACCOUNT · revoke EVENT ACCOUNT · roster EVENT [AFTER]\npage AFTER · close · quit\ncreate TITLE|VENUE|ZONE|START|END|SALE|CAPACITY|TOKEN=UNITS|MARKDOWN\nUse Unix seconds and integer token base units. Prepare and scan in Tickets on your phone.";
fn refresh(d: &mut Desk, answer: live::Live) -> Result<()> {
    let data =
        match desk::read(&answer.answer).map_err(|_| Error::new("Invalid Tickets response"))? {
            desk::Answer::Data {
                data: Some(data),
                errors,
            } if errors.is_empty() => data.desk,
            desk::Answer::Refused(why) => return Err(Error::new(why)),
            _ => return Err(Error::new("Cannot read this version of Tickets")),
        };
    d.status = format!(
        "{}  ·  block {}{}",
        if answer.followed { "Live" } else { "Snapshot" },
        answer.block,
        if answer.pending { "  ·  pending" } else { "" }
    );
    d.events.clear();
    d.orders.clear();
    let mut rows = vec![heading("EVENTS")];
    for e in data.events {
        d.events.insert(e.id, e.revision);
        rows.push(
            vec![
                Span::raw(format!("{}  {}  ·  {}  ", e.id, e.title, e.venue)),
                account(&e.organizer),
            ]
            .into(),
        );
        let available = e.capacity.saturating_sub(e.issued);
        let gate = data
            .stats
            .iter()
            .find(|s| s.event == e.id)
            .map(|s| format!("  ·  {} admitted", s.admitted))
            .unwrap_or_default();
        rows.push(
            format!(
                "    {} – {}  ·  {}  ·  {available} left{gate}",
                e.starts, e.ends, e.zone
            )
            .into(),
        );
        for p in e.prices {
            rows.push(
                format!(
                    "    {}   token #{}",
                    price(p.amount, p.precision, &p.label),
                    p.token
                )
                .into(),
            );
            d.orders.push(Order {
                event: e.id,
                id: 0,
                revision: e.revision,
                token: p.token,
                amount: p.amount,
            });
        }
    }
    rows.push(heading("MY TICKETS"));
    if !data.me.is_empty() {
        rows.push(Line::from(account(&data.me)))
    }
    for t in data.tickets {
        let status = if t.used > 0 {
            "used"
        } else if t.owner != data.me {
            "incoming"
        } else if !t.offered.is_empty() {
            "offered"
        } else if t.key.is_empty() {
            "prepare on phone"
        } else {
            "prepared"
        };
        let mut line = vec![
            Span::raw(format!(
                "#{} · event {} · serial {} · {status}  ",
                t.id, t.event, t.serial
            )),
            account(&t.owner),
        ];
        if !t.offered.is_empty() {
            line.extend([Span::raw(" → "), account(&t.offered)])
        }
        rows.push(line.into());
    }
    rows.push(heading("RESALE"));
    for l in data.listings {
        for p in l.prices {
            rows.push(
                vec![
                    Span::raw(format!(
                        "#{} · event {} · {} · token #{}  ",
                        l.id,
                        l.event,
                        price(p.amount, p.precision, &p.label),
                        p.token
                    )),
                    account(&l.seller),
                ]
                .into(),
            );
            d.orders.push(Order {
                event: l.event,
                id: l.id,
                revision: l.revision,
                token: p.token,
                amount: p.amount,
            });
        }
    }
    rows.push(heading("MY USHER ASSIGNMENTS"));
    for u in data.ushers {
        rows.push(
            vec![
                Span::raw(format!("Event {}  ", u.event)),
                account(&u.account),
            ]
            .into(),
        )
    }
    d.rows = rows;
    Ok(())
}
fn draw() {
    with(|d| {
        let Some(screen) = d.screen.as_mut() else {
            return;
        };
        screen.draw(|f| {
            use ratatui::layout::{Constraint as C, Layout};
            let [head, content, status, entry] =
                Layout::vertical([C::Length(1), C::Min(1), C::Length(1), C::Length(1)])
                    .areas(f.area());
            f.render_widget(
                Paragraph::new(heading(&format!(" TICKETS   {}   ·   help", d.status))),
                head,
            );
            let panel = match &d.detail {
                Some(text) => Paragraph::new(text.as_str()),
                None => Paragraph::new(d.rows.clone()),
            };
            f.render_widget(
                panel.wrap(Wrap { trim: false }).scroll((d.scroll, 0)),
                content,
            );
            f.render_widget(
                Paragraph::new(d.notice.as_str()).style(Style::new().fg(Color::LightYellow)),
                status,
            );
            f.render_widget(Paragraph::new(format!("› {}", d.input)), entry);
        });
    });
    term::client().hint("↑ ↓ scroll · help commands · Esc close".to_string())
}
fn watch(after: u64) {
    let request = desk::Variables { after }.request().unwrap();
    let stream = live::watch(&host::service(), request, |reply| {
        with(|d| {
            if let Err(e) = reply.and_then(|row| refresh(d, row)) {
                d.notice = e.text().into()
            }
        });
        draw()
    });
    with(|d| {
        d.watch = Some(stream);
        d.scroll = 0;
        d.body = None;
        d.detail = None
    })
}
fn open_brochure(id: u64) -> Result<()> {
    let revision = with(|d| d.events.get(&id).copied())
        .ok_or_else(|| Error::new("Choose an event shown on this page"))?;
    let request = brochure::Variables { id, revision }
        .request()
        .map_err(Error::new)?;
    let stream = live::watch(&host::service(), request, |reply| {
        let text = reply
            .ok()
            .and_then(|r| match brochure::read(&r.answer).ok()? {
                brochure::Answer::Data {
                    data: Some(data), ..
                } => data.brochure,
                _ => None,
            })
            .unwrap_or_else(|| "Brochure unavailable".into());
        with(|d| {
            d.detail = Some(text);
            d.scroll = 0;
        });
        draw()
    });
    with(|d| d.body = Some(stream));
    Ok(())
}
fn open_roster(event: u64, after: u64) -> Result<()> {
    let request = roster::Variables { event, after }
        .request()
        .map_err(Error::new)?;
    let stream = live::watch(&host::service(), request, move |reply| {
        let rows = reply
            .ok()
            .and_then(|r| match roster::read(&r.answer).ok()? {
                roster::Answer::Data {
                    data: Some(data),
                    errors,
                } if errors.is_empty() => Some(data.roster),
                _ => None,
            });
        let text = match rows {
            None => "Roster unavailable".into(),
            Some(rows) if rows.is_empty() => {
                format!("Event {event} · No ushers visible on this page")
            }
            Some(rows) => {
                let mut text = format!("Event {event} · Ushers");
                for usher in &rows {
                    text.push_str(&format!("\n@{}", usher.account));
                }
                if rows.len() == 64 {
                    text.push_str(&format!("\nNext page · roster {event} {}", rows[63].number));
                }
                text
            }
        };
        with(|d| {
            d.detail = Some(text);
            d.scroll = 0;
        });
        draw()
    });
    with(|d| d.body = Some(stream));
    Ok(())
}
fn number<N: std::str::FromStr>(s: &str) -> Result<N> {
    s.parse().map_err(|_| Error::new("Expected a number"))
}
fn quotes(text: &str) -> Result<Vec<api::Price>> {
    text.split(',')
        .map(|value| {
            let (token, amount) = value
                .split_once('=')
                .ok_or_else(|| Error::new("Use TOKEN=BASE_UNITS"))?;
            Ok(api::Price {
                token: number(token)?,
                amount: number(amount)?,
            })
        })
        .collect()
}
fn close() {
    with(|d| {
        d.body = None;
        d.detail = None;
        d.scroll = 0;
    })
}

async fn command(text: &str) -> Result<String> {
    let plugin = api::api::Proxy(Remote::to(host::service()));
    let parts = text.split_whitespace().collect::<Vec<_>>();
    match parts.as_slice() {
        ["quit"] | ["q"] => {
            term::client().quit();
            return Ok(String::new());
        }
        ["help"] | ["?"] => {
            close();
            with(|d| d.detail = Some(HELP.into()));
            return Ok(String::new());
        }
        ["close"] => {
            close();
            return Ok(String::new());
        }
        ["page", after] => {
            watch(number(after)?);
            return Ok(String::new());
        }
        ["read", event] => {
            open_brochure(number(event)?)?;
            return Ok(String::new());
        }
        ["roster", event] | ["roster", event, _] => {
            let after = parts
                .get(2)
                .map(|cursor| number(cursor))
                .transpose()?
                .unwrap_or(0);
            open_roster(number(event)?, after)?;
            return Ok(String::new());
        }
        ["send", id, to] => {
            plugin.send(number(id)?, to.to_string()).await?;
        }
        ["accept", id] => {
            plugin.accept(number(id)?, vec![]).await?;
        }
        ["list", id, prices] => {
            plugin.list(number(id)?, quotes(prices)?).await?;
        }
        ["withdraw", id] => {
            plugin.withdraw(number(id)?).await?;
        }
        [what @ ("assign" | "revoke"), event, user] => {
            plugin
                .assign(number(event)?, user.to_string(), *what == "assign")
                .await?;
        }
        [what @ ("buy" | "resale"), subject, token] => {
            let resale = *what == "resale";
            let subject: u64 = number(subject)?;
            let token: u32 = number(token)?;
            let (event, id, revision, amount) = with(|d| {
                d.orders
                    .iter()
                    .find(|o| {
                        o.token == token
                            && if resale {
                                o.id != 0 && u64::from(o.id) == subject
                            } else {
                                o.id == 0 && o.event == subject
                            }
                    })
                    .map(|o| (o.event, o.id, o.revision, o.amount))
            })
            .ok_or_else(|| Error::new("Select a quoted price on this page"))?;
            let id = if resale {
                id
            } else if let Some((_, id)) = with(|d| d.candidate.filter(|(e, _)| *e == event)) {
                id
            } else {
                let id = plugin.candidate().await?;
                with(|d| d.candidate = Some((event, id)));
                id
            };
            let ticket = plugin
                .buy(event, id, revision, resale, token, amount, vec![])
                .await?;
            with(|d| d.candidate = None);
            return Ok(format!(
                "Ticket #{ticket} · Prepare on your phone before travel"
            ));
        }
        ["create", ..] => {
            let fields = text[6..].splitn(9, '|').map(str::trim).collect::<Vec<_>>();
            let [title, venue, zone, start, end, sale, capacity, prices, body] = fields.as_slice()
            else {
                return Err(Error::new("Use help for the create format"));
            };
            plugin
                .create(
                    title.to_string(),
                    venue.to_string(),
                    zone.to_string(),
                    number(start)?,
                    number(end)?,
                    number(sale)?,
                    number(capacity)?,
                    quotes(prices)?,
                    body.to_string(),
                )
                .await?;
        }
        _ => return Err(Error::new("Type help for commands")),
    }
    Ok("Confirmed".into())
}

struct View;
impl ViewHandler for View {
    async fn resize(&self, cols: u16, rows: u16) -> Result<()> {
        if with(|d| {
            if let Some(screen) = d.screen.as_mut() {
                screen.resize(cols, rows);
                false
            } else {
                d.screen = Some(Screen::new(cols, rows));
                true
            }
        }) {
            watch(0)
        }
        draw();
        Ok(())
    }
    async fn present(&self, _route: String, _request: String) -> Result<()> {
        draw();
        Ok(())
    }
    async fn key(&self, key: Key) -> Result<()> {
        let request = with(|d| {
            if d.working {
                return None;
            }
            match key.code.as_str() {
                "Esc" => {
                    d.body = None;
                    d.detail = None;
                    d.scroll = 0;
                    d.input.clear();
                    d.candidate = None;
                }
                "Up" => d.scroll = d.scroll.saturating_sub(1),
                "Down" => d.scroll = d.scroll.saturating_add(1),
                "Backspace" => {
                    d.input.pop();
                }
                "Enter" => {
                    d.working = true;
                    d.notice = "Working…".into();
                    return Some(std::mem::take(&mut d.input));
                }
                c if !key.ctrl && c.chars().count() == 1 && d.input.len() < 8192 => {
                    d.input.push_str(c)
                }
                _ => {}
            }
            None
        });
        draw();
        if let Some(text) = request {
            let result = command(text.trim())
                .await
                .unwrap_or_else(|e| e.text().to_string());
            with(|d| {
                d.working = false;
                d.notice = result
            });
            draw()
        }
        Ok(())
    }
    async fn mouse(&self, _mouse: Mouse) -> Result<()> {
        Ok(())
    }
}
pcp::export! {
    contract: 2,
    interfaces:[],
    tables:[],
    dispatch: |m: pcp::Incoming| async move {
        if m.from==pcp::envelope::HOST{
            term::view::api_dispatch(&View,&m.method,&m.body).await
        }else{ Ok(Vec::new()) }
    },
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_prices() {
        assert_eq!(price(1, 4, "psi"), "0.0001 psi");
        assert_eq!(price(u64::MAX, 0, "psi"), format!("{} psi", u64::MAX));
        let q = quotes("1=2050,3=1").unwrap();
        assert_eq!(
            q[1],
            api::Price {
                token: 3,
                amount: 1
            }
        );
        assert!(quotes("2=2.5").is_err());
    }
}
