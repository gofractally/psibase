//! `auth-multi`'s plugin (gofractally/psibase#2536).
//!
//! Two things:
//!
//! - THE AUTH PLUGIN CONTRACT (`supervisor:roles`, `roles-hook-auth`): when a
//!   send unwinds through a shared account, `wrap` answers THE ROAD
//!   (gofractally/psibase#3031: a direct send when one person's signatures
//!   are enough, a staged proposal only when several must approve). Where
//!   the next account toward the person is a member whose ONE approval the
//!   record takes for these actions: that member's own sign-in key, needed
//!   once, and the account itself sends the actions as they are (no page,
//!   nothing stored). Else what the account is to send becomes a `propose`
//!   that the next account toward the person sends, after the person said
//!   why on this service's own page (`/ask.html`); or the account's own
//!   keys when the device holds enough of them. `render`, `working-on`,
//!   `page` and `level` are the service's own word about its actions and
//!   accounts.
//! - THE CLAIM AND THE PROOF of a transaction sent as a shared account
//!   (`transact-hook-user-auth`), which the transaction's own plugin asks
//!   the sender's auth plugin for: the sign-in key of the account signed in
//!   here, where the record takes its one approval, and a proof that the
//!   plugin of that account's sign-in service makes (`logic::claim_for`,
//!   `logic::proof_ask`).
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

use bindings::accounts::query::api as Accounts;
use bindings::auth_multi::plugin::member_plugin;
use bindings::auth_sig::plugin::queries as SignIn;
use bindings::exports::auth_multi::plugin::api::{
    Described, Guest as Api, Invite, Line, Member, Rule, Section,
};
use bindings::exports::supervisor::roles::roles_hook_auth::Guest as HookAuth;
use bindings::exports::transact_hook_user_auth::{Guest as HookUserAuth, Proof};
use bindings::host::accounts::api as SignedIn;
use bindings::host::client::api as Client;
use bindings::host::crypto::keyvault as HostCrypto;
use bindings::host::http::api as Server;
use bindings::host::types::types::{Claim, Error, PluginRef};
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

fn claim(key: &Key) -> Claim {
    Claim {
        verify_service: key.0.clone(),
        raw_data: key.1.clone(),
    }
}

/// The reads of `logic`, as this plugin makes them. An account's name is put
/// into a query only after `logic` found it to be one.
struct Chain;

impl Reads for Chain {
    fn record(&mut self, account: &str) -> Option<Value> {
        ask(format!(
            "query {{ record(account: \"{account}\") {{ {RECORD_ROAD_FIELDS} }} }}"
        ))
        .ok()
        .map(|data| data["record"].clone())
    }

    fn vault_holds(&mut self, keys: &[Key]) -> u8 {
        let claims: Vec<Claim> = keys.iter().map(claim).collect();
        RolesHost::vault_holds(&claims).unwrap_or(0)
    }

    fn auth_service(&mut self, account: &str) -> Option<String> {
        Accounts::get_account(account)
            .ok()
            .flatten()
            .map(|found| found.auth_service)
    }

    /// As the sign-in service's own plugin gives it for that account (its
    /// `wrap`, its claim): the verifier stored with the active key, and the
    /// key's PEM turned to DER by the host. The key record is public.
    fn sign_in_key(&mut self, account: &str) -> Option<Key> {
        let status = SignIn::get_status(account).ok().flatten()?;
        let key = HostCrypto::to_der(&status.active.key).ok()?;
        Some((status.active.verifier, key))
    }

    fn level(&mut self, account: &str, person: &str) -> Option<String> {
        ask(format!(
            "query {{ mayAct(role: \"{account}\", person: \"{person}\") }}"
        ))
        .ok()
        .map(|data| data["mayAct"].as_str().unwrap_or("").to_string())
    }

    /// (`host:accounts`: for this plugin that is the person, also while the
    /// dock sends as an account the person entered; only the transaction's
    /// own plugin is told that account then.)
    fn signed_in(&mut self) -> Option<String> {
        SignedIn::get_current_user()
    }
}

fn refusal(refused: Refusal) -> Error {
    match refused {
        Refusal::NotTransact => {
            ErrorType::Unauthorized("a claim and a proof are the transaction plugin's to ask")
                .into()
        }
        Refusal::Nobody(why) => ErrorType::Refused(why).into(),
    }
}

