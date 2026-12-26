//! External live protocol, including the same challenge/proof as the native run.
use super::*;
use psio::graphql::service::Published;

fn request(session: &mut Option<Session>, message: Value) -> Value {
    run(session, &serde_json::to_vec(&message).unwrap()).unwrap()
}
fn read(session: &mut Option<Session>, user: &str, service: &str, query: &str) -> Value {
    let now = session.as_ref().unwrap().state.clock;
    let res = request(
        session,
        json!({"op":"query","user":user,"service":service,"now":now,"path":"/graphql","body":hx(query.as_bytes())}),
    );
    assert_eq!(res["status"], 200, "{res}");
    let data: Value = serde_json::from_slice(&hex(res["body"].as_str().unwrap()).unwrap()).unwrap();
    assert!(data.get("errors").is_none(), "{data}");
    data["data"].clone()
}
fn native_step(s: &mut Option<Session>, reference: &Reference, index: usize) -> Value {
    let step = &reference.steps[index];
    let (_, _, state) = baseline().unwrap();
    let wire = Wire::from_state(reference.format, &state).unwrap();
    let tx = wire.decode(&step.transaction).unwrap();
    let calls=tx.actions.iter().map(|a|json!({"service":a.service.to_string(),"method":a.method.to_string(),"bytes":hx(&a.rawData)})).collect::<Vec<_>>();
    let proofs = tx
        .claims
        .iter()
        .zip(&step.proofs)
        .map(|(c, p)| json!({"service":c.service.to_string(),"claim":hx(&c.rawData),"proof":p}))
        .collect::<Vec<_>>();
    let now = s.as_ref().unwrap().state.clock;
    let out = request(
        s,
        json!({"op":"submit","now":now,"user":step.actor,"actions":calls,"evidence":proofs}),
    );
    if let Some(expected) = &step.error {
        assert_eq!(out["ok"], false, "{}", step.name);
        assert!(
            out["error"].as_str().unwrap().contains(expected),
            "{}: {out}",
            step.name
        );
        assert!(out.get("events").is_none());
    } else {
        assert_eq!(out["ok"], true, "{}: {out}", step.name);
    }
    out
}
#[test]
fn live_transfer_admission_and_rollback() {
    let reference: Reference = serde_json::from_slice(kit::FIXTURE).unwrap();
    let mut s = None;
    let init = request(
        &mut s,
        json!({"op":"boot","now":reference.clock,"seed":true}),
    );
    assert_eq!(init["accounts"].as_object().unwrap().len(), 5);
    assert_eq!(init["services"].as_array().unwrap().len(), 15);
    let desk = "{desk{tickets{id} events{id issued}}}";
    let empty = read(&mut s, "bob", "tickets", desk);
    for index in [2, 3, 4] {
        let denied = native_step(&mut s, &reference, index);
        assert_eq!(denied["block"], init["block"]);
        assert_eq!(read(&mut s, "bob", "tickets", desk), empty);
    }
    let sale = native_step(&mut s, &reference, 5);
    assert_eq!(sale["block"], reference.block + 1);
    let mut private = false;
    let mut public = false;
    for event in sale["events"].as_array().unwrap() {
        let bytes = hex(event["bytes"].as_str().unwrap()).unwrap();
        let service = Account::from_exact(event["service"].as_str().unwrap()).unwrap();
        assert_eq!(bytes[0..2], 18u16.to_le_bytes());
        assert_eq!(bytes[2..10], service.value.to_le_bytes());
        if service == account!("tickets") {
            private |= event["readers"] == json!(["bob"]);
            public |= event["readers"].is_null();
        }
    }
    assert!(private && public);
    for user in ["", "alice", "carol", "door", "other", "bob"] {
        let view = read(&mut s, user, "tickets", desk);
        assert_eq!(view["desk"]["events"][0]["issued"], 1);
        assert_eq!(
            view["desk"]["tickets"].as_array().unwrap().len(),
            usize::from(user == "bob"),
            "{user}"
        );
    }
    for index in 7..19 {
        native_step(&mut s, &reference, index);
    }
    let win = native_step(&mut s, &reference, 19);
    assert!(win["trace"]
        .as_array()
        .unwrap()
        .contains(&json!("verify-r1.verifysys")));
    let receipt = read(
        &mut s,
        "door",
        "tickets",
        "{receipt(event:1,id:98655463){block}}",
    );
    assert_eq!(receipt["receipt"]["block"], win["block"]);
    for index in 20..22 {
        let denied = native_step(&mut s, &reference, index);
        assert_eq!(denied["block"], win["block"]);
    }
}
#[test]
fn live_node_rpc_and_reset() {
    let now = 1_800_000_000u32;
    let mut s = None;
    let init = request(&mut s, json!({"op":"boot","now":now,"seed":true}));
    assert_eq!(init["clock"], now);
    for service in ["tokens", "nft", "tickets", "accounts"] {
        let response = request(
            &mut s,
            json!({"op":"query","now":now,"user":"bob","service":service,"path":"/pql-schema"}),
        );
        let raw = hex(response["body"].as_str().unwrap()).unwrap();
        Published::from_bytes(&raw).unwrap();
    }
    let tokens = read(&mut s, "bob", "tokens", "{tokens(ids:[1]){id precision}}");
    assert_eq!(tokens["tokens"][0]["precision"], 2);
    let nft = read(
        &mut s,
        "bob",
        "nft",
        "{nftDetails(nftId:98655463){owner{account}}}",
    );
    assert_eq!(nft["nftDetails"], Value::Null);
    let account = read(
        &mut s,
        "bob",
        "accounts",
        r#"{getAccount(accountName:"carol"){accountNum}}"#,
    );
    assert_eq!(account["getAccount"]["accountNum"], "carol");
    let event = read(&mut s, "", "tickets", "{desk{events{starts}}}");
    assert_eq!(event["desk"]["events"][0]["starts"], now);
    request(&mut s, json!({"op":"boot","now":now}));
    let empty = read(&mut s, "bob", "tickets", "{desk{events{id}}}");
    assert_eq!(empty["desk"]["events"], json!([]));
    for user in ["", "mint", "tickets", "unknown"] {
        let msg = json!({"op":"submit","now":now,"user":user,"actions":[{"service":"tickets","method":"consume","bytes":""}]});
        assert!(run(&mut s, &serde_json::to_vec(&msg).unwrap())
            .unwrap_err()
            .contains("test account"));
    }
}

