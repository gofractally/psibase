//! The owner signs every action. App Store has no runAs grant, no mutable
//! installation authority, and never calls an app it is about to install.
use psibase::{
    files_format::{sha256, Cid},
    services::{accounts, auth_delegate, http_server, ipfs, packages, setcode},
    AccountNumber, Action, Checksum256, ServiceSchema, ServiceWrapper, Subaccount,
};

pub const ROLES: [&str; 2] = ["service", "query"];
pub const MAX_SCHEMAS: usize = 256 * 1024;

pub fn schemas_for(
    owner: AccountNumber,
    texts: &[String],
) -> Result<Vec<ServiceSchema>, &'static str> {
    if owner.value == 0 || owner.is_subaccount() || !(1..=2).contains(&texts.len())
        || texts.iter().map(String::len).sum::<usize>() > MAX_SCHEMAS
    {
        return Err("Expected a primary service and optionally a +1 query, with up to 256 KiB of schemas.");
    }
    texts.iter().enumerate().map(|(index, text)| {
        let schema: ServiceSchema = psio::from_ijson(text).map_err(|_| "Invalid service schema.")?;
        if schema.service != owner.with_subaccount(Subaccount(index as u8)) {
            return Err("The schema must name this service account.");
        }
        if index == 1 && !schema.actions.contains_key("serveSys") {
            return Err("The query schema must provide serveSys.");
        }
        Ok(schema)
    }).collect()
}

pub fn code_files(n: usize) -> Vec<ipfs::CodeFile> {
    ROLES[..n].iter().enumerate().map(|(index, role)| ipfs::CodeFile {
        sub: index as u8, name: format!("server/{role}.wasm"),
    }).collect()
}

/// Shared by the approval plugin and the on-chain check. The CLI may sign
/// the query schema as +1 directly. The single-sender browser uses actAs,
/// which independently checks the owner, its signature and the delegation.
pub fn actions(
    owner: AccountNumber, folder: &str, expected: &str,
    hashes: &[Checksum256], texts: &[String], delegated: bool,
) -> Result<Vec<Action>, &'static str> {
    let schemas = schemas_for(owner, texts)?;
    if hashes.len() != schemas.len() || hashes.contains(&[0; 32]) {
        return Err("Expected one nonzero digest per module.");
    }
    let mut result = Vec::new();
    if schemas.len() == 2 {
        let query = schemas[1].service;
        result.push(accounts::Wrapper::pack_from(owner).preapproveAcc(query));
        result.push(auth_delegate::Wrapper::pack_from(owner).newAccount(
            query, owner, accounts::NewAccountMode::MatchExisting,
        ));
        result.push(http_server::Wrapper::pack_from(owner).registerServer(query));
    }
    for (schema, digest) in schemas.iter().zip(hashes) {
        result.push(setcode::Wrapper::pack_from(owner).authCode(schema.service, *digest, 0, 0));
    }
    result.push(ipfs::Wrapper::pack_from(owner).deploy(folder.to_owned(), code_files(schemas.len()), false));
    for schema in schemas {
        let target = schema.service;
        let act = packages::Wrapper::pack_from(target).setSchema(schema);
        if delegated && target != owner {
            result.push(auth_delegate::Wrapper::pack_from(owner).actAs(target, vec![act]));
        } else {
            result.push(act);
        }
    }
    result.push(crate::Wrapper::pack_from(owner).install(folder.to_owned(), expected.to_owned(), texts.to_vec()));
    result.push(crate::Wrapper::pack_from(owner).release(folder.to_owned(), expected.to_owned()));
    Ok(result)
}

pub fn check_install(owner: AccountNumber, folder: &str, expected: &str, texts: &[String]) -> Result<(), &'static str> {
    use psibase::{DbId, KvHandle, KvMode};
    if ipfs::release_path(folder).is_none() || expected.len() != 59 {
        return Err("Invalid staged installation.");
    }
    let schemas = schemas_for(owner, texts)?;
    let native = KvHandle::new(DbId::Native, &[], KvMode::Read);
    let mut hashes = Vec::new();
    for (index, schema) in schemas.iter().enumerate() {
        let account = schema.service;
        if index == 1 && (
            accounts::Wrapper::call().getAuthOf(account) != auth_delegate::Wrapper::SERVICE
            || auth_delegate::Wrapper::call().getOwner(account) != Some(owner)
            || http_server::Wrapper::call().getServer(owner) != Some(account)
        ) {
            return Err("The +1 query must belong to this app and serve its site.");
        }
        let resolve = |suffix: &str| {
            let path = format!("server/{}.{suffix}", ROLES[index]);
            r_ipfs::Wrapper::call().resolve(owner, folder.into(), path)
                .filter(|entry| entry.version == expected && entry.kind == "file" && entry.encoding.is_empty())
                .ok_or("Missing file or changed installation folder.")
        };
        let row = psibase::kv_get::<psibase::CodeRow, _>(&native, &psibase::code_key(account))
            .ok().flatten().ok_or("Service installation failed.")?;
        // The file CID names the plain Wasm, while row.codeHash names its
        // deterministic Brotli stream. The exact ipfs.deploy required below
        // reads every chunk, compares that stream's hash with the current
        // code, and consumes the matching authCode for each change. Bind
        // that same folder to the approved CID here for either file size.
        if resolve("wasm")?.size == 0 {
            return Err("The approved module is empty.");
        }
        let published = resolve("schema.json")?;
        if published.handle != Cid::raw(sha256(texts[index].as_bytes())).to_string()
            || packages::Wrapper::call().getSchema(account).as_ref() != Some(schema)
        {
            return Err("Installed schema differs from the approved file.");
        }
        hashes.push(row.codeHash);
    }
    let tx = psibase::services::transact::Wrapper::call().getTransaction();
    for delegated in [true, false] {
        let required = actions(owner, folder, expected, &hashes, texts, delegated)?;
        if tx.actions.windows(required.len()).any(|w| w == required) {
            return Ok(());
        }
    }
    Err("The owner must approve the exact service installation and release together.")
}
