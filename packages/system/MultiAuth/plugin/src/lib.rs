//! `auth-multi`'s plugin (gofractally/psibase#2536).
//!
//! Two things:
//!
//! - THE AUTH PLUGIN CONTRACT (`supervisor:roles`, `roles-hook-auth`): when a
//!   send unwinds through a shared account, `wrap` turns what the account is
//!   to send into a `propose` that the next account toward the person sends,
//!   after the person said why on this service's own page (`/ask.html`); or
//!   into the account's own keys when the device holds enough of them.
//!   `render`, `working-on`, `page` and `level` are the service's own word
//!   about its actions and accounts.
//! - `api`: what the service's own pages do as the current user (approve,
//!   reject, withdraw, propose a new record), each the person's own
//!   transaction, and THE SEND OF AN APPROVED PROPOSAL, which has two
//!   roads: the ACCOUNT'S OWN unsigned send, billed to the account, which
//!   is tried first (`send-pre-approved`: the host's `push-pre-approved`);
//!   and, where that was refused because the account has no fuel (this
//!   plugin's error of the kind `out-of-fuel`), the PERSON'S OWN signed
//!   send, which they pay for (`pay-and-send`: a page calls it only after
//!   the person pressed its offer).

use psibase_plugin_workspace_hack as _;

#[allow(warnings)]
mod bindings;
mod errors;
mod logic;

use bindings::exports::auth_multi::plugin::api::{
    Described, Guest as Api, Invite, Line, Member, Rule, Section,
};
use bindings::exports::supervisor::roles::roles_hook_auth::Guest as HookAuth;
use bindings::host::client::api as Client;
use bindings::host::http::api as Server;
use bindings::host::types::types::{Claim, Error};
use bindings::supervisor::roles::host as RolesHost;
use bindings::supervisor::roles::types::{
    Action, AskPage, KeySet, Level, Rendered, Working, WorkingState, WrapAnswer,
};
use bindings::transact::plugin::api as Transact;
use errors::ErrorType;
use logic::*;
use serde_json::Value;

struct AuthMulti;

const SERVICE: &str = "auth-multi";

/// The service's own pages, and nobody else.
fn own_page_only(what: &'static str) -> Result<(), Error> {
    if Client::get_sender() == SERVICE {
        Ok(())
    } else {
        Err(ErrorType::Unauthorized(what).into())
    }
}

/// The `data` of an answer of `auth-multi+1`; a refusal is the service's sentence.
fn ask(query: String) -> Result<Value, Error> {
    let json = Server::post_graphql_get_json(&query)?;
    answer_data(&json).map_err(|said| match said {
        Said::Refusal(text) => ErrorType::Refused(text).into(),
        Said::Garbled(text) => ErrorType::BadAnswer(text).into(),
    })
}

/// THE ONE READ OF AN ACCOUNT'S RECORD, for `wrap`, `describe` and `account-rule`: the record with
/// `fields`, and, where it did not come in full, how whoever is signed in stands to the account, by the
/// service's own word (`standing`). What the two came to is decided in `logic::asked`, which reads no
/// words for what they say: only the service's answer is "this is not shown to you".
fn record_asked(account: &str, fields: &str) -> Asked {
    let data = |query: String| ask(query).map_err(|error| error.message);
    asked(
        data(record_query(account, fields)).map(|data| data["record"].clone()),
        || data(standing_query(account)),
    )
}

fn act(action: &Action) -> Act {
    Act {
        sender: action.sender.clone(),
        service: action.service.clone(),
        method: action.method.clone(),
        data: action.raw_data.clone(),
    }
}

fn name(account: &str) -> Result<psibase::AccountNumber, Error> {
    account_number(account).ok_or_else(|| ErrorType::InvalidAccountName("").into())
}

/// THE ONE READ OF THE NODE'S LIST OF CHECKERS (`GET /common/checkers`): which checker account holds which code
/// now. It is read each time a new key is to be made a member and never kept. The answer's bytes have one
/// reader, the library's (`psibase::Checkers::of_bytes`): it is called here, and nothing else in this plugin
/// reads them. A read that fails, or an answer the reader refuses, is no list: no key is given an id then.
fn current_checkers() -> Result<psibase::Checkers, Error> {
    let answer = Server::get_bytes("/common/checkers")?;
    psibase::Checkers::of_bytes(&answer).map_err(|why| {
        ErrorType::Refused(format!(
            "The node's list of this chain's checkers cannot be read: {why}."
        ))
        .into()
    })
}

