//! A repository is an independent read boundary. Objects are immutable and
//! validated bottom-up. Ref changes and permission checks share one CAS row.
use super::{denied, SERVICE};
use base64::{engine::general_purpose::STANDARD, Engine};
use psibase_client_plugin::{table, Batch, Error, Result, Table};
use psio::{JsonText, PsszPack, PsszUnpack, ToPsszSchema};
use serde_json::{json, Value};
use sha1::{Digest, Sha1};

pub(super) mod bundle;
const CHUNK: usize = 192 * 1024;
const LIMIT: usize = 8 * 1024 * 1024;
#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Catalog {
    names: Vec<String>,
}
table!(Catalog, persistent, u8, |_row| 0);

// Separate from the original catalog so adding opt-in creation rights never
// changes the stored format of existing repositories or grants.
#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, JsonText, psio::GraphqlObject)]
pub struct Request {
    app: String,
    access: String,
    name: String,
}
#[derive(Clone, Default, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Permissions {
    pub(crate) creators: Vec<String>,
    pub(crate) requests: Vec<Request>,
}
table!(Permissions, persistent, u8, |_row| 0);
const MAX_REQUESTS: usize = 128;

#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Repository {
    name: String,
    pub(crate) refs: String,
    pub(crate) grants: String,
    pub(crate) size: u64,
    serial: u64,
}
table!(Repository, persistent, String, |row| row.name.clone());
#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Object {
    id: String,
    kind: String,
    bytes: Vec<u8>,
}
table!(Object, persistent, String, |row| row.id.clone());
#[derive(Clone, PsszPack, PsszUnpack, ToPsszSchema, JsonText)]
pub struct Pending {
    slot: String,
    id: String,
    kind: String,
    bytes: Vec<u8>,
}
table!(Pending, persistent, String, |row| row.slot.clone());

fn invalid() -> Error {
    Error::new("Invalid Git operation, reference or object.")
}
fn changed() -> Error {
    Error::new("The repository changed. Fetch it and retry.")
}
fn field<'a>(v: &'a Value, key: &str) -> Result<&'a str> {
    v[key].as_str().ok_or_else(invalid)
}
fn parsed(s: &str) -> Result<Value> {
    serde_json::from_str(s).map_err(|_| invalid())
}
fn name(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 96
        && !s.ends_with('.')
        && !s.ends_with(".lock")
        && s.as_bytes()[0].is_ascii_alphanumeric()
        && s.bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        && !s.contains("..")
}
// App origins use a canonical primary account label beginning with a letter.
// Never use user-provided text to supply the namespace of a new repository.
pub(super) fn app_name(s: &str) -> bool {
    s != SERVICE
        && s != psibase_client_plugin::envelope::HOST
        && s.as_bytes().first().is_some_and(u8::is_ascii_lowercase)
        && s.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-')
        && psibase_client_plugin::names::AccountNumber::from_text(s).is_some()
}
fn repository_name(key: &str) -> bool {
    match key.split_once('/') {
        None => name(key),
        Some((app, project)) => app_name(app) && name(project),
    }
}

impl Permissions {
    fn view(&self) -> Value {
        let requests = self
            .requests
            .iter()
            .map(|r| json!({"app": r.app, "access": r.access, "name": r.name}))
            .collect::<Vec<_>>();
        json!({"creators": self.creators, "requests": requests})
    }

    // This deliberately looks up neither the proposed name nor any grants.
    // A caller receives the same response even for another app's private repo.
    fn request(&mut self, app: &str, q: &Value) -> Result<Value> {
        if !app_name(app) {
            return Err(denied());
        }
        let access = field(q, "access")?;
        let project = if q.get("name").is_some() {
            field(q, "name")?
        } else {
            ""
        };
        if !matches!(access, "create" | "read" | "write")
            || (!project.is_empty() && !repository_name(project))
            || (access == "create" && project.contains('/'))
        {
            return Err(invalid());
        }
        self.requests.retain(|r| r.app != app);
        if self.requests.len() >= MAX_REQUESTS {
            return Err(Error::new("Open Git and dismiss an earlier request first."));
        }
        self.requests.push(Request {
            app: app.into(),
            access: access.into(),
            name: project.into(),
        });
        Ok(json!({"pending":true}))
    }

