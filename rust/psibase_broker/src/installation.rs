//! A one-shot App Store approval can describe a fixed service installation.
//! Never expose a general "add as" method or a guarded service permission.
//! Keep these names and argument checks in sync with Supervisor's consent gate.
use crate::TxAction;
use psibase_client_plugin::AccountNumber;
use psio::{PsszPack, PsszUnpack};

const INVALID: &str = "invalid App Store installation";
const SET_SCHEMA: u64 = 7909976915048398848; // MethodNumber::from_name("setSchema")

#[derive(Clone, PsszPack, PsszUnpack)]
struct Inner {
    sender: u64,
    service: u64,
    method: u64,
    args: Vec<u8>,
}

fn decode<T: psio::pssz::PsszPack<psio::pssz::Pssz> + psio::pssz::PsszUnpack<psio::pssz::Pssz>>(input: &[u8]) -> Result<T, String> {
    let value: T = psio::from_pssz(input).map_err(|_| INVALID)?;
    if psio::to_pssz(&value) != input {
        return Err(INVALID.into());
    }
    Ok(value)
}

pub(crate) fn expand(user: &str, data: &[u8]) -> Result<Vec<TxAction>, String> {
    let owner = AccountNumber::from_text(user).filter(|n| n.subaccount() == 0).ok_or(INVALID)?.value;
    let query = owner | 1;
    let items = decode::<Vec<Vec<u8>>>(data)?;
    let pair = match items.len() {
        5 | 6 => false,
        10 | 11 => true,
        _ => return Err(INVALID.into()),
    };
    let mut out = Vec::new();
    let mut push = |service: &str, method: &str, data: Vec<u8>| {
        out.push(TxAction { service: service.into(), method: method.into(), data });
    };
    let mut iter = items.into_iter();
    let mut next = || iter.next().ok_or(INVALID.to_string());
    if pair {
        // Only the primary's own +1 account, matching the current owner and
        // auth service when it exists. Never accept a caller-selected owner.
        let args = next()?;
        let create = next()?;
        let server = next()?;
        if args != psio::to_pssz(&(query,)) || create != psio::to_pssz(&(query, owner, 1u8)) || server != args {
            return Err(INVALID.into());
        }
        push("accounts", "preapproveAcc", args);
        push("auth-delg", "newAccount", create);
        push("http", "registerServer", server);
    }
    let n = if pair { 2 } else { 1 };
    for index in 0..n {
        let args = next()?;
        let (target, hash, vm, version): (u64, [u8; 32], u8, u8) = decode(&args)?;
        if target != owner + index as u64 || hash == [0; 32] || vm != 0 || version != 0 {
            return Err(INVALID.into());
        }
        push("setcode", "authCode", args);
    }
    let deploy = next()?;
    let (folder, files, site): (String, Vec<(u8, String)>, bool) = decode(&deploy)?;
    let paths = [(0, "server/service.wasm".to_string()), (1, "server/query.wasm".to_string())];
    if site || files != paths[..n] {
        return Err(INVALID.into());
    }
    push("ipfs", "deploy", deploy);
    push("packages", "setSchema", next()?);
    if pair {
        let args = next()?;
        let (target, calls): (u64, Vec<Inner>) = decode(&args)?;
        if target != query || calls.len() != 1 || calls[0].sender != query
            || calls[0].service != AccountNumber::from_text("packages").unwrap().value
            || calls[0].method != SET_SCHEMA
        {
            return Err(INVALID.into());
        }
        push("auth-delg", "actAs", args);
    }
    let install = next()?;
    let release = next()?;
    let (path, expected, schemas): (String, String, Vec<String>) = decode(&install)?;
    if path != folder || !path.starts_with("/apps/") || expected.len() != 59 || schemas.len() != n
        || release != psio::to_pssz(&(path, expected)) {
        return Err(INVALID.into());
    }
    push("appstore", "install", install);
    push("appstore", "release", release);
    if let Some(args) = iter.next() {
        let (folder, _, _, _): (String, String, String, String) = decode(&args)?;
        if folder != "/site" { return Err(INVALID.into()); }
        push("appstore", "list", args);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fixture() -> Vec<Vec<u8>> {
        let owner = AccountNumber::from_text("alice").unwrap().value;
        let q = owner + 1;
        let folder = "/apps/pside/v1".to_string();
        let cid = format!("bafybei{}", "a".repeat(52));
        let schema = Inner {
            sender: q,
            service: AccountNumber::from_text("packages").unwrap().value,
            method: SET_SCHEMA,
            args: vec![4],
        };
        vec![
            psio::to_pssz(&(q,)),
            psio::to_pssz(&(q, owner, 1u8)),
            psio::to_pssz(&(q,)),
            psio::to_pssz(&(owner, [1u8;32], 0u8, 0u8)),
            psio::to_pssz(&(q, [2u8;32], 0u8, 0u8)),
            psio::to_pssz(&(folder.clone(), vec![(0u8,"server/service.wasm".to_owned()), (1u8,"server/query.wasm".to_owned())], false)),
            vec![3],
            psio::to_pssz(&(q, vec![schema])),
            psio::to_pssz(&(folder.clone(),cid.clone(), vec!["{}".to_owned();2])),
            psio::to_pssz(&(folder,cid)),
        ]
    }

    #[test]
    fn only_a_paired_same_owner_install_and_release() {
        let data = fixture();
        let wire = psio::to_pssz(&data);
        assert_eq!(expand("alice", &wire).unwrap().len(), 10);
        assert!(expand("alice+1", &wire).is_err());
        assert!(expand("bob", &wire).is_err());
        for i in [0, 1, 2, 3, 4, 5, 7, 8, 9] {
            let mut changed = data.clone();
            changed[i] = vec![];
            assert!(expand("alice", &psio::to_pssz(&changed)).is_err());
        }
        let (q, mut nested): (u64,Vec<Inner>) = decode(&data[7]).unwrap();
        let mut changed = data.clone();
        nested[0].method += 1;
        changed[7] = psio::to_pssz(&(q,nested));
        assert!(expand("alice", &psio::to_pssz(&changed)).is_err());
        changed[7] = data[7].clone();
        changed[1] = psio::to_pssz(&(q, q-1, 0u8));
        assert!(expand("alice", &psio::to_pssz(&changed)).is_err());
    }
}
