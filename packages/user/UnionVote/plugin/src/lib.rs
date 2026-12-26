//! Union Vote's plugin: `plugin.wasm` of the service `union-vote`.
//!
//! THE FIVE FUNCTIONS of an auth service's plugin (`roles-hook-auth`):
//!
//! - `wrap`: to act as a union, a member opens a motion. The plugin is
//!   handed the whole of what the union is to send; it asks on its own
//!   page (`/ask.html`) for the motion's title, and answers with ONE
//!   action for the parent: `union-vote::propose(union, title, actions,
//!   voteYes)`. The number of a motion is not known before it is opened,
//!   so the parent's yes rides in the same action. A parent that is not
//!   a member is refused, and so is a union with no parent: a union has
//!   no key.
//! - `render`: one line for `propose`, `vote`, `execute`, `close`.
//! - `working-on`: whether a union has a motion that holds this action.
//! - `page`, `level`.
//!
//! WHAT ITS OWN PAGES SEND (`api`): the member's own `propose`, `vote`,
//! `close`, each an action of the member's own transaction; and
//! `execute`, the union's own, pushed with no signature through the
//! host (`push-pre-approved`), billed to the union.
//!
//! Reads are the query service's (`union-vote+1`), asked as text.

#[allow(warnings)]
mod bindings;

use bindings::accounts::query::api::get_account;
use bindings::exports::supervisor::roles::roles_hook_auth::Guest as HookAuth;
use bindings::exports::union_vote::plugin::api::{Described, Guest as Api, MotionAction, Seat};
use bindings::host::client::api as client;
use bindings::host::http::api::post_graphql_get_json;
use bindings::host::types::types::{Error, PluginId};
use bindings::supervisor::roles::host as roles_host;
use bindings::supervisor::roles::types::{
    Action as WitAction, AskPage, Level, Rendered, Working, WorkingState, WrapAnswer,
};
use bindings::transact::plugin::api::add_action_to_transaction;

use psibase::{AccountNumber, Action, MethodNumber};
use serde::Deserialize;
use std::str::FromStr;
use union_vote::action_structs as actions;
use union_vote::{action_hash, check_actions, MAX_TITLE_BYTES};

const SERVICE: &str = "union-vote";
/// The host that runs the unwind. `wrap` answers nobody else.
const HOME: &str = "home";
/// The most characters of a headline.
const HEADLINE: usize = 60;

// Error codes of this plugin.
const NOT_HOST: u32 = 1;
const BAD_INPUT: u32 = 2;
const QUERY: u32 = 3;
const NOT_OWN_PAGE: u32 = 4;

fn error(code: u32, message: impl Into<String>) -> Error {
    Error {
        code,
        producer: PluginId {
            service: SERVICE.to_string(),
            plugin: "plugin".to_string(),
        },
        message: message.into(),
    }
}

fn account(name: &str) -> Result<AccountNumber, Error> {
    AccountNumber::from_exact(name).map_err(|_| error(BAD_INPUT, format!("not an account: {name}")))
}

fn method(name: &str) -> Result<MethodNumber, Error> {
    if name.is_empty() {
        return Err(error(BAD_INPUT, "an action has a method"));
    }
    Ok(MethodNumber::from(name))
}

/// One line of at most `HEADLINE` characters: cut with an ellipsis.
fn headline(text: String) -> String {
    if text.chars().count() <= HEADLINE {
        return text;
    }
    let mut cut: String = text.chars().take(HEADLINE - 1).collect();
    cut.push('…');
    cut
}

/// Asks the query service; `data` of the answer.
fn ask<T: for<'a> Deserialize<'a>>(query: &str) -> Result<T, Error> {
    #[derive(Deserialize)]
    struct Reply<T> {
        data: Option<T>,
        errors: Option<serde_json::Value>,
    }
    let json = post_graphql_get_json(query)?;
    let reply: Reply<T> = serde_json::from_str(&json).map_err(|e| error(QUERY, e.to_string()))?;
    match reply {
        Reply {
            data: Some(data),
            errors: None,
        } => Ok(data),
        Reply { errors, .. } => Err(error(
            QUERY,
            errors.map_or("no answer".to_string(), |e| e.to_string()),
        )),
    }
}