#[test]
fn rebuilt_services_are_scoped_to_one_boot() {
    let mut session = None;
    let mut reference: Reference = serde_json::from_slice(kit::FIXTURE).unwrap();
    let now = reference.clock;
    let mut modules: Slots = [
        &include_bytes!("../kit/tickets.z")[..],
        &include_bytes!("../kit/tickets+1.z")[..],
        &include_bytes!("../kit/verify-tkt.z")[..],
    ]
    .map(|file| miniz_oxide::inflate::decompress_to_vec_zlib(file).unwrap());

    if reference.format == wire::Format::Suffix {
        // An intact historical release must still reach checkout using its
        // original getTransaction layout, including when staged explicitly.
        let mut historical = None;
        let captured = modules.each_ref().map(|data| hx(sha256(data)));
        STAGED.set(modules.clone());
        request(
            &mut historical,
            json!({"op":"boot","now":now,"seed":true,"services":captured}),
        );
        native_step(&mut historical, &reference, 5);

        let mut partial = modules.clone();
        partial[0].extend_from_slice(b"\x00\x05\x03lab\x01");
        let mixed = partial.each_ref().map(|data| hx(sha256(data)));
        STAGED.set(partial);
        let raw = serde_json::to_vec(&json!({"op":"boot","now":now,"seed":true,"services":mixed}))
            .unwrap();
        assert!(run(&mut historical, &raw)
            .unwrap_err()
            .contains("Cannot mix"));
    }

    // Exercise a real service code change and a trailing custom section.
    let old = b"only the organizer";
    let new = b"only the lab owner";
    let pos = modules[0]
        .windows(old.len())
        .position(|b| b == old)
        .unwrap();
    modules[0][pos..pos + old.len()].copy_from_slice(new);
    for module in &mut modules {
        module.extend_from_slice(b"\x00\x05\x03lab\x01");
    }
    let services = modules.each_ref().map(|data| hx(sha256(data)));
    let message = json!({"op":"boot","now":now,"seed":true,"services":services});
    let raw = serde_json::to_vec(&message).unwrap();
    assert_eq!(chain_stage_input(3, 8), 0);
    assert_eq!(chain_stage_input(0, MAX_MODULE as u32 + 1), 0);
    assert!(run(&mut session, &raw).unwrap_err().contains("missing"));
    let mut damaged = modules.clone();
    damaged[2].pop();
    STAGED.set(damaged);
    assert!(run(&mut session, &raw)
        .unwrap_err()
        .contains("hash mismatch"));
    assert!(session.is_none());
    STAGED.set(modules);
    let boot = request(&mut session, message);
    for (i, name) in PROJECT.iter().enumerate() {
        let service = boot["services"]
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["account"] == *name)
            .unwrap();
        assert_eq!(service["source"], "project");
        assert_eq!(service["sha256"], services[i]);
        assert_ne!(service["kitSha256"], services[i]);
    }
    reference.steps[2].error = Some("only the lab owner".into());
    native_step(&mut session, &reference, 2);
    assert!(run(&mut session, &raw).is_err());
    request(&mut session, json!({"op":"boot","now":now,"seed":true}));
    reference.steps[2].error = Some("only the organizer".into());
    native_step(&mut session, &reference, 2);
}