/// THE ACCOUNT'S OWN KEYS AS THE HOST'S CLAIMS: what `wrap` answers where this device holds enough of them.
/// Each of `keys` is a key of the record with the id of its checker's code AS THE RECORD HOLDS IT (`logic::
/// key_members`: the id stored with the key, which need not be the id of the code any checker account holds
/// now). The 8 bytes go into the host's claim as they are, beside the key, and nothing else does: no id is
/// worked out here from a key's type or from a name.
fn own_key_claims(keys: Vec<(psibase::CodeId, Vec<u8>)>) -> Vec<Claim> {
    keys.into_iter()
        .map(|(checker, raw_data)| Claim {
            checker: checker.to_vec(),
            raw_data,
        })
        .collect()
}

impl HookAuth for AuthMulti {
    fn wrap(
        account: String,
        parent: Option<String>,
        actions: Vec<Action>,
        said: Option<Vec<u8>>,
    ) -> Result<WrapAnswer, Error> {
        // It is handed the whole of what the account sends, and its answer is
        // taken as the account's: only the host asks.
        if Client::get_sender() != "home" {
            return Err(ErrorType::Unauthorized("wrap is the host's to ask").into());
        }
        name(&account)?;
        let acts: Vec<Act> = actions.iter().map(act).collect();
        if let Some(reason) = unsendable(&account, &acts) {
            return Ok(WrapAnswer::Refused(reason));
        }

        if let Some(said) = said {
            // The person went on, on this service's page: the proposal.
            let Some(parent) = parent else {
                return Ok(WrapAnswer::Refused(format!(
                    "{account} sends by proposal, and nobody is there to propose it."
                )));
            };
            return Ok(match proposal_for(&account, &parent, &acts, &said) {
                Ok(propose) => WrapAnswer::ParentActions(vec![Action {
                    sender: propose.sender,
                    service: propose.service,
                    method: propose.method,
                    raw_data: propose.data,
                }]),
                Err(reason) => WrapAnswer::Refused(reason),
            });
        }

        // The account's own keys, where this device holds enough of them:
        // then it ends here and nothing is proposed. A read that failed on
        // the way (the record, a member of it, the vault) still ends in a
        // proposal, and its words go with it (`logic::own_keys`): it is not
        // taken for "this device does not hold enough of them". Nor is a
        // record that was asked for with nobody signed in.
        let record = record_asked(&account, OWN_KEYS_FIELDS);
        let unread = match own_keys(&account, &record, &acts, |keys| {
            RolesHost::vault_holds(&own_key_claims(keys.to_vec())).map_err(|e| e.message)
        }) {
            OwnKeys::Sign { keys, needed } => {
                return Ok(WrapAnswer::Keys(KeySet {
                    keys: own_key_claims(keys),
                    needed,
                }))
            }
            OwnKeys::Propose { unread } => unread,
        };

        // Otherwise by proposal, which the next account toward the person makes.
        let Some(parent) = parent else {
            return Ok(WrapAnswer::Refused(nobody_proposes(
                &account,
                unread.as_deref(),
            )));
        };
        name(&parent)?;
        // The proposer's level, where the service tells it to this person
        // (it tells a person about itself and a member about anybody). Where
        // it does not, the chain has the last word when the proposal arrives.
        if let Ok(data) = ask(format!(
            "query {{ mayAct(role: \"{account}\", person: \"{parent}\") }}"
        )) {
            if let Some(reason) = level_refusal(data["mayAct"].as_str().unwrap_or(""), &account) {
                return Ok(WrapAnswer::Refused(reason));
            }
        }
        Ok(WrapAnswer::Ask(AskPage {
            path: format!("/ask.html?account={account}"),
            reason: unread,
        }))
    }

    fn render(action: Action) -> Result<Rendered, Error> {
        if action.service != SERVICE {
            return Err(ErrorType::NotThisService("").into());
        }
        let act = act(&action);
        Ok(Rendered {
            headline: headline(&act),
            detail: detail(&act),
        })
    }