#[derive(Deserialize)]
struct MemberRow {
    account: String,
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct UnionRow {
    members: Vec<MemberRow>,
    governed: bool,
}

fn union_of(account: AccountNumber) -> Result<Option<UnionRow>, Error> {
    #[derive(Deserialize)]
    struct Data {
        union: Option<UnionRow>,
    }
    Ok(ask::<Data>(&format!(
        r#"query {{ union(account: "{account}") {{ members {{ account }} governed }} }}"#
    ))?
    .union)
}

#[derive(Deserialize)]
struct MotionRow {
    account: String,
    title: String,
}

fn motion_of(id: u64) -> Result<Option<MotionRow>, Error> {
    #[derive(Deserialize)]
    struct Data {
        motion: Option<MotionRow>,
    }
    Ok(ask::<Data>(&format!(
        r#"query {{ motion(id: "{id}") {{ account title }} }}"#
    ))?
    .motion)
}

/// What the ask page answers (`said`): this record, packed (pssz). The
/// page has it packed by `api::ask-said`.
#[derive(psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema)]
#[allow(non_snake_case)]
struct Said {
    title: String,
    /// Whether the parent's yes is cast as the motion is opened.
    voteYes: bool,
}

fn chain_action(sender: AccountNumber, action: &WitAction) -> Result<Action, Error> {
    Ok(Action {
        sender,
        service: account(&action.service)?,
        method: method(&action.method)?,
        rawData: action.raw_data.clone().into(),
    })
}

struct Plugin;

impl HookAuth for Plugin {
    fn wrap(
        account_name: String,
        parent: Option<String>,
        actions: Vec<WitAction>,
        said: Option<Vec<u8>>,
    ) -> Result<WrapAnswer, Error> {
        // The whole transaction is handed over here, and the answer is
        // taken as the union's: only the host is answered.
        if client::get_sender() != HOME {
            return Err(error(NOT_HOST, "wrap is answered to the host only"));
        }
        let union_account = account(&account_name)?;
        let Some(parent) = parent else {
            return Ok(WrapAnswer::Refused(format!(
                "{account_name} acts only by a motion its members pass. Act as one of its members to open one."
            )));
        };
        let union = union_of(union_account)?.filter(|u| u.governed);
        let Some(union) = union else {
            return Ok(WrapAnswer::Refused(format!(
                "{account_name} is not governed by Union Vote."
            )));
        };
        // An account is a number, and is compared as one: the query
        // service writes a member as the text of its number (`#…` for a
        // member whose name does not fit it), and the host names the
        // parent by its name (gofractally/psibase#2718).
        let member = AccountNumber::from_exact(&parent)
            .ok()
            .filter(|member| member.value != 0);
        if member.is_none()
            || !union
                .members
                .iter()
                .any(|m| AccountNumber::from_exact(&m.account).ok() == member)
        {
            return Ok(WrapAnswer::Refused(format!(
                "{parent} is not a member of {account_name}: only a member opens a motion."
            )));
        }
        let mut held = Vec::with_capacity(actions.len());
        for action in &actions {
            held.push(chain_action(union_account, action)?);
        }
        if let Err(why) = check_actions(union_account, &held) {
            return Ok(WrapAnswer::Refused(format!(
                "This cannot be a motion: {why}."
            )));
        }
        let Some(said) = said else {
            return Ok(WrapAnswer::Ask(AskPage {
                path: format!("/ask.html?account={account_name}"),
                // (A union signs with no keys of its own: nothing was read that could have failed.)
                reason: None,
            }));
        };
        let said: Said = psio::from_pssz(&said)
            .map_err(|_| error(BAD_INPUT, "what the page said does not read"))?;
        let title = said.title.trim().to_string();
        if title.is_empty() {
            return Ok(WrapAnswer::Refused("A motion needs a title.".to_string()));
        }
        if title.len() > MAX_TITLE_BYTES {
            return Ok(WrapAnswer::Refused(
                "The motion's title is too long.".to_string(),
            ));
        }
        let propose = actions::propose {
            account: union_account,
            title,
            actions: held,
            voteYes: said.voteYes,
        };
        Ok(WrapAnswer::ParentActions(vec![WitAction {
            // (The host writes the sender: the parent.)
            sender: parent,
            service: SERVICE.to_string(),
            method: "propose".to_string(),
            raw_data: psio::to_pssz(&propose),
        }]))
    }

