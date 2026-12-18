//! Who stands behind an account: the graph of the accounts an auth service
//! names as its delegates (`getDlgsSys`), walked until each account asked
//! about is authorized (`isAuthSys`) or nothing is left to ask. The calls
//! are made in the order the C++ makes them.

use crate::state::{accounts, check, is_owner_level, owner_row_of};
use crate::AuthTarget;
use psibase::services::transact::auth_interface::AuthWrapper;
use psibase::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Vertex {
    account: AccountNumber,
    // The auth services asked about this vertex, in order: for an
    // owner-level action the account's owner only; otherwise its manager,
    // then its owner if it has an owner row that names another service
    // (`isAuthSys` carries no flags: one service is asked once).
    auth_service: [AccountNumber; 2],
    parents: Vec<usize>,
    // The delegates of both; `child_service[i]`: which of the two named
    // `children[i]`.
    children: Vec<usize>,
    child_service: Vec<u8>,
    // `auth_service[0]` is the account's owner: an owner-level action, or
    // an account with no owner row
    owner_only: bool,
    // Authorized through the account's owner's service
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
    // The vertex of an account (a root made for an action is not here)
    by_account: BTreeMap<u64, usize>,
    stack: Vec<usize>,
}

impl AuthState {
    fn vertex_of(&mut self, account: AccountNumber) -> usize {
        if let Some(at) = self.by_account.get(&account.value) {
            return *at;
        }
        self.vertices.push(Vertex {
            account,
            ..Default::default()
        });
        self.by_account
            .insert(account.value, self.vertices.len() - 1);
        self.vertices.len() - 1
    }

    // Safe to call multiple times
    fn add_root(&mut self, account: AccountNumber) -> usize {
        let at = self.vertex_of(account);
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
            refs: 1,
            queued: true,
            ..Default::default()
        });
        let at = self.vertices.len() - 1;
        self.stack.push(at);
        at
    }

    fn set_account_authorized(&mut self, account: AccountNumber) {
        let at = self.vertex_of(account);
        if !self.vertices[at].authorized {
            // The queue isn't set up for removing arbitrary items
            check(
                !self.vertices[at].queued,
                "addRoot should be called after setAuthorized",
            );
            self.set_authorized(at);
        }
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
    // account's row (a call of accounts) and one of its owner row.
    fn get_auth_services(&mut self, at: usize) {
        let account = self.vertices[at].account;
        let manager = accounts().getAuthOf(account);
        let owner = owner_row_of(account);
        let owner_level = self.vertices[at]
            .action
            .as_ref()
            .is_some_and(|action| is_owner_level(manager, action.service, action.method));
        if owner_level {
            self.vertices[at].auth_service[0] = owner.unwrap_or(manager);
            self.vertices[at].owner_only = true;
        } else {
            self.vertices[at].auth_service[0] = manager;
            self.vertices[at].owner_only = owner.is_none();
            if let Some(owner) = owner {
                if owner != manager {
                    self.vertices[at].auth_service[1] = owner;
                }
            }
        }
    }

    fn get_delegates(&mut self, at: usize, which: u8) {
        let delegates = AuthWrapper::call_to(self.vertices[at].auth_service[which as usize])
            .getDlgsSys(self.vertices[at].account, self.vertices[at].action.clone());
        for delegate in delegates {
            let child = self.vertex_of(delegate);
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
            // The authorized delegates that this auth service named
            let authorizers: Vec<AccountNumber> = self.vertices[at]
                .children
                .iter()
                .zip(&self.vertices[at].child_service)
                .filter(|(child, named_by)| {
                    **named_by == which && self.vertices[**child].authorized
                })
                .map(|(child, _)| self.vertices[*child].account)
                .collect();
            if AuthWrapper::call_to(auth_service).isAuthSys(
                self.vertices[at].account,
                authorizers,
                self.vertices[at].action.clone(),
            ) {
                self.vertices[at].by_owner = which == 1 || self.vertices[at].owner_only;
                self.set_authorized(at);
                break;
            }
        }
    }

    fn run(&mut self) {
        while let Some(at) = self.stack.pop() {
            self.vertices[at].queued = false;
            if self.vertices[at].refs > 0 {
                if self.vertices[at].auth_service[0].value == 0 {
                    self.get_auth_services(at);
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
    state.set_account_authorized(requester);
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

/// Whether the authorizers stand behind every one of the targets
pub fn is_auth(actions: &[AuthTarget], authorizers: &[AccountNumber]) -> bool {
    let mut state = AuthState::default();
    let mut roots: Vec<usize> = Vec::new();
    for account in authorizers {
        state.set_account_authorized(*account);
    }
    for target in actions {
        if authorizers.contains(&target.sender) {
            // The sender among the authorizers counts directly, with an
            // action or without.
        } else if let Some(action) = &target.action {
            roots.push(state.add_action_root(target.sender, action.clone()));
        } else {
            roots.push(state.add_root(target.sender));
        }
    }
    state.run();
    roots.iter().all(|root| state.vertices[*root].authorized)
}