#[test]
fn scripted_psi_fixture_is_opt_in() {
    let script = json!({"suite":"tickets","fixture":"psi","steps":[
      {"as":"psi","actions":[{"service":"tokens","method":"setName","args":{"token_id":1,"name":"psi"}}],"expect":"ok"},
      {"as":"bob","actions":[{"service":"tokens","method":"getBalance","args":{"token_id":1,"account":"bob"}}],"expect":"ok","returns":["081027000000000000"]}
    ]});
    let report = crate::run(&script.to_string()).unwrap();
    assert_eq!(report["ok"], true, "{report}");
    assert_eq!(report["fixture"], "psi");
    assert_eq!(report["nativeParity"], false);
    let mut bad = script;
    bad["fixture"] = json!("wrong");
    assert!(crate::run(&bad.to_string()).is_err());
}

// Reuse kit Wasm under a fresh account. Its embedded Tokens table prefix
// should be inaccessible to the newly named service. The query root's type
// needs no project-specific table, keeping this test independent of the SDK.
fn stage_pair(name: &str, now: u32) -> Value {
    let slots = [
        &include_bytes!("../kit/tokens.z")[..],
        &include_bytes!("../kit/tickets+1.z")[..],
    ]
    .map(|data| miniz_oxide::inflate::decompress_to_vec_zlib(data).unwrap());
    let digests = slots.each_ref().map(|data| hx(sha256(data)));
    let [app, query] = slots;
    STAGED.set([app, query, Vec::new()]);
    json!({"op":"boot","now":now,"app":name,"services":digests})
}

#[test]
fn staging_checks_each_pair_and_rejects_reserved_identities() {
    let now = 1_800_000_000u32;
    let mut s = None;
    for name in [
        "", "give+1", "x-http", "psi", "tokens", "tickets", "alice", "http", "transact",
    ] {
        let msg = stage_pair(name, now);
        assert!(
            run(&mut s, &serde_json::to_vec(&msg).unwrap()).is_err(),
            "{name}"
        );
    }
    let mut bad = stage_pair("give", now);
    bad["services"][1] = bad["services"][0].clone();
    assert!(run(&mut s, &serde_json::to_vec(&bad).unwrap())
        .unwrap_err()
        .contains("hash mismatch"));
    let good = stage_pair("give", now);
    STAGED.with(|slots| slots.borrow_mut()[2] = vec![0; 8]);
    let bytes = serde_json::to_vec(&good).unwrap();
    assert!(run(&mut s, &bytes).unwrap_err().contains("complete hash"));
    assert!(run(&mut s, &bytes).unwrap_err().contains("missing"));
    assert!(s.is_none());
    let init = request(&mut s, stage_pair("give", now));
    assert_eq!(init["app"], "give");
    assert!(run(&mut s, &bytes).is_err());
}

