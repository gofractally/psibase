//! Who stands behind an account, and at which level
//! (gofractally/psibase#2593): the graph of the accounts an auth service
//! names as its delegates (`getDlgsSys`), walked until each account asked
//! about is authorized (`isAuthSys`) or nothing is left to ask. The calls
//! are made in the order the C++ makes them.
//!
//! A vertex is an account asked about at one of two levels:
//!
//!   as an OWNER:   its owner's service is asked (its manager's, where it
//!                  set no owner), and the accounts that service names
//!                  must stand behind it as owners too;
//!   as a MANAGER:  its manager's service is asked, and the accounts it
//!                  names stand behind it as managers; if that fails and
//!                  the account set an owner that is another service, the
//!                  owner's service is asked, and the accounts IT names
//!                  must stand behind it as owners.
//!
//! An owner-level action of an account asks about it as an owner, any
//! other as a manager: the level, once the owner's, stays the owner's all
//! the way down a chain, so nowhere along it does a manager decide what is
//! an owner's. (`isAuthSys` carries no level: the level is in which
//! service is asked, and about whom.)
//!
//! THE ACTION ASKED ABOUT IS PUT TO EVERY ACCOUNT ALONG THE CHAIN, as an
//! auth service that forwards a top-level question passes it on: a service
//! that has two thresholds of its own (auth-sig's keys, auth-multi's
//! numbers) tells them by the action. A vertex is therefore an account at
//! a level FOR ONE ROOT'S ACTION.

use crate::state::{accounts, check, is_owner_level, owner_row_of};
use crate::AuthTarget;
use psibase::services::transact::auth_interface::AuthWrapper;
use psibase::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Vertex {
    account: AccountNumber,
    // The level of the vertex's key (a vertex made for one action: see
    // `owner_level`)
    key_owner: bool,
    // The auth services asked about this vertex, in order (see above)
    auth_service: [AccountNumber; 2],
    parents: Vec<usize>,
    // The delegates of both; `child_service[i]`: which of the two named
    // `children[i]`.
    children: Vec<usize>,
    child_service: Vec<u8>,
    // The services above were looked up
    resolved: bool,
    // Made for one action of one account (a root): its level is told from
    // the action. Any other vertex has the level of its key.
    root: bool,
    // The account stands behind the question itself, but only as a manager
    // does, and is asked about as an owner, and set no owner: its own
    // service is asked whether the account suffices
    // (`isAuthSys(account, [account, ...], action)`), not taken at its
    // word.
    self_stands: bool,
    // Asked about as an owner: the key's level, or, for a vertex made for
    // one action, whether the action is owner-level
    owner_level: bool,
    // The account set no owner: its manager is its owner
    no_owner_row: bool,
    // Authorized by the account's owner (its service, or the account
    // itself where it acts as its own owner)
    by_owner: bool,
    authorized: bool,
    queued: bool,
    refs: u16,
    action: Option<ServiceMethod>,
}

impl Vertex {
    // Whether the count becomes zero
    fn decref(&mut self) -> bool {
        if self.authorized {
            return false;
        }
        self.refs = self.refs.wrapping_sub(1);
        self.refs == 0
    }
    // Whether the count was zero
    fn incref(&mut self) -> bool {
        if self.authorized {
            return false;
        }
        let was = self.refs;
        self.refs = self.refs.wrapping_add(1);
        was == 0
    }
}

#[derive(Default)]
struct AuthState {
    vertices: Vec<Vertex>,
    // The vertex of an account at a level for a root's action (a root made
    // for an action is not here)
    by_account: BTreeMap<(u64, bool, Option<(u64, u64)>), usize>,
    stack: Vec<usize>,
    // The accounts that stand behind the question themselves, and whether
    // as owners too (else as managers: that is an owner's standing only
    // for an account that set no owner)
    direct: BTreeMap<u64, bool>,
}

impl AuthState {
    fn vertex_of(
        &mut self,
        account: AccountNumber,
        owner: bool,
        action: &Option<ServiceMethod>,
    ) -> usize {
        let key = (
            account.value,
            owner,
            action
                .as_ref()
                .map(|action| (action.service.value, action.method.value)),
        );
        if let Some(at) = self.by_account.get(&key) {
            return *at;
        }
        self.vertices.push(Vertex {
            account,
            key_owner: owner,
            action: action.clone(),
            ..Default::default()
        });
        self.by_account.insert(key, self.vertices.len() - 1);
        self.vertices.len() - 1
    }