    fn render(action: WitAction) -> Result<Rendered, Error> {
        if action.service != SERVICE {
            return Err(error(
                BAD_INPUT,
                "render describes this service's own actions",
            ));
        }
        let bad = |_| error(BAD_INPUT, "the action's arguments do not read");
        let of_motion = |id: u64, words: &str| -> Result<Rendered, Error> {
            let text = match motion_of(id)? {
                Some(m) => format!("{words} motion {id} at {}: {}", m.account, m.title),
                None => format!("{words} motion {id}"),
            };
            Ok(Rendered {
                headline: headline(text),
                detail: Some(format!("/?motion={id}")),
            })
        };
        match action.method.as_str() {
            "propose" => {
                let args: actions::propose = psio::from_pssz(&action.raw_data).map_err(bad)?;
                let text = if args.voteYes {
                    format!(
                        "Move a motion at {}, voting yes: {}",
                        args.account, args.title
                    )
                } else {
                    format!("Open a motion at {}: {}", args.account, args.title)
                };
                Ok(Rendered {
                    headline: headline(text),
                    detail: Some(format!("/?union={}", args.account)),
                })
            }
            "vote" => {
                let args: actions::vote = psio::from_pssz(&action.raw_data).map_err(bad)?;
                of_motion(
                    args.id,
                    if args.yes {
                        "Vote yes on"
                    } else {
                        "Vote no on"
                    },
                )
            }
            "execute" => {
                let args: actions::execute = psio::from_pssz(&action.raw_data).map_err(bad)?;
                of_motion(args.id, "Carry out")
            }
            "close" => {
                let args: actions::close = psio::from_pssz(&action.raw_data).map_err(bad)?;
                of_motion(args.id, "Close")
            }
            "setUnion" => {
                let args: actions::setUnion = psio::from_pssz(&action.raw_data).map_err(bad)?;
                Ok(Rendered {
                    headline: headline(format!(
                        "Change the members of {}: {} members",
                        args.account,
                        args.members.len()
                    )),
                    detail: Some(format!("/?union={}", args.account)),
                })
            }
            other => Ok(Rendered {
                headline: headline(format!("Union Vote: {other}")),
                detail: None,
            }),
        }
    }

    fn working_on(account_name: String, action: WitAction) -> Result<Working, Error> {
        #[derive(Deserialize)]
        struct Row {
            state: String,
            headline: String,
            motion: Option<u64>,
        }
        #[derive(Deserialize)]
        struct Data {
            working: Row,
        }
        let union = account(&account_name)?;
        let hash = action_hash(
            account(&action.service)?,
            method(&action.method)?,
            &action.raw_data,
        );
        let row = ask::<Data>(&format!(
            r#"query {{ working(account: "{union}", hash: "{}") {{ state headline motion }} }}"#,
            psio::hex::to_hex_lower(&hash)
        ))?
        .working;
        Ok(Working {
            state: match row.state.as_str() {
                "deciding" => WorkingState::Deciding,
                "sent" => WorkingState::Sent,
                "declined" => WorkingState::Declined,
                _ => WorkingState::None,
            },
            headline: headline(row.headline),
            link: row.motion.map(|id| format!("/?motion={id}")),
        })
    }

    fn page(account_name: String) -> Result<String, Error> {
        Ok(format!("/?union={}", account(&account_name)?))
    }

    fn level(account_name: String, person: String) -> Result<Level, Error> {
        #[derive(Deserialize)]
        struct Data {
            level: String,
        }
        let (union, person) = (account(&account_name)?, account(&person)?);
        let data: Data = ask(&format!(
            r#"query {{ level(account: "{union}", person: "{person}") }}"#
        ))?;
        Ok(match data.level.as_str() {
            "approve" => Level::Approve,
            _ => Level::None,
        })
    }
}

/// What the pages send is sent from Union Vote's own pages only.
fn own_page() -> Result<(), Error> {
    if client::get_sender() == SERVICE {
        Ok(())
    } else {
        Err(error(
            NOT_OWN_PAGE,
            "only Union Vote's own pages send its actions",
        ))
    }
}

fn vote_args(motion: u64, yes: bool) -> Vec<u8> {
    psio::to_pssz(&actions::vote { id: motion, yes })
}

impl Api for Plugin {
    fn propose(
        account_name: String,
        title: String,
        held: Vec<MotionAction>,
        vote_yes: bool,
    ) -> Result<(), Error> {
        own_page()?;
        let union = account(&account_name)?;
        let mut list = Vec::with_capacity(held.len());
        for action in &held {
            list.push(Action {
                sender: union,
                service: account(&action.service)?,
                method: method(&action.method)?,
                rawData: action.raw_data.clone().into(),
            });
        }
        add_action_to_transaction(
            "propose",
            &psio::to_pssz(&actions::propose {
                account: union,
                title,
                actions: list,
                voteYes: vote_yes,
            }),
        )
    }