    fn manage(&mut self, caller: &str, op: &str, q: &Value) -> Result<Value> {
        if caller != SERVICE {
            return Err(denied());
        }
        if op == "permissions" {
            return Ok(self.view());
        }
        let app = field(q, "app")?;
        if !app_name(app) {
            return Err(invalid());
        }
        match op {
            "dismiss" => self.requests.retain(|r| r.app != app),
            "allowCreate" => {
                let allow = q["allow"].as_bool().ok_or_else(invalid)?;
                self.creators.retain(|c| c != app);
                if allow {
                    self.creators.push(app.into());
                }
                self.requests
                    .retain(|r| r.app != app || r.access != "create");
            }
            _ => return Err(invalid()),
        }
        Ok(self.view())
    }

    fn resolve_grant(&mut self, app: &str, key: &str, access: &str) -> bool {
        let count = self.requests.len();
        self.requests.retain(|r| {
            !(r.app == app
                && r.access != "create"
                && (r.name.is_empty() || r.name == key)
                && (access == "write" || access == r.access))
        });
        self.requests.len() != count
    }

    fn new_repository(&self, app: &str, project: &str) -> Result<Repository> {
        if !name(project) {
            return Err(invalid());
        }
        let mut acl = json!({});
        let name = if app == SERVICE {
            project.into()
        } else {
            if !app_name(app) || !self.creators.iter().any(|c| c == app) {
                return Err(denied());
            }
            acl[app] = json!("write");
            format!("{app}/{project}")
        };
        Ok(Repository {
            name,
            refs: "{}".into(),
            grants: acl.to_string(),
            size: 0,
            serial: 0,
        })
    }
}

async fn permissions(app: &str, op: &str, q: &Value) -> Result<Value> {
    if (op == "request") == (app == SERVICE) {
        return Err(denied());
    }
    let table = Table::<Permissions>::new();
    let prior = table.get(&0).await?;
    let mut next = prior.clone().unwrap_or_default();
    let response = if op == "request" {
        next.request(app, q)?
    } else {
        next.manage(app, op, q)?
    };
    if op != "permissions" && !table.put_if(&next, prior.as_ref()).await? {
        return Err(changed());
    }
    if op != "permissions" {
        super::live::changed();
    }
    Ok(response)
}

async fn create(app: &str, project: &str) -> Result<Value> {
    let mut batch = Batch::new();
    let row = if app == SERVICE {
        Permissions::default().new_repository(app, project)?
    } else {
        let current = Table::<Permissions>::new()
            .get(&0)
            .await?
            .ok_or_else(denied)?;
        // The capability must still exist when both new rows become visible.
        // A concurrent revocation aborts the entire create.
        batch = batch.put_if(&current, Some(&current));
        current.new_repository(app, project)?
    };
    let prior = Table::<Catalog>::new().get(&0).await?;
    let mut cat = prior.clone().unwrap_or(Catalog { names: vec![] });
    if cat.names.contains(&row.name) {
        return Err(Error::new("That repository already exists."));
    }
    cat.names.push(row.name.clone());
    if !batch
        .put_if(&cat, prior.as_ref())
        .put_if(&row, None)
        .commit()
        .await?
    {
        return Err(changed());
    }
    super::live::changed();
    refs(&row, app)
}

