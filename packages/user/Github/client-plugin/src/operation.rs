// GitHub data API for a concrete repository, or account discovery. The view supplies
// neither an origin nor a credential name, headers or arbitrary route policy.
// Supervisor enforces this same policy on every use of the saved grant.
use psibase_client_plugin::{kind, Error, Result};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::fmt::Write;

fn invalid() -> Error {
    Error::of(kind::REFUSED, "Invalid GitHub credential operation.")
}

pub(super) fn repository(repo: &str) -> Result<String> {
    let (owner, name) = repo.split_once('/').ok_or_else(invalid)?;
    if !(1..=39).contains(&owner.len())
        || owner.starts_with('-')
        || owner.ends_with('-')
        || !owner
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-')
        || !(1..=100).contains(&name.len())
        || matches!(name, "." | "..")
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
        || repo.to_ascii_lowercase().contains("github_pat_")
    {
        return Err(invalid());
    }
    Ok(repo.to_ascii_lowercase())
}

// The account-wide selector is never interpolated into a URL. Only the
// installed policy contains placeholders. Every object request is concrete.
pub(super) const ALL: &str = "*";
pub(super) fn scope(input: &str) -> Result<String> {
    if input == ALL {
        Ok(ALL.into())
    } else {
        repository(input)
    }
}
pub(super) fn policy(repo: &str, write: bool) -> Value {
    let mut routes = Vec::new();
    let (label, base) = if repo == ALL {
        routes.push(json!({"method":"GET","path":"/user/repos"}));
        ("All accessible repositories", "/repos/:owner/:repo".into())
    } else {
        (repo, format!("/repos/{repo}"))
    };
    routes.push(json!({"method":"GET","path":base}));
    for suffix in [
        "branches",
        "commits",
        "compare",
        "git/ref/heads",
        "git/commits",
        "git/trees",
        "git/blobs",
    ] {
        routes.push(json!({"method":"GET","path":format!("{base}/{suffix}"),"prefix":true}));
    }
    if write {
        for suffix in ["git/commits", "git/trees", "git/blobs", "git/refs"] {
            routes.push(json!({"method":"POST","path":format!("{base}/{suffix}")}));
        }
        routes
            .push(json!({"method":"PATCH","path":format!("{base}/git/refs/heads"),"prefix":true}));
    }
    json!({
        "label": format!("{} · {}", label, if write { "fetch + push" } else { "fetch" }),
        "origin":"https://api.github.com", "auth":"bearer", "delegated":true, "routes":routes
    })
}

pub(super) fn slot(repo: &str) -> String {
    if repo == ALL {
        return "github-account".into();
    }
    let digest = ipfs_core::sha256(format!("github/repo/v1\n{repo}").as_bytes());
    let mut name = String::from("github-");
    for byte in &digest[..28] {
        write!(name, "{byte:02x}").unwrap();
    }
    name
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Entry {
    path: String,
    #[serde(rename = "type")]
    kind: String,
    mode: String,
    sha: Option<String>,
}

#[derive(Deserialize, Serialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    name: String,
    email: String,
    date: String,
}

// Construct the entire URI and body here. Never forward a caller-provided
// path, verb, arbitrary GitHub request field or override for 'force'.
#[derive(Deserialize)]
#[serde(tag = "op", rename_all = "camelCase", deny_unknown_fields)]
enum Operation {
    Repositories {
        page: u32,
    },
    Repository {},
    Branches {
        page: u32,
    },
    Branch {
        branch: String,
    },
    Ref {
        branch: String,
    },
    History {
        sha: String,
        page: u32,
    },
    Compare {
        base: String,
        head: String,
    },
    Commit {
        sha: String,
    },
    Tree {
        sha: String,
        recursive: bool,
    },
    Blob {
        sha: String,
    },
    PutBlob {
        content: String,
    },
    PutTree {
        base_tree: Option<String>,
        tree: Vec<Entry>,
    },
    PutCommit {
        tree: String,
        parents: Vec<String>,
        message: String,
        author: Option<Identity>,
        committer: Option<Identity>,
        signature: Option<String>,
    },
    CreateBranch {
        branch: String,
        sha: String,
    },
    AdvanceBranch {
        branch: String,
        sha: String,
    },
}

fn ensure(ok: bool) -> Result<()> {
    if ok {
        Ok(())
    } else {
        Err(invalid())
    }
}
fn oid(s: &str) -> Result<&str> {
    ensure(
        s.len() == 40
            && s.bytes()
                .all(|b| b.is_ascii_hexdigit() && !b.is_ascii_uppercase()),
    )?;
    Ok(s)
}

