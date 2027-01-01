use std::collections::HashSet;

use psibase::services::accounts::Wrapper as Accounts;
use psibase::services::transact::auth_interface::auth_action_structs;
use psibase::services::transact::ServiceMethod;
use psibase::{AccountNumber, Caller, MethodNumber, ServiceCaller, ServiceWrapper};

use crate::service::Wrapper;

pub fn get_decider(sender: AccountNumber) -> Option<AccountNumber> {
    Accounts::call()
        .exists(sender)
        .then(|| Accounts::call().decider(sender))
}

fn auth_caller(auth_service: AccountNumber) -> ServiceCaller {
    ServiceCaller {
        sender: Wrapper::SERVICE,
        service: auth_service,
        flags: 0,
    }
}

fn get_delegations(
    caller: &ServiceCaller,
    sender: AccountNumber,
    method: Option<ServiceMethod>,
) -> Vec<AccountNumber> {
    caller.call(
        MethodNumber::from(<auth_action_structs::getDlgsSys as psio::interface::Method>::NAME),
        auth_action_structs::getDlgsSys { sender, method },
    )
}

fn is_auth_sys(
    caller: &ServiceCaller,
    sender: AccountNumber,
    authorizers: Vec<AccountNumber>,
    method: Option<ServiceMethod>,
) -> bool {
    caller.call(
        MethodNumber::from(<auth_action_structs::isAuthSys as psio::interface::Method>::NAME),
        auth_action_structs::isAuthSys {
            sender,
            authorizers,
            method,
        },
    )
}

fn is_reject_sys(
    caller: &ServiceCaller,
    sender: AccountNumber,
    rejecters: Vec<AccountNumber>,
    method: Option<ServiceMethod>,
) -> bool {
    caller.call(
        MethodNumber::from(<auth_action_structs::isRejectSys as psio::interface::Method>::NAME),
        auth_action_structs::isRejectSys {
            sender,
            rejecters,
            method,
        },
    )
}

type CheckFn = fn(&ServiceCaller, AccountNumber, Vec<AccountNumber>, Option<ServiceMethod>) -> bool;

/// The most accounts that may stand behind a responder (see
/// [`standing_behind`]).
pub const MAX_BACKERS: usize = 64;

/// The accounts that stand behind `account`: those its auth service names as
/// its delegates, whatever the action, and theirs in turn. A response to a
/// staged transaction is kept with the auth sequence of each (what the
/// account sends may be signed with their keys), so there is a bound: an
/// account with more than [`MAX_BACKERS`] behind it gives no response.
pub fn standing_behind(account: AccountNumber) -> Vec<AccountNumber> {
    let mut found: Vec<AccountNumber> = Vec::new();
    let mut pending = vec![account];
    while let Some(next) = pending.pop() {
        let Some(auth_service) = get_decider(next) else {
            continue;
        };
        for delegate in get_delegations(&auth_caller(auth_service), next, None) {
            if delegate != account && !found.contains(&delegate) {
                if found.len() == MAX_BACKERS {
                    psibase::abort_message(&format!(
                        "more than {MAX_BACKERS} accounts stand behind {account}: it cannot respond to a staged transaction"
                    ));
                }
                found.push(delegate);
                pending.push(delegate);
            }
        }
    }
    found
}

/// The accounts that responded. An accepter does not stand for other accounts
/// by having accepted (gofractally/psibase#2666): whoever accepted did so with
/// whatever its own auth service asks for a routine action, and that service
/// may ask more for the action staged (auth-sig's owner key, auth-multi's
/// `control` number). So where the walk reaches an account that accepted, the
/// account's OWN service is asked whether its acceptance is enough for the
/// method: the account is put among its own authorizers, and counts for the
/// accounts that name it only if its service says yes. An account that accepted
/// and is not along the sender's chain is never asked.
///
/// A rejecter stands as it is (`own_word` unset): a rejection takes nothing an
/// account's lower level may not take.
struct Responders {
    accounts: HashSet<AccountNumber>,
    own_word: bool,
}