    fn vote(motion: u64, yes: bool) -> Result<(), Error> {
        own_page()?;
        add_action_to_transaction("vote", &vote_args(motion, yes))
    }

    fn execute(account_name: String, motion: u64) -> Result<(), Error> {
        own_page()?;
        account(&account_name)?;
        roles_host::push_pre_approved(
            &account_name,
            "execute",
            &psio::to_pssz(&actions::execute { id: motion }),
        )
    }

    fn close(motion: u64) -> Result<(), Error> {
        own_page()?;
        add_action_to_transaction("close", &psio::to_pssz(&actions::close { id: motion }))
    }

    fn ask_said(title: String, vote_yes: bool) -> Vec<u8> {
        psio::to_pssz(&Said {
            title,
            voteYes: vote_yes,
        })
    }

    fn seats(motion: u64, members: Vec<String>) -> Result<Vec<Seat>, Error> {
        own_page()?;
        let args = vote_args(motion, true);
        Ok(members
            .into_iter()
            .map(|member| {
                // What the member's own auth service says, through the
                // host. No answer: nothing is said of it.
                let answer = roles_host::working_on(
                    &member,
                    &WitAction {
                        sender: member.clone(),
                        service: SERVICE.to_string(),
                        method: "vote".to_string(),
                        raw_data: args.clone(),
                    },
                )
                .ok()
                .filter(|w| !matches!(w.state, WorkingState::None));
                let service = answer
                    .as_ref()
                    .and_then(|_| get_account(&member).ok().flatten().map(|a| a.auth_service));
                Seat {
                    member,
                    state: match answer.as_ref().map(|w| w.state) {
                        Some(WorkingState::Deciding) => "deciding",
                        Some(WorkingState::Sent) => "sent",
                        Some(WorkingState::Declined) => "declined",
                        _ => "none",
                    }
                    .to_string(),
                    headline: answer.as_ref().map(|w| w.headline.clone()),
                    service,
                    link: answer.and_then(|w| w.link),
                }
            })
            .collect())
    }

    fn describe(motion: u64) -> Result<Vec<Described>, Error> {
        own_page()?;
        #[derive(Deserialize)]
        #[serde(rename_all = "camelCase")]
        struct ActionRow {
            sender: String,
            service: String,
            method: String,
            raw_data: String,
        }
        #[derive(Deserialize)]
        struct Row {
            actions: Vec<ActionRow>,
        }
        #[derive(Deserialize)]
        struct Data {
            motion: Option<Row>,
        }
        let data: Data = ask(&format!(
            r#"query {{ motion(id: "{motion}") {{ actions {{ sender service method rawData }} }} }}"#
        ))?;
        let Some(row) = data.motion else {
            return Err(error(BAD_INPUT, "no such motion"));
        };
        let mut list = Vec::with_capacity(row.actions.len());
        for action in row.actions {
            let raw_data = psio::hex::from_hex(&action.raw_data)
                .map_err(|_| error(QUERY, "an action's arguments do not read"))?;
            // The owner's words; an owner with none: the plain line.
            let said = roles_host::render_action(&WitAction {
                sender: action.sender,
                service: action.service.clone(),
                method: action.method.clone(),
                raw_data,
            })
            .ok();
            list.push(Described {
                headline: said
                    .as_ref()
                    .map(|r| r.headline.clone())
                    .unwrap_or_else(|| format!("{}: {}", action.service, action.method)),
                detail: said.and_then(|r| r.detail),
                service: action.service,
                method: action.method,
            });
        }
        Ok(list)
    }

    fn vote_action_hash(motion: u64, yes: bool) -> String {
        let service = AccountNumber::from_str(SERVICE).unwrap();
        psio::hex::to_hex_lower(&action_hash(
            service,
            MethodNumber::from("vote"),
            &vote_args(motion, yes),
        ))
    }

    fn vote_action_args(motion: u64, yes: bool) -> Vec<u8> {
        vote_args(motion, yes)
    }
}

bindings::export!(Plugin with_types_in bindings);