    // Safe to call multiple times
    fn add_root(&mut self, account: AccountNumber, owner: bool) -> usize {
        let at = self.vertex_of(account, owner, &None);
        let vertex = &mut self.vertices[at];
        vertex.refs = vertex.refs.wrapping_add(1);
        if !vertex.queued && !vertex.authorized {
            vertex.queued = true;
            self.stack.push(at);
        }
        at
    }

    // A root of its own, for one action; added once
    fn add_action_root(&mut self, account: AccountNumber, action: ServiceMethod) -> usize {
        self.vertices.push(Vertex {
            account,
            action: Some(action),
            root: true,
            refs: 1,
            queued: true,
            ..Default::default()
        });
        let at = self.vertices.len() - 1;
        self.stack.push(at);
        at
    }

    // Before any root is run
    fn set_account_authorized(&mut self, account: AccountNumber, as_owner_too: bool) {
        let entry = self.direct.entry(account.value).or_insert(false);
        *entry = *entry || as_owner_too;
    }

    fn update_child_refs(&mut self, at: usize, change: fn(&mut Vertex) -> bool) {
        let mut pending = vec![at];
        while let Some(item) = pending.pop() {
            for i in 0..self.vertices[item].children.len() {
                let child = self.vertices[item].children[i];
                if change(&mut self.vertices[child]) {
                    pending.push(child);
                }
            }
        }
    }

    fn set_authorized(&mut self, at: usize) {
        check(
            !self.vertices[at].authorized,
            "Internal error: cannot set authorized again",
        );
        self.vertices[at].authorized = true;
        // Add parents to the stack, as their results might have changed
        for i in 0..self.vertices[at].parents.len() {
            let parent = self.vertices[at].parents[i];
            let vertex = &mut self.vertices[parent];
            if !vertex.queued && !vertex.authorized && vertex.refs != 0 {
                vertex.queued = true;
                self.stack.push(parent);
            }
        }
        self.update_child_refs(at, Vertex::decref);
    }

    // Which auth services are asked about the vertex: one read of the
    // account's row (a call of accounts) and one of its owner row. Returns
    // true if nobody needs asking: the account itself stands behind the
    // question at this level.
    fn get_auth_services(&mut self, at: usize) -> bool {
        let account = self.vertices[at].account;
        let manager = accounts().getAuthOf(account);
        let owner = owner_row_of(account);
        let owner_level = match &self.vertices[at].action {
            Some(action) if self.vertices[at].root => {
                is_owner_level(manager, action.service, action.method)
            }
            _ => self.vertices[at].key_owner,
        };
        let vertex = &mut self.vertices[at];
        vertex.resolved = true;
        vertex.no_owner_row = owner.is_none();
        vertex.owner_level = owner_level;
        if let Some(as_owner_too) = self.direct.get(&account.value) {
            // In full, or as a manager where a manager is asked for: it
            // stands. (As a manager, a manager's standing is an owner's for
            // an account that set no owner, as at the top level.)
            if *as_owner_too || !owner_level {
                vertex.by_owner = *as_owner_too || owner.is_none();
                return true;
            }
            // As a manager where an owner is asked for: an account that set
            // an owner is not its owner, and its owner's service is asked
            // below; one that set none has its own service asked whether
            // the account is enough for THIS action.
            vertex.self_stands = owner.is_none();
        }
        if owner_level {
            vertex.auth_service[0] = owner.unwrap_or(manager);
        } else {
            vertex.auth_service[0] = manager;
            if let Some(owner) = owner {
                if owner != manager {
                    vertex.auth_service[1] = owner;
                }
            }
        }
        false
    }

    fn get_delegates(&mut self, at: usize, which: u8) {
        let delegates = AuthWrapper::call_to(self.vertices[at].auth_service[which as usize])
            .getDlgsSys(self.vertices[at].account, self.vertices[at].action.clone());
        // What the owner's service names stands behind the account as an
        // owner; so does everything below a vertex asked about as one.
        let as_owner = self.vertices[at].owner_level || which == 1;
        let action = self.vertices[at].action.clone();
        for delegate in delegates {
            let child = self.vertex_of(delegate, as_owner, &action);
            if !self.vertices[child].queued && !self.vertices[child].authorized {
                self.stack.push(child);
                self.vertices[child].queued = true;
            }
            if self.vertices[child].incref() {
                self.update_child_refs(child, Vertex::incref);
            }
            self.vertices[child].parents.push(at);
            self.vertices[at].children.push(child);
            self.vertices[at].child_service.push(which);
        }
    }