impl Responders {
    /// Who is put to `account`'s auth service as standing behind it
    fn authorizers(
        &self,
        account: AccountNumber,
        backed: &HashSet<AccountNumber>,
    ) -> Vec<AccountNumber> {
        let mut result: Vec<AccountNumber> = backed.iter().copied().collect();
        if self.own_word && self.accounts.contains(&account) && !backed.contains(&account) {
            result.push(account);
        }
        result
    }
}

/// A single account in the delegation graph that still needs
/// delegate-based resolution: its auth service and the deduplicated set of
/// accounts it delegates authority to.
struct Delegation {
    account: AccountNumber,
    auth_service: AccountNumber,
    delegates: HashSet<AccountNumber>,
}

fn deduped_delegations(
    caller: &ServiceCaller,
    account: AccountNumber,
    method: Option<ServiceMethod>,
) -> HashSet<AccountNumber> {
    get_delegations(caller, account, method)
        .into_iter()
        .collect()
}

/// Resolves the delegation graph reachable from `seeds`, inserting every account
/// that comes out authorized into `backed`: the set of accounts that can act as
/// authorizers for whoever delegates to them. (For rejections `backed` starts as
/// the rejecters; for acceptances it starts empty, see [`Responders`].)
///
/// Every account here is queried and checked WITH THE METHOD of the
/// originating action (gofractally/psibase#2666): an auth service that has two
/// thresholds of its own tells them by the action, wherever along the chain it
/// is asked. The originating account is handled separately by the caller.
///
/// The graph is explored top-down while authority is resolved bottom-up. Several
/// optimizations keep the number of (cross-service) auth queries small:
///
/// * Each account's auth service is queried for its delegations exactly once.
///   Accounts reachable through multiple paths (e.g. a multisig whose signers
///   delegate to a common owner) are consolidated rather than expanded
///   repeatedly.
/// * If an account is already authorized by the backed accounts, it is
///   short-circuited: it is marked authorized and its delegates are never fetched
///   or expanded, since they cannot change its outcome.
/// * Accounts are recorded in post-order (delegates before the accounts that
///   delegate to them), so a single bottom-up pass resolves chains and trees.
///   The fixpoint loop only performs additional passes when the graph contains
///   cycles.
/// * Once every delegate of an account is resolved (backed or known to fail) and
///   the account still isn't authorized, it is marked as known to fail and is
///   never revisited.
fn resolve_authorizations(
    seeds: &HashSet<AccountNumber>,
    backed: &mut HashSet<AccountNumber>,
    responders: &Responders,
    method: Option<ServiceMethod>,
    check_fn: CheckFn,
) {
    enum Frame {
        Enter(AccountNumber),
        Exit(Delegation),
    }

    let mut stack: Vec<Frame> = seeds.iter().map(|seed| Frame::Enter(*seed)).collect();
    let mut graph: Vec<Delegation> = Vec::new();
    let mut seen: HashSet<AccountNumber> = HashSet::new();
    let mut failed: HashSet<AccountNumber> = HashSet::new();

    // Top-down expansion. Records `graph` in post-order and resolves every
    // account that can be decided without recursing into its delegates.
    while let Some(frame) = stack.pop() {
        let account = match frame {
            // Reached on the way back up: every delegate has been expanded, so
            // recording the account now keeps `graph` in post-order.
            Frame::Exit(delegation) => {
                graph.push(delegation);
                continue;
            }
            Frame::Enter(account) => account,
        };

        if backed.contains(&account) {
            continue;
        }
        if !seen.insert(account) {
            continue;
        }

        let Some(auth_service) = get_decider(account) else {
            // An account with no auth service can never become authorized.
            failed.insert(account);
            continue;
        };

        let caller = auth_caller(auth_service);

        // Short-circuit: already authorized by the backed accounts, so its
        // delegates can't change that and we never even fetch them.
        if check_fn(
            &caller,
            account,
            responders.authorizers(account, backed),
            method,
        ) {
            backed.insert(account);
            continue;
        }

        let delegates = deduped_delegations(&caller, account, method);
        if delegates.is_empty() {
            // A leaf the backed accounts don't satisfy can never be authorized.
            failed.insert(account);
            continue;
        }

        // Defer to bottom-up resolution: schedule the account's exit (so it is
        // recorded after its delegates) and queue the delegates for expansion.
        stack.push(Frame::Exit(Delegation {
            account,
            auth_service,
            delegates: delegates.clone(),
        }));
        for delegate in delegates {
            stack.push(Frame::Enter(delegate));
        }
    }

    // Bottom-up resolution. Thanks to post-order, a single pass resolves chains
    // and trees; the loop only iterates further when the graph has cycles.
    let mut changed = true;
    while changed {
        changed = false;

        for delegation in &graph {
            if backed.contains(&delegation.account) || failed.contains(&delegation.account) {
                continue; // already resolved; both sets are monotonic
            }

            let caller = auth_caller(delegation.auth_service);
            if check_fn(
                &caller,
                delegation.account,
                responders.authorizers(delegation.account, backed),
                method,
            ) {
                backed.insert(delegation.account);
                changed = true;
            } else if delegation
                .delegates
                .iter()
                .all(|delegate| backed.contains(delegate) || failed.contains(delegate))
            {
                // Every delegate is resolved and the account still isn't
                // authorized, so it never can be: mark it as known to fail.
                failed.insert(delegation.account);
                changed = true;
            }
        }
    }
}