    fn working_on(account: String, action: Action) -> Result<Working, Error> {
        name(&account)?;
        let act = act(&action);
        let Some(hash) = action_hash(&act) else {
            return Err(ErrorType::InvalidAccountName("").into());
        };
        let data = ask(format!(
            "query {{ working(account: \"{account}\", hash: \"{hash}\") {{ state line proposals {{ proposal state }} }} }}"
        ))?;
        let (state, headline, open) = working_of(&data["working"]);
        Ok(Working {
            state: match state.as_str() {
                "deciding" => WorkingState::Deciding,
                "sent" => WorkingState::Sent,
                "declined" => WorkingState::Declined,
                _ => WorkingState::None,
            },
            headline,
            link: Some(match open {
                Some(id) => format!("/#/{account}/waiting/{id}"),
                None => format!("/#/{account}/waiting"),
            }),
        })
    }

    fn page(account: String) -> Result<String, Error> {
        name(&account)?;
        Ok(format!("/#/{account}/people"))
    }

    fn level(account: String, person: String) -> Result<Level, Error> {
        name(&account)?;
        name(&person)?;
        let data = ask(format!(
            "query {{ mayAct(role: \"{account}\", person: \"{person}\") }}"
        ))?;
        Ok(match data["mayAct"].as_str().unwrap_or("") {
            "view" => Level::View,
            "propose" => Level::Propose,
            "approve" => Level::Approve,
            _ => Level::None,
        })
    }
}

impl Api for AuthMulti {
    fn approve(id: u64) -> Result<(), Error> {
        own_page_only("approve")?;
        Transact::add_action_to_transaction("approve", &psio::to_pssz(&(id,)))
    }

    fn reject(id: u64, reason: String) -> Result<(), Error> {
        own_page_only("reject")?;
        Transact::add_action_to_transaction("reject", &psio::to_pssz(&(id, reason)))
    }

    fn withdraw(id: u64) -> Result<(), Error> {
        own_page_only("withdraw")?;
        Transact::add_action_to_transaction("withdraw", &psio::to_pssz(&(id,)))
    }

    fn propose_set_record(
        account: String,
        members: Vec<Member>,
        needed: u8,
        control: u8,
        public: bool,
        lifetime: u32,
        reason: String,
    ) -> Result<(), Error> {
        own_page_only("propose-set-record")?;
        let mut members: Vec<NewMember> = members
            .into_iter()
            .map(|m| NewMember {
                account: m.account,
                checker: m.checker,
                key: m.key,
                level: m.level,
                label: m.label,
            })
            .collect();
        // A NEW KEY (handed in with no checker) is given the id of the code
        // its type's checker account holds now. The node's list is read
        // only where there is one; a key that came with its checker is
        // taken as it was read.
        if members.iter().any(is_new_key) {
            settle_new_keys(&mut members, &current_checkers()?)
                .map_err(|text| Error::from(ErrorType::Refused(text)))?;
        }
        let args = set_record_proposal(
            &account, &members, needed, control, public, lifetime, &reason,
        )
        .map_err(|text| Error::from(ErrorType::Refused(text)))?;
        Transact::add_action_to_transaction("propose", &args)
    }

    fn propose_invite_members(
        account: String,
        invites: Vec<Invite>,
        reason: String,
    ) -> Result<(), Error> {
        own_page_only("propose-invite-members")?;
        let invites: Vec<(String, String)> = invites
            .into_iter()
            .map(|invite| (invite.account, invite.level))
            .collect();
        let args = invite_members_proposal(&account, &invites, &reason)
            .map_err(|text| Error::from(ErrorType::Refused(text)))?;
        Transact::add_action_to_transaction("propose", &args)
    }

    fn pack_said(reason: String, lifetime: u32) -> Result<Vec<u8>, Error> {
        own_page_only("pack-said")?;
        logic::pack_said(&reason, lifetime).map_err(|text| ErrorType::Refused(text).into())
    }