#[test]
fn live_app_pair_uses_real_accounts_balances_and_rollback() {
    let now = 1_800_000_000u32;
    let mut s = None;
    let boot = stage_pair("oakfund", now);
    let init = request(&mut s, boot.clone());
    assert_eq!(init["symbol"], "psi");
    assert_eq!(init["precision"], 4);
    for (i, name) in ["oakfund", "oakfund+1"].iter().enumerate() {
        let service = init["services"]
            .as_array()
            .unwrap()
            .iter()
            .find(|row| row["account"] == *name)
            .unwrap();
        assert_eq!(service["source"], "project");
        assert_eq!(service["sha256"], boot["services"][i]);
        let view = read(
            &mut s,
            "bob",
            "accounts",
            &format!(r#"{{getAccount(accountName:"{name}"){{accountNum}}}}"#),
        );
        assert_eq!(view["getAccount"]["accountNum"], *name);
    }
    let initial = request(&mut s, json!({"op":"balances"}));
    assert_eq!(
        initial["balances"],
        json!({"alice":1_000_000,"bob":1_000_000,"carol":1_000_000,"door":1_000_000,"other":1_000_000})
    );
    assert_eq!(
        initial["trace"]
            .as_array()
            .unwrap()
            .iter()
            .filter(|x| *x == "tokens.getbalance")
            .count(),
        USERS.len()
    );
    let view = read(&mut s, "bob", "oakfund", "{__typename}");
    assert_eq!(view["__typename"], "Query");
    let token = read(&mut s, "alice", "tokens", "{tokens(ids:[1]){id precision}}");
    assert_eq!(token["tokens"][0]["precision"], 4);

    let lookup =
        json!({"service":"tokens","method":"getNamed","args":{"issuer":"psi","name":"psi"}});
    let call =
        |user: &str, actions: Value| json!({"op":"submit","now":now,"user":user,"actions":actions});
    for user in ["psi", "mint", "oakfund", "http", ""] {
        let message = call(user, json!([lookup]));
        assert!(run(&mut s, &serde_json::to_vec(&message).unwrap())
            .unwrap_err()
            .contains("test account"));
    }
    let answer = request(&mut s, call("alice", json!([lookup])));
    let id: Option<u32> =
        psio::from_pssz(&hex(answer["returns"][0].as_str().unwrap()).unwrap()).unwrap();
    assert_eq!(id, Some(1));

    let pay = json!({"service":"tokens","method":"transfer","args":{
        "token_id":1, "from":{"trustee":"bob","beneficiary":"bob","kind":0,"tag":"0"},
        "to":{"trustee":"alice","beneficiary":"alice","kind":0,"tag":"0"},
        "amount":{"value":1234},"memo":"Campaign 1","flags":0,"terms":0,"data":""
    }});
    // The staged action must execute under its new account. Even if the
    // service bytes are identical, the DB forbids writes to Tokens' tables.
    // Rejection also rolls back the preceding payment in this transaction.
    let init = actions::pack(account!("bob"), "tokens", "init", &json!({})).unwrap();
    let staged = json!({"service":"oakfund","method":"init","bytes":hx(init.rawData)});
    let failed = request(&mut s, call("bob", json!([pay, staged])));
    assert_eq!(failed["ok"], false);
    assert!(failed["error"]
        .as_str()
        .unwrap()
        .contains("oakfund cannot write"));
    assert!(failed["trace"]
        .as_array()
        .unwrap()
        .contains(&json!("oakfund.init")));
    assert_eq!(failed["block"], answer["block"]);
    assert!(failed.get("events").is_none());
    assert_eq!(
        request(&mut s, json!({"op":"balances"}))["balances"],
        initial["balances"]
    );
    let spoof = request(&mut s, call("carol", json!([pay])));
    assert_eq!(spoof["ok"], false);
    let settled = request(&mut s, call("bob", json!([pay])));
    assert_eq!(settled["ok"], true);
    let rows = s.as_ref().unwrap().state.rows.clone();
    let final_state = request(&mut s, json!({"op":"balances","now":now}));
    assert_eq!(final_state["block"], settled["block"]);
    assert_eq!(final_state["balances"]["bob"], 998766);
    assert_eq!(final_state["balances"]["alice"], 1001234);
    assert_eq!(final_state["balances"]["carol"], 1000000);
    assert_eq!(s.as_ref().unwrap().state.rows, rows);

    request(&mut s, json!({"op":"boot","now":now}));
    let tickets = request(&mut s, json!({"op":"balances"}));
    assert_eq!(tickets["precision"], 2);
    assert_eq!(tickets["balances"]["bob"], 10000);
    assert!(tickets["symbol"].is_null());
    let old =
        json!({"op":"query","now":now,"user":"alice","service":"oakfund","path":"/pql-schema"});
    assert!(run(&mut s, &serde_json::to_vec(&old).unwrap()).is_err());
}