/// Determines whether `user` is authorized given the accounts that actually
/// responded (`responders`).
///
/// A leaf account (one that delegates to no one) is authorized if the backed
/// accounts satisfy its auth service. Otherwise authority is derived from the
/// delegated accounts that are themselves authorized.
///
/// The requested `method` is put to `user` and to every account reached through
/// a delegation alike. `user` is resolved here directly, while
/// [`resolve_authorizations`] handles the remainder of the graph; a `user`
/// reached again through a delegation cycle is resolved there independently of
/// this check.
fn check_delegation_auth(
    user: AccountNumber,
    method: ServiceMethod,
    responders: &[AccountNumber],
    own_word: bool,
    check_fn: CheckFn,
) -> bool {
    let method = Some(method);
    let responders = Responders {
        accounts: responders.iter().copied().collect(),
        own_word,
    };

    let Some(auth_service) = get_decider(user) else {
        return false;
    };
    let caller = auth_caller(auth_service);

    // `backed` grows as accounts are authorized.
    let mut backed: HashSet<AccountNumber> = if own_word {
        HashSet::new()
    } else {
        responders.accounts.clone()
    };

    // Short-circuit: already authorized by its own response, without ever
    // fetching `user`'s delegations.
    if check_fn(&caller, user, responders.authorizers(user, &backed), method) {
        return true;
    }

    let delegates = deduped_delegations(&caller, user, method);
    if delegates.is_empty() {
        // A leaf the responders don't satisfy can never be authorized.
        return false;
    }

    // Otherwise authority must flow up from `user`'s delegates. Resolve them (and
    // the rest of the graph) for the same method, then re-check `user` with
    // whichever accounts came out backed.
    resolve_authorizations(&delegates, &mut backed, &responders, method, check_fn);
    check_fn(&caller, user, responders.authorizers(user, &backed), method)
}

pub struct StagedTxPolicy {
    user: AccountNumber,
}
impl StagedTxPolicy {
    pub fn new(user: AccountNumber) -> Option<Self> {
        Accounts::call()
            .exists(user)
            .then_some(StagedTxPolicy { user })
    }

    pub fn does_auth(&self, accepters: Vec<AccountNumber>, method: ServiceMethod) -> bool {
        check_delegation_auth(self.user, method, &accepters, true, is_auth_sys)
    }

    pub fn does_reject(&self, rejecters: Vec<AccountNumber>, method: ServiceMethod) -> bool {
        check_delegation_auth(self.user, method, &rejecters, false, is_reject_sys)
    }
}
