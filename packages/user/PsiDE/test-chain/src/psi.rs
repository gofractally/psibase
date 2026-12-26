//! Local PSI fixture. Discard only the disposable copy of the kit's Tokens
//! tables. Use Accounts and Tokens themselves to populate the new ledger.
use super::*;
use std::rc::Rc;

pub const USERS: &[&str] = &["alice", "bob", "carol", "door", "other"];
const ISSUER: Account = account!("psi");

fn create_account(name: &str, auth: &str) -> R<Action> {
    actions::pack(
        account!("accounts"),
        "accounts",
        "newNamed",
        &json!({"name":name,"authService":auth,"mode":"requireNew"}),
    )
}

fn initialize(vm: &Rc<Runtime>, state: &mut Chain, calls: &[Action]) -> R<()> {
    let out = vm.transact(state, calls)?;
    if let Some(reason) = out.rejected {
        return Err(format!("Cannot initialize PSI fixture: {reason}"));
    }
    Ok(())
}

// Boot-only setup. The live broker never accepts a request as the issuer,
// Accounts, the HTTP server, or either member of the project service pair.
pub fn prepare(vm: &Rc<Runtime>, state: &mut Chain, app: Option<&str>) -> R<Vec<Action>> {
    let tokens = psio::to_key(&account!("tokens"));
    state
        .rows
        .retain(|(db, key), _| *db != 0 || !key.starts_with(&tokens));
    let mut setup = vec![create_account("psi", "auth-any")?];
    if let Some(app) = app {
        setup.push(create_account(app, "auth-delg")?);
        setup.push(actions::pack(
            Account::from_exact(app).map_err(err)?,
            "accounts",
            "newAccount",
            &json!({"name":format!("{app}+1"),"authService":"auth-delg","mode":"requireNew"}),
        )?);
    } else {
        // The scripted funding suite sends a named HTTP request through
        // Transact. Only that isolated suite needs a local signer for HTTP.
        setup.push(actions::pack(
            account!("http"),
            "accounts",
            "setAuthServ",
            &json!({"authService":"auth-any"}),
        )?);
    }
    initialize(vm, state, &setup)?;

    // The scripted regression starts at 1.0000 PSI for the original three
    // actors and explicitly tests setName. Live users each get 100.0000 PSI.
    let (users, amount) = if app.is_some() {
        (USERS, 1_000_000u64)
    } else {
        (&USERS[..3], 10_000)
    };
    let mut calls = vec![
        actions::pack(ISSUER, "tokens", "init", &json!({}))?,
        actions::pack(
            ISSUER,
            "tokens",
            "create",
            &json!({"precision":4,"max_issued":{"value":amount*100}}),
        )?,
        actions::pack(
            ISSUER,
            "tokens",
            "mint",
            &json!({"token_id":1,"amount":{"value":amount*10},"memo":""}),
        )?,
    ];
    if app.is_some() {
        calls.push(actions::pack(
            ISSUER,
            "tokens",
            "setName",
            &json!({"token_id":1,"name":"psi"}),
        )?);
    }
    for name in users {
        let who = Account::from_exact(name).map_err(err)?;
        calls.push(actions::pack(
            who,
            "tokens",
            "accept",
            &json!({"token_id":1}),
        )?);
        calls.push(actions::pack(
            who,
            "tokens",
            "setState",
            &json!({"token_id":1,"state":1}),
        )?);
        calls.push(actions::pack(
            ISSUER,
            "tokens",
            "transfer",
            &json!({
                "token_id":1, "from":{"trustee":"psi","beneficiary":"psi","kind":0,"tag":"0"},
                "to":{"trustee":name,"beneficiary":name,"kind":0,"tag":"0"},
                "amount":{"value":amount},"memo":"","data":"","flags":0,"terms":0
            }),
        )?);
    }
    Ok(calls)
}

pub fn script(vm: &Rc<Runtime>, state: &mut Chain) -> R<()> {
    let calls = prepare(vm, state, None)?;
    initialize(vm, state, &calls)
}