    fn describe(action: Action) -> Result<Described, Error> {
        own_page_only("describe")?;
        let act = act(&action);
        // THE RECORD AS IT IS NOW, of the account whose record the action changes, as the service answers
        // whoever is signed in. Where it is not answered, the action is described and nothing is compared;
        // where the read FAILED, the words it failed with are a caution of the description
        // (`record_to_compare`): whoever approves is told that nothing was compared, and why.
        let (now, unread) = match compared_account(&act) {
            Some(account) => {
                record_to_compare(&account, &record_asked(&account, RECORD_NOW_FIELDS))
            }
            None => (None, None),
        };
        let mut said = logic::describe(&act, now.as_ref());
        said.cautions.extend(unread);
        // ANOTHER SERVICE'S ACTION: what its own plugin says of it (the host's `render-action`) is passed on
        // as that service's line. This plugin says nothing of it.
        let says = if action.service == SERVICE {
            None
        } else {
            RolesHost::render_action(&action)
                .ok()
                .and_then(|rendered| own_line(&act, &rendered.headline))
        };
        Ok(Described {
            known: said.known,
            title: said.title,
            sections: said
                .sections
                .into_iter()
                .map(|section| Section {
                    title: section.title,
                    lines: section
                        .lines
                        .into_iter()
                        .map(|line| Line {
                            name: line.name,
                            value: line.value,
                            now: line.now,
                            change: line.change.word().to_string(),
                            label: line.label,
                            label_now: line.label_now,
                        })
                        .collect(),
                })
                .collect(),
            cautions: said.cautions,
            quoted: said.quoted,
            says,
            compared: said.compared,
        })
    }

    fn account_rule(account: String) -> Result<Option<Rule>, Error> {
        own_page_only("account-rule")?;
        name(&account)?;
        // None: the rule is not shown to whoever is signed in, by the service's own word. A read that
        // FAILED, a record answered without its numbers, nobody signed in and no record are each a
        // failure in words (`rule_of`): the ask page is not handed "no rule" for a rule that nobody read.
        rule_of(&account, &record_asked(&account, RULE_FIELDS))
            .map(|rule| {
                rule.map(|rule| Rule {
                    needed: rule.needed,
                    approvers: rule.approvers,
                    lifetime: rule.lifetime,
                })
            })
            .map_err(|text| ErrorType::Refused(text).into())
    }

    fn send_pre_approved(account: String, id: u64) -> Result<(), Error> {
        own_page_only("send-pre-approved")?;
        let billed = name(&account)?;
        let (method, data) = send_of(id);
        // The account's own send: no claim, no signature, billed to the account. Where the node
        // refuses it because the account cannot pay, the refusal is given this plugin's mark
        // (`refused_for_fuel` is the one place that reads the node's words); any other refusal is
        // passed on as it came.
        RolesHost::push_pre_approved(&account, method, &data).map_err(|refused| {
            if refused_for_fuel(billed, refused.code, &refused.message) {
                ErrorType::OutOfFuel(account.clone()).into()
            } else {
                refused
            }
        })
    }

    fn pay_and_send(id: u64) -> Result<(), Error> {
        own_page_only("pay-and-send")?;
        // The current user's own transaction: signed and paid for like any other of theirs. THIS ONE
        // ACTION AND NOTHING WITH IT: the service refuses a member's send that is not the only
        // action of its transaction.
        let (method, data) = send_of(id);
        Transact::add_action_to_transaction(method, &data)
    }
}

bindings::export!(AuthMulti with_types_in bindings);

#[cfg(test)]
mod tests {
    /// THE FAULT: a key of the account claimed under another id than the one the record holds with it
    /// (the id of the code a checker account holds now, a constant, an account's number), or its bytes
    /// changed. The ids here are of no checker account's code: they are the record's, and the claims
    /// carry exactly them, each beside its own key.
    #[test]
    fn the_accounts_own_keys_are_claimed_under_the_ids_the_record_holds() {
        let first = [0x8f, 0x11, 0xc0, 0x00, 0xff, 0x01, 0x7a, 0x3d];
        let second = [0xe2, 0x9a, 0x04, 0x51, 0x00, 0xb7, 0x66, 0x1c];
        let record = serde_json::json!({ "members": [
            { "account": "alice", "level": "approve", "checker": null, "key": null },
            { "level": "approve", "checker": first, "key": "0aff10" },
            { "level": "approve", "checker": second, "key": "1b" },
        ]});
        let claims = super::own_key_claims(super::key_members(&record).unwrap());
        let said: Vec<(&[u8], &[u8])> = claims
            .iter()
            .map(|claim| (claim.checker.as_slice(), claim.raw_data.as_slice()))
            .collect();
        assert_eq!(
            said,
            [
                (&first[..], &[0x0a, 0xff, 0x10][..]),
                (&second[..], &[0x1b][..])
            ]
        );
    }
}