    fn check_auth(&mut self, at: usize) {
        for which in 0..2u8 {
            let auth_service = self.vertices[at].auth_service[which as usize];
            if auth_service.value == 0 {
                break;
            }
            // The account itself where its own service is asked whether it
            // is enough, then the authorized delegates that this auth
            // service named
            let itself = self.vertices[at]
                .self_stands
                .then_some(self.vertices[at].account);
            let authorizers: Vec<AccountNumber> = itself
                .into_iter()
                .chain(
                    self.vertices[at]
                        .children
                        .iter()
                        .zip(&self.vertices[at].child_service)
                        .filter(|(child, named_by)| {
                            **named_by == which && self.vertices[**child].authorized
                        })
                        .map(|(child, _)| self.vertices[*child].account),
                )
                .collect();
            if AuthWrapper::call_to(auth_service).isAuthSys(
                self.vertices[at].account,
                authorizers,
                self.vertices[at].action.clone(),
            ) {
                self.vertices[at].by_owner =
                    which == 1 || self.vertices[at].owner_level || self.vertices[at].no_owner_row;
                self.set_authorized(at);
                break;
            }
        }
    }

    fn run(&mut self) {
        while let Some(at) = self.stack.pop() {
            self.vertices[at].queued = false;
            if self.vertices[at].refs > 0 && !self.vertices[at].authorized {
                if !self.vertices[at].resolved {
                    if self.get_auth_services(at) {
                        self.set_authorized(at);
                        continue;
                    }
                    self.get_delegates(at, 0);
                    if self.vertices[at].auth_service[1].value != 0 {
                        self.get_delegates(at, 1);
                    }
                }
                self.check_auth(at);
            }
        }
    }
}

/// Whether `requester` may act as `sender` for `action` and for each of
/// the actions it asks to be allowed (`matched`: a consent in force covers
/// `action` already). Aborts if not. Returns whether `action` was authorized
/// through the sender's owner (false if `matched`: it was not asked about),
/// and the same of each of `allowed_actions`.
pub fn check_run_as_auth(
    requester: AccountNumber,
    sender: AccountNumber,
    action: ServiceMethod,
    allowed_actions: &[ServiceMethod],
    matched: bool,
) -> (bool, Vec<bool>) {
    let mut state = AuthState::default();
    let mut roots: Vec<usize> = Vec::new();
    if !matched {
        roots.push(state.add_action_root(sender, action));
    }
    for allowed in allowed_actions {
        roots.push(state.add_action_root(sender, allowed.clone()));
    }
    // (The requester asks for itself: it stands behind the question in
    // full.)
    state.set_account_authorized(requester, true);
    state.run();
    if roots.iter().any(|root| !state.vertices[*root].authorized) {
        abort_message("runAs: caller is not authorized");
    }
    let allowed_by_owner = roots[if matched { 0 } else { 1 }..]
        .iter()
        .map(|root| state.vertices[*root].by_owner)
        .collect();
    (
        !matched && state.vertices[roots[0]].by_owner,
        allowed_by_owner,
    )
}

/// Whether the authorizers stand behind `sender` for `action`
/// (`None`: no), and if so whether as its owner.
pub fn authorized_by(
    sender: AccountNumber,
    action: ServiceMethod,
    authorizers: &[AccountNumber],
) -> Option<bool> {
    let mut state = AuthState::default();
    for account in authorizers {
        state.set_account_authorized(*account, false);
    }
    let root = state.add_action_root(sender, action);
    state.run();
    state.vertices[root]
        .authorized
        .then(|| state.vertices[root].by_owner)
}

/// Whether the authorizers stand behind every one of the targets.
///
/// AN AUTHORIZER STANDS BEHIND THE QUESTION AS A MANAGER: whoever collected
/// the authorizers (an approval is a routine action) knows no more of
/// them. That is an owner's standing only for an account that set no
/// owner.
pub fn is_auth(actions: &[AuthTarget], authorizers: &[AccountNumber]) -> bool {
    let mut state = AuthState::default();
    let mut roots: Vec<usize> = Vec::new();
    for account in authorizers {
        state.set_account_authorized(*account, false);
    }
    for target in actions {
        if let Some(action) = &target.action {
            roots.push(state.add_action_root(target.sender, action.clone()));
        } else {
            // No action named: any action, so as an owner
            roots.push(state.add_root(target.sender, true));
        }
    }
    state.run();
    roots.iter().all(|root| state.vertices[*root].authorized)
}
