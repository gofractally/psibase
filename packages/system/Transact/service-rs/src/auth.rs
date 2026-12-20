//! Who stands behind an account: the graph of the accounts an auth service
//! names as its delegates (`getDlgsSys`), walked until each account asked
//! about is authorized (`isAuthSys`) or nothing is left to ask. The calls
//! are made in the order the C++ makes them.

use crate::state::{accounts, check};
use crate::AuthTarget;
use psibase::services::transact::auth_interface::AuthWrapper;
use psibase::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Vertex {
    account: AccountNumber,
    auth_service: AccountNumber,
    parents: Vec<usize>,
    children: Vec<usize>,
    authorized: bool,
    queued: bool,
    refs: u16,
    action: Option<ServiceMethod>,
    // The root whose action this is (a vertex asked about with no action
    // has none)
    root: Option<usize>,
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
    // Who stands behind an account is asked FOR ONE ACTION all the way
    // down: the accounts an auth service names as its delegates are asked
    // about the action their root was asked about
    // (gofractally/psibase#2666). So a vertex is an account for one
    // root's action, or an account asked about with no action. (A root
    // made for an action is not here.)
    by_account: BTreeMap<(u64, Option<usize>), usize>,
    stack: Vec<usize>,
    // The accounts that stand as they are, whatever the action
    direct: Vec<AccountNumber>,
}

impl AuthState {
    fn vertex_of(&mut self, account: AccountNumber) -> usize {
        self.vertex_for(account, None)
    }

    // The vertex of an account for the action of the root `root`
    fn vertex_for(&mut self, account: AccountNumber, root: Option<usize>) -> usize {
        if let Some(at) = self.by_account.get(&(account.value, root)) {
            return *at;
        }
        self.vertices.push(Vertex {
            account,
            action: root.and_then(|root| self.vertices[root].action.clone()),
            root,
            authorized: root.is_some() && self.direct.contains(&account),
            ..Default::default()
        });
        self.by_account
            .insert((account.value, root), self.vertices.len() - 1);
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
        self.vertices[at].root = Some(at);
        self.stack.push(at);
        at
    }

    fn set_account_authorized(&mut self, account: AccountNumber) {
        if !self.direct.contains(&account) {
            self.direct.push(account);
        }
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

    fn get_delegates(&mut self, at: usize) {
        let delegates = AuthWrapper::call_to(self.vertices[at].auth_service)
            .getDlgsSys(self.vertices[at].account, self.vertices[at].action.clone());
        let root = self.vertices[at].root;
        for delegate in delegates {
            let child = self.vertex_for(delegate, root);
            if !self.vertices[child].queued && !self.vertices[child].authorized {
                self.stack.push(child);
                self.vertices[child].queued = true;
            }
            if self.vertices[child].incref() {
                self.update_child_refs(child, Vertex::incref);
            }
            self.vertices[child].parents.push(at);
            self.vertices[at].children.push(child);
        }
    }

    fn check_auth(&mut self, at: usize) {
        let authorizers: Vec<AccountNumber> = self.vertices[at]
            .children
            .iter()
            .filter(|child| self.vertices[**child].authorized)
            .map(|child| self.vertices[*child].account)
            .collect();
        if AuthWrapper::call_to(self.vertices[at].auth_service).isAuthSys(
            self.vertices[at].account,
            authorizers,
            self.vertices[at].action.clone(),
        ) {
            self.set_authorized(at);
        }
    }

    fn run(&mut self) {
        while let Some(at) = self.stack.pop() {
            self.vertices[at].queued = false;
            if self.vertices[at].refs > 0 {
                if self.vertices[at].auth_service.value == 0 {
                    self.vertices[at].auth_service =
                        accounts().getAuthOf(self.vertices[at].account);
                    self.get_delegates(at);
                }
                self.check_auth(at);
            }
        }
    }
}

/// Whether `requester` may act as `sender` for `action` and for each of
/// the actions it asks to be allowed (`matched`: a consent in force covers
/// `action` already). Aborts if not.
pub fn check_run_as_auth(
    requester: AccountNumber,
    sender: AccountNumber,
    action: ServiceMethod,
    allowed_actions: &[ServiceMethod],
    matched: bool,
) {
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