fn oid(s: &str) -> bool {
    s.len() == 40
        && s.bytes()
            .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f'))
}
fn branch(s: &str) -> bool {
    !s.is_empty()
        && s.len() <= 200
        && s != "HEAD"
        && !s.starts_with('-')
        && s.split('/').all(|x| {
            !x.is_empty()
                && !x.starts_with('.')
                && !x.ends_with('.')
                && !x.ends_with(".lock")
                && !x.contains("..")
                && !x.contains("@{")
                && !x
                    .bytes()
                    .any(|b| b <= 32 || b == 127 || b"~^:?*[\\".contains(&b))
        })
}
fn access(repo: &Repository, app: &str, write: bool) -> Result<bool> {
    let grants = parsed(&repo.grants)?;
    Ok(app == SERVICE || grants[app] == "write" || (!write && grants[app] == "read"))
}
pub async fn authorize(app: &str, key: &str, write: bool) -> Result<Repository> {
    if !repository_name(key) {
        return Err(invalid());
    }
    let row = Table::<Repository>::new()
        .get(&key.to_string())
        .await?
        .ok_or_else(denied)?;
    if !access(&row, app, write)? {
        return Err(denied());
    }
    Ok(row)
}
pub async fn list(app: &str) -> Result<Vec<String>> {
    let mut out = Vec::new();
    if let Some(catalog) = Table::<Catalog>::new().get(&0).await? {
        for key in catalog.names {
            if app == SERVICE || authorize(app, &key, false).await.is_ok() {
                out.push(key)
            }
        }
    }
    Ok(out)
}
fn refs(r: &Repository, app: &str) -> Result<Value> {
    let mut result =
        json!({"name":r.name,"refs":parsed(&r.refs)?,"bytes":r.size,"write":access(r,app,true)?});
    if app == SERVICE {
        result["grants"] = parsed(&r.grants)?;
    }
    Ok(result)
}
fn children(kind: &str, data: &[u8]) -> Result<Vec<(String, &'static str)>> {
    let mut out = Vec::new();
    match kind {
        "blob" => {}
        "tree" => {
            let mut data = data;
            while !data.is_empty() {
                let end = data.iter().position(|c| *c == 0).ok_or_else(invalid)?;
                let (header, rest) = data.split_at(end);
                let space = header.iter().position(|c| *c == b' ').ok_or_else(invalid)?;
                let filename = &header[space + 1..];
                if filename.is_empty()
                    || filename == b"."
                    || filename == b".."
                    || filename.eq_ignore_ascii_case(b".git")
                    || filename.contains(&b'/')
                    || filename.contains(&b'\\')
                    || rest.len() < 21
                {
                    return Err(invalid());
                }
                let ty = match &header[..space] {
                    b"40000" => "tree",
                    b"100644" | b"100755" => "blob",
                    _ => return Err(invalid()),
                };
                out.push((rest[1..21].iter().map(|b| format!("{b:02x}")).collect(), ty));
                data = &rest[21..];
                if out.len() > 4096 {
                    return Err(invalid());
                }
            }
        }
        "commit" => {
            let end = data
                .windows(2)
                .position(|p| p == b"\n\n")
                .ok_or_else(invalid)?;
            let mut lines = std::str::from_utf8(&data[..end])
                .map_err(|_| invalid())?
                .lines()
                .peekable();
            let tree = lines
                .next()
                .and_then(|s| s.strip_prefix("tree "))
                .filter(|s| oid(s))
                .ok_or_else(invalid)?;
            out.push((tree.into(), "tree"));
            while let Some(parent) = lines.peek().and_then(|s| s.strip_prefix("parent ")) {
                if !oid(parent) || out.len() > 128 {
                    return Err(invalid());
                }
                out.push((parent.into(), "commit"));
                lines.next();
            }
            if !lines.next().is_some_and(|s| s.starts_with("author "))
                || !lines.next().is_some_and(|s| s.starts_with("committer "))
                || lines.any(|s| {
                    ["tree ", "parent ", "author ", "committer "]
                        .iter()
                        .any(|p| s.starts_with(p))
                })
            {
                return Err(invalid());
            }
        }
        _ => return Err(invalid()),
    }
    Ok(out)
}
fn object_id(kind: &str, bytes: &[u8]) -> String {
    let mut hash = Sha1::new();
    hash.update(format!("{kind} {}\0", bytes.len()));
    hash.update(bytes);
    format!("{:x}", hash.finalize())
}
async fn object(repo: &str, id: &str) -> Result<Option<Object>> {
    if !oid(id) {
        return Err(invalid());
    }
    Table::<Object>::new().get(&format!("{repo}/{id}")).await
}
async fn require(repo: &str, id: &str, kind: &str) -> Result<()> {
    if !object(repo, id).await?.is_some_and(|o| o.kind == kind) {
        return Err(Error::new(
            "Upload referenced objects before their parents.",
        ));
    }
    Ok(())
}
async fn put(app: &str, old: &Repository, q: &Value) -> Result<Value> {
    let hash = field(q, "oid")?;
    let kind = field(q, "kind")?;
    if !oid(hash) || !matches!(kind, "commit" | "tree" | "blob") {
        return Err(invalid());
    }
    let slot = format!("{}/{app}", old.name);
    let id = format!("{}/{hash}", old.name);
    let table = Table::<Pending>::new();
    let prior = table.get(&slot).await?;
    let offset = q["offset"].as_u64().ok_or_else(invalid)?;
    let mut row = if offset == 0 {
        Pending {
            slot: slot.clone(),
            id: id.clone(),
            kind: kind.into(),
            bytes: vec![],
        }
    } else {
        prior
            .clone()
            .filter(|p| p.id == id && p.kind == kind && p.bytes.len() as u64 == offset)
            .ok_or_else(changed)?
    };
    let part = STANDARD.decode(field(q, "data")?).map_err(|_| invalid())?;
    if part.len() > CHUNK || row.bytes.len() + part.len() > LIMIT {
        return Err(invalid());
    }
    row.bytes.extend(part);
    let mut next = old.clone();
    next.serial += 1;
    if !q["last"].as_bool().ok_or_else(invalid)? {
        if !Batch::new()
            .put_if(&next, Some(old))
            .put_if(&row, prior.as_ref())
            .commit()
            .await?
        {
            return Err(changed());
        }
        return Ok(json!({"offset":row.bytes.len()}));
    }
    if object_id(kind, &row.bytes) != hash {
        return Err(Error::new("The Git object does not match its object ID."));
    }
    for (child, ty) in children(kind, &row.bytes)? {
        require(&old.name, &child, ty).await?
    }
    let mut batch = Batch::new().erase::<Pending>(&slot);
    if let Some(existing) = object(&old.name, hash).await? {
        if existing.kind != kind || existing.bytes != row.bytes {
            return Err(invalid());
        }
    } else {
        next.size += row.bytes.len() as u64;
        batch = batch.put_if(
            &Object {
                id,
                kind: kind.into(),
                bytes: row.bytes,
            },
            None,
        );
    }
    if !batch.put_if(&next, Some(old)).commit().await? {
        return Err(changed());
    }
    if next.size != old.size {
        super::live::changed();
    }
    Ok(json!({"oid":hash}))
}
pub async fn execute(app: &str, q: &Value) -> Result<Value> {
    let op = field(q, "op")?;
    match op {
        "list" => return Ok(json!(list(app).await?)),
        "request" | "dismiss" | "allowCreate" | "permissions" => {
            return permissions(app, op, q).await
        }
        "create" => return create(app, field(q, "name")?).await,
        _ => {}
    }
    let key = field(q, "name")?;
    let row = authorize(app, key, !matches!(op, "refs" | "get" | "has")).await?;
    let mut next = row.clone();
    let mut batch = Batch::new();
    next.serial += 1;
    match op {
        "refs" => return refs(&row, app),
        "grant" => {
            if app != SERVICE {
                return Err(denied());
            }
            let target = field(q, "app")?;
            let access = field(q, "access")?;
            if !app_name(target) || !matches!(access, "write" | "read" | "none") {
                return Err(invalid());
            }
            let mut acl = parsed(&row.grants)?;
            if access == "none" {
                acl.as_object_mut().ok_or_else(invalid)?.remove(target);
            } else {
                acl[target] = json!(access);
                if let Some(prior) = Table::<Permissions>::new().get(&0).await? {
                    let mut policy = prior.clone();
                    if policy.resolve_grant(target, key, access) {
                        batch = batch.put_if(&policy, Some(&prior));
                    }
                }
            }
            next.grants = acl.to_string();
        }
        "advance" => {
            let b = field(q, "branch")?;
            let id = field(q, "oid")?;
            let mut refs = parsed(&row.refs)?;
            if !branch(b) || !oid(id) || q.get("expected") != Some(&refs[b]) {
                return Err(changed());
            }
            if refs
                .as_object()
                .ok_or_else(invalid)?
                .keys()
                .any(|s| s.starts_with(&format!("{b}/")) || b.starts_with(&format!("{s}/")))
            {
                return Err(invalid());
            }
            require(key, id, "commit").await?;
            // A writer must supply an actual path from the proposed tip
            // back to the previous head. A new branch needs no proof.
            if let Some(old) = refs[b].as_str() {
                let mut cursor = id;
                let steps = q["path"].as_array().ok_or_else(invalid)?;
                for step in steps {
                    let parent = step.as_str().ok_or_else(invalid)?;
                    let obj = object(key, cursor).await?.ok_or_else(invalid)?;
                    if obj.kind != "commit"
                        || !children("commit", &obj.bytes)?
                            .iter()
                            .any(|(h, k)| *k == "commit" && h == parent)
                    {
                        return Err(changed());
                    }
                    cursor = parent;
                }
                if cursor != old {
                    return Err(changed());
                }
            }
            refs[b] = json!(id);
            next.refs = refs.to_string();
        }
        "get" | "has" => {
            let hit = object(key, field(q, "oid")?).await?;
            authorize(app, key, false).await?;
            if op == "has" {
                return Ok(json!(hit.is_some()));
            }
            let obj = hit.ok_or_else(invalid)?;
            let at = q["offset"]
                .as_u64()
                .filter(|v| *v <= obj.bytes.len() as u64)
                .ok_or_else(invalid)? as usize;
            return Ok(
                json!({"kind":obj.kind,"size":obj.bytes.len(),"data":STANDARD.encode(&obj.bytes[at..(at+CHUNK).min(obj.bytes.len())])}),
            );
        }
        "put" => return put(app, &row, q).await,
        _ => return Err(invalid()),
    }
    if !batch.put_if(&next, Some(&row)).commit().await? {
        return Err(changed());
    }
    super::live::changed();
    refs(&next, app)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn boundaries() {
        assert!(name("tickets"));
        assert!(!name("../git"));
        for bad in ["..", "a/.git", "a//b", "a.lock", "HEAD", "main~2", "a/b/"] {
            assert!(!branch(bad))
        }
        let row = Repository {
            name: "tickets".into(),
            refs: "{}".into(),
            grants: r#"{"pside":"write","docs":"read"}"#.into(),
            serial: 0,
            size: 0,
        };
        assert!(access(&row, "pside", true).unwrap());
        assert!(!access(&row, "docs", true).unwrap());
        assert!(access(&row, "docs", false).unwrap());
        assert!(!access(&row, "unknown", false).unwrap());
    }
    #[test]
    fn creation_is_opt_in_and_namespaces_cannot_be_forged() {
        let mut policy = Permissions::default();
        let allow = json!({"app":"pside","allow":true});
        assert!(policy.new_repository("pside", "demo").is_err());
        assert!(policy.manage("pside", "allowCreate", &allow).is_err());
        assert!(policy.manage("pside", "permissions", &json!({})).is_err());
        assert!(policy.manage("pside", "dismiss", &allow).is_err());
        assert!(policy
            .request(SERVICE, &json!({"access":"create"}))
            .is_err());
        policy
            .request("pside", &json!({"access":"create"}))
            .unwrap();
        assert_eq!(
            policy.manage(SERVICE, "allowCreate", &allow).unwrap(),
            json!({"creators":["pside"],"requests":[]})
        );
        let mut owned = policy.new_repository("pside", "demo").unwrap();
        let plain = policy.new_repository(SERVICE, "demo").unwrap();
        assert_eq!(owned.name, "pside/demo");
        assert_eq!(plain.name, "demo");
        assert!(access(&owned, "pside", true).unwrap());
        assert!(!access(&owned, "other", false).unwrap());
        assert!(!access(&plain, "pside", false).unwrap());
        assert!(access(&owned, SERVICE, true).unwrap());
        assert_eq!(
            refs(&owned, SERVICE).unwrap()["grants"],
            json!({"pside":"write"})
        );
        assert!(refs(&owned, "pside").unwrap().get("grants").is_none());
        assert!(policy.new_repository("other", "demo").is_err());
        for app in ["pside", SERVICE] {
            for forged in ["pside/demo", "other/demo", "../demo", "a/b/c", r"a\b"] {
                assert!(policy.new_repository(app, forged).is_err());
            }
        }
        policy
            .manage(
                SERVICE,
                "allowCreate",
                &json!({"app":"pside","allow":false}),
            )
            .unwrap();
        assert!(policy.new_repository("pside", "another").is_err());
        assert!(access(&owned, "pside", true).unwrap());
        owned.grants = "{}".into();
        policy.manage(SERVICE, "allowCreate", &allow).unwrap();
        assert!(!access(&owned, "pside", false).unwrap());
    }

    #[test]
    fn qualified_repositories_require_canonical_app_and_project() {
        assert!(repository_name("ticket-editor/a.B_c"));
        assert!(repository_name("my-project"));
        for bad in [
            "",
            "git/demo",
            "host/demo",
            "123/demo",
            "a--x/name",
            "App/name",
            "app./name",
            "app/.git",
            "app/name.",
            "app/name.lock",
            "/demo",
            "app/",
            "app/view/demo",
            "app+1/name",
            "app/../name",
            r"app/a\name",
            "a/other/name",
        ] {
            assert!(!repository_name(bad), "{bad}");
        }
    }

    #[test]
    fn requests_use_the_authenticated_caller_and_confer_no_rights() {
        let mut p = Permissions::default();
        let ack = p
            .request(
                "pside",
                &json!({"access":"write","name":"other/private","app":"other"}),
            )
            .unwrap();
        assert_eq!(ack, json!({"pending":true}));
        assert_eq!(
            p.view(),
            json!({"creators":[],"requests":[{"app":"pside","name":"other/private","access":"write"}]})
        );
        assert!(!p.resolve_grant("pside", "other/private", "read"));
        assert!(!p.resolve_grant("pside", "unrelated", "write"));
        assert!(p.resolve_grant("pside", "other/private", "write"));
        p.request("pside", &json!({"access":"read","name":"absent"}))
            .unwrap();
        p.request("pside", &json!({"access":"create"})).unwrap();
        assert_eq!(
            p.view()["requests"],
            json!([{"app":"pside","name":"","access":"create"}])
        );
        assert!(p.new_repository("pside", "absent").is_err());
        assert!(p.request("pside", &json!({"access":"grant"})).is_err());
        assert!(p
            .request("pside", &json!({"access":"create","name":"other/x"}))
            .is_err());
        p.manage(SERVICE, "dismiss", &json!({"app":"pside"}))
            .unwrap();
        assert!(p.requests.is_empty());
    }

    #[test]
    fn a_full_inbox_can_still_replace_or_dismiss_a_request() {
        let mut p = Permissions::default();
        let ask = json!({"access":"read"});
        for i in 0..MAX_REQUESTS {
            p.request(&format!("app{i}"), &ask).unwrap();
        }
        assert!(p.request("another", &ask).is_err());
        p.request("app0", &json!({"access":"write"})).unwrap();
        assert_eq!(p.requests.len(), MAX_REQUESTS);
        p.manage(SERVICE, "dismiss", &json!({"app":"app0"}))
            .unwrap();
        p.request("another", &ask).unwrap();
        assert_eq!(p.requests.len(), MAX_REQUESTS);
    }

    #[test]
    fn git_links() {
        assert_eq!(
            object_id("tree", b""),
            "4b825dc642cb6eb9a060e54bf8d69288fbee4904"
        );
        assert!(children("commit", b"tree wrong\n\nmessage").is_err());
        assert!(children("tree", b"100644 .git\0missing").is_err());
        let commit=b"tree 4b825dc642cb6eb9a060e54bf8d69288fbee4904\nauthor a\ncommitter a\ngpgsig x\n y\n\nm";
        assert_eq!(children("commit", commit).unwrap().len(), 1);
    }
}