// A TRANSACTION SENT AS A SHARED ACCOUNT, where one member's approval is
// enough, is signed with that member's own sign-in key: the chain asks this
// service, which asks the member's own auth service about the claim
// (`checkAuthSys`). The transaction's own plugin asks the SENDER's auth
// plugin for the claim and the proof; for a shared account that is this
// plugin, which has no key. The claim is read from the member's open key
// record; the proof is passed to the plugin of the member's sign-in service,
// which lets this plugin (and no other but transact) ask for one, and signs
// only with the named account's own key. What that rests on is held in
// `logic` and its tests: nobody but transact is answered here; the one who
// signs is the account signed in here, an approving member whose one
// approval is enough; the hash passed on is the hash given, unchanged.
//
// (This plugin is of the old kind (WIT) and goes with the plugin clean-up.)
impl HookUserAuth for AuthMulti {
    fn on_user_auth_claim(account_name: String) -> Result<Option<Claim>, Error> {
        let key = claim_for(&mut Chain, &Client::get_sender(), &account_name).map_err(refusal)?;
        Ok(Some(claim(&key)))
    }

    fn on_user_auth_proof(
        account_name: String,
        transaction_hash: Vec<u8>,
        claim: Option<Claim>,
    ) -> Result<Option<Proof>, Error> {
        // (The sign-in service's plugin is asked only inside `proof_for`,
        // after the caller and the signer are settled.)
        let handed = claim.map(|claim| (claim.verify_service, claim.raw_data));
        let caller = Client::get_sender();
        let proved = proof_for(
            &mut Chain,
            &caller,
            &account_name,
            &transaction_hash,
            handed.as_ref(),
        );
        match proved {
            Ok(signature) => Ok(signature.map(|signature| Proof { signature })),
            Err(NoProof::Refused(why)) => Err(refusal(why)),
            Err(NoProof::Failed(error)) => Err(error),
        }
    }
}

impl Proves for Chain {
    type Error = Error;

    fn prove(&mut self, ask: &ProofAsk, handed: Option<&Key>) -> Result<Option<Vec<u8>>, Error> {
        let handed = handed.map(claim);
        let proof = member_plugin::on_user_auth_proof(
            PluginRef::new(&ask.service, &ask.plugin, &ask.interface),
            &ask.account,
            &ask.hash,
            handed.as_ref(),
        )?;
        Ok(proof.map(|proof| proof.signature))
    }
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

        // THE ROAD (`logic::road`): the account's own keys where this device
        // holds enough of them; the one member's own key where one approval
        // is enough for these actions; else by proposal, asked for on this
        // service's page.
        Ok(match road(&mut Chain, &account, parent.as_deref(), &acts) {
            Road::Keys { keys, needed } => WrapAnswer::Keys(KeySet {
                keys: keys.iter().map(claim).collect(),
                needed,
            }),
            Road::Refused(reason) => WrapAnswer::Refused(reason),
            Road::Ask => WrapAnswer::Ask(AskPage {
                path: format!("/ask.html?account={account}"),
            }),
            Road::NoSuchName => return Err(ErrorType::InvalidAccountName("").into()),
        })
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
        let members: Vec<NewMember> = members
            .into_iter()
            .map(|m| NewMember {
                account: m.account,
                key: m.key_service.zip(m.key),
                level: m.level,
                label: m.label,
            })
            .collect();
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
        // whoever is signed in. Where it is not answered, the action is described and nothing is compared.
        let now = compared_account(&act).and_then(|account| {
            let data = ask(format!(
                "query {{ record(account: \"{account}\") {{ {RECORD_NOW_FIELDS} }} }}"
            ))
            .ok()?;
            record_now(&account, &data["record"])
        });
        let said = logic::describe(&act, now.as_ref());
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
        let Ok(data) = ask(format!(
            "query {{ record(account: \"{account}\") {{ approvalsNeeded approvers lifetime }} }}"
        )) else {
            return Ok(None);
        };
        let record = &data["record"];
        let number = |field: &str| record[field].as_u64();
        Ok(
            match (
                number("approvalsNeeded"),
                number("approvers"),
                number("lifetime"),
            ) {
                (Some(needed), Some(approvers), Some(lifetime)) => Some(Rule {
                    needed: needed as u8,
                    approvers: approvers as u8,
                    lifetime: lifetime as u32,
                }),
                _ => None,
            },
        )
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