fn branch_name(s: &str, segment: bool) -> Result<String> {
    ensure(
        !s.is_empty()
            && s.len() <= 1024
            && !s.contains("..")
            && !s.contains("@{")
            && !s.ends_with('.')
            && !s.to_ascii_lowercase().contains("github_pat_")
            && s.split('/')
                .all(|p| !p.is_empty() && !p.starts_with('.') && !p.ends_with(".lock"))
            && !s.chars().any(|c| {
                c.is_control()
                    || "~^:?*[\\ #% ;".contains(c)
                    || matches!(c,'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
            }),
    )?;
    let mut encoded = String::new();
    for b in s.bytes() {
        if b.is_ascii_alphanumeric() || b"-._'!()".contains(&b) || (!segment && b == b'/') {
            encoded.push(b as char);
        } else {
            write!(encoded, "%{b:02X}").unwrap();
        }
    }
    Ok(encoded)
}

fn page(n: u32) -> Result<u32> {
    ensure(n > 0)?;
    Ok(n)
}

pub(super) fn request(repo: &str, write: bool, operation: &str) -> Result<Value> {
    ensure(operation.len() <= 12 * 1024 * 1024)?;
    let op: Operation = serde_json::from_str(operation).map_err(|_| invalid())?;
    use Operation::*;
    let base = if repo == ALL {
        ensure(matches!(op, Repositories { .. }))?;
        String::from("/user/repos")
    } else {
        ensure(!matches!(op, Repositories { .. }))?;
        format!("/repos/{}", repository(repo)?)
    };
    let get = |p: String| ("GET", p, None);
    let post = |p: &str, v: Value| ("POST", p.to_owned(), Some(v));
    let (method, suffix, body) = match op {
        Repositories { page: n } => get(format!(
            "?per_page=100&page={}&sort=full_name&direction=asc",
            page(n)?
        )),
        Repository {} => get(String::new()),
        Branches { page: n } => get(format!("/branches?per_page=100&page={}", page(n)?)),
        Branch { branch } => get(format!("/branches/{}", branch_name(&branch, true)?)),
        Ref { branch } => get(format!("/git/ref/heads/{}", branch_name(&branch, false)?)),
        History { sha, page: n } => get(format!(
            "/commits?sha={}&per_page=30&page={}",
            oid(&sha)?,
            page(n)?
        )),
        Compare { base, head } => get(format!(
            "/compare/{}...{}?per_page=1",
            oid(&base)?,
            oid(&head)?
        )),
        Commit { sha } => get(format!("/git/commits/{}", oid(&sha)?)),
        Tree { sha, recursive } => get(format!(
            "/git/trees/{}{}",
            oid(&sha)?,
            if recursive { "?recursive=1" } else { "" }
        )),
        Blob { sha } => get(format!("/git/blobs/{}", oid(&sha)?)),
        _ if !write => return Err(invalid()),
        PutBlob { content } => {
            ensure(
                content.len() % 4 == 0
                    && content
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"+/=".contains(&b)),
            )?;
            post("/git/blobs", json!({"encoding":"base64","content":content}))
        }
        PutTree { base_tree, tree } => {
            ensure(tree.len() <= 12000)?;
            for e in &tree {
                ensure(
                    !e.path.is_empty()
                        && e.path.split('/').all(|p| {
                            !p.is_empty()
                                && !matches!(p, "." | "..")
                                && !p.eq_ignore_ascii_case(".git")
                        })
                        && !e.path.chars().any(|c| c.is_control() || c == '\\')
                        && matches!(
                            (e.kind.as_str(), e.mode.as_str()),
                            ("blob", "100644" | "100755") | ("tree", "040000")
                        ),
                )?;
                if let Some(id) = &e.sha {
                    oid(id)?;
                } else {
                    ensure(base_tree.is_some())?;
                }
            }
            let mut body = json!({"tree":tree});
            if let Some(base) = base_tree {
                body["base_tree"] = json!(oid(&base)?);
            }
            post("/git/trees", body)
        }
        PutCommit {
            tree,
            parents,
            message,
            author,
            committer,
            signature,
        } => {
            oid(&tree)?;
            for id in &parents {
                oid(id)?;
            }
            let mut body = json!({"tree":tree,"parents":parents,"message":message});
            if let Some(a) = author {
                body["author"] = json!(a);
            }
            if let Some(c) = committer {
                body["committer"] = json!(c);
            }
            if let Some(s) = signature {
                body["signature"] = json!(s);
            }
            post("/git/commits", body)
        }
        CreateBranch { branch, sha } => {
            branch_name(&branch, false)?;
            post(
                "/git/refs",
                json!({"ref":format!("refs/heads/{branch}"),"sha":oid(&sha)?}),
            )
        }
        AdvanceBranch { branch, sha } => (
            "PATCH",
            format!("/git/refs/heads/{}", branch_name(&branch, false)?),
            Some(json!({"sha":oid(&sha)?,"force":false})),
        ),
    };
    let mut req = json!({"action":"request","method":method,"path":format!("{base}{suffix}"),
       "headers":{"accept":"application/vnd.github+json","x-github-api-version":"2026-03-10"}});
    if let Some(body) = body {
        req["headers"]["content-type"] = json!("application/json");
        req["body"] = json!(body.to_string());
    }
    Ok(req)
}