/// Read the actual stored commit objects and include both parents of merges.
pub async fn history(name: &str) -> Result<Vec<String>> {
    let repo = authorize(SERVICE, name, false).await?;
    let refs = parsed(&repo.refs)?;
    let mut seen = std::collections::BTreeSet::new();
    let mut lines = vec![];
    for (branch, tip) in refs.as_object().ok_or_else(invalid)? {
        let id = tip.as_str().ok_or_else(invalid)?;
        lines.push(format!("{branch}  {id}"));
        let mut stack = vec![id.to_owned()];
        while let Some(oid) = stack.pop() {
            if !seen.insert(oid.clone()) {
                continue;
            }
            let row = object(name, &oid).await?.ok_or_else(invalid)?;
            let message = String::from_utf8_lossy(&row.bytes);
            let subject: String = message
                .split_once("\n\n")
                .and_then(|(_, msg)| msg.lines().next())
                .unwrap_or("")
                .chars()
                .filter(|c| !c.is_control())
                .take(160)
                .collect();
            lines.push(format!("  {}  {subject}", &oid[..12]));
            for (parent, kind) in children(&row.kind, &row.bytes)?.into_iter().rev() {
                if kind == "commit" {
                    stack.push(parent);
                }
            }
        }
    }
    Ok(lines)
}
