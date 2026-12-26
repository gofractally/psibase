// Only the GitHub data API for the selected repository. The view supplies
// neither an origin nor a credential name, headers or arbitrary route policy.
// Supervisor enforces this same policy on every use of the saved grant.
use psibase_client_plugin::{kind, Error, Result};
use serde_json::{json, Value};
use std::fmt::Write;

fn invalid() -> Error {
    Error::of(kind::REFUSED, "Invalid GitHub credential operation.")
}

fn repository(repo: &str) -> Result<String> {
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

fn policy(repo: &str, write: bool) -> Value {
    let base = format!("/repos/{repo}");
    let mut routes = vec![json!({"method":"GET","path":base})];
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
        "label": if write { "GitHub repository · fetch and push" } else { "GitHub repository · fetch only" },
        "origin":"https://api.github.com", "auth":"bearer", "delegated":false, "routes":routes
    })
}

pub(super) fn operation(request: String) -> Result<String> {
    let mut input: Value = serde_json::from_str(&request).map_err(|_| invalid())?;
    let repo = repository(input["repo"].as_str().ok_or_else(invalid)?)?;
    let digest = ipfs_core::sha256(format!("pside/github-http/v1\n{repo}").as_bytes());
    let mut name = String::from("github-");
    for byte in &digest[..28] {
        write!(name, "{byte:02x}").unwrap();
    }
    let action = input["action"].as_str().ok_or_else(invalid)?.to_owned();
    let mut out = json!({"action":action,"name":name});
    match action.as_str() {
        "setup" => {
            out["ticket"] = input["ticket"].take();
            out["policy"] = policy(&repo, input["write"].as_bool().ok_or_else(invalid)?);
        }
        "status" => {
            if !input["ticket"].is_null() {
                out["ticket"] = input["ticket"].take();
            }
        }
        "forget" => {}
        "cancel" => out["job"] = input["job"].take(),
        "request" => {
            let suffix = input["path"].as_str().ok_or_else(invalid)?;
            if !suffix.is_empty() && !suffix.starts_with('/') {
                return Err(invalid());
            }
            out["path"] = Value::String(format!("/repos/{repo}{suffix}"));
            out["headers"] = json!({
                "accept":"application/vnd.github+json",
                "x-github-api-version":"2026-03-10"
            });
            match input["method"].as_str() {
                Some("GET") => {}
                Some("POST" | "PATCH") if input["body"].is_string() => {
                    out["body"] = input["body"].take();
                    out["headers"]["content-type"] = json!("application/json");
                }
                _ => return Err(invalid()),
            }
            for field in ["method", "job", "version"] {
                out[field] = input[field].take();
            }
        }
        _ => return Err(invalid()),
    }
    Ok(out.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request(input: Value) -> Value {
        serde_json::from_str(&operation(input.to_string()).unwrap()).unwrap()
    }

    #[test]
    fn credentials_are_repository_bound_and_read_only_by_default() {
        let read = request(
            json!({"action":"setup","repo":"Team/Tools","write":false,"name":"wrong","policy":{}}),
        );
        let write = request(json!({"action":"setup","repo":"team/tools","write":true}));
        let other = request(json!({"action":"status","repo":"team/tools-extra"}));
        assert_eq!(read["name"], write["name"]);
        assert_ne!(read["name"], other["name"]);
        assert_eq!(read["policy"]["origin"], "https://api.github.com");
        assert_eq!(read["policy"]["delegated"], false);
        assert!(read["policy"]["routes"]
            .as_array()
            .unwrap()
            .iter()
            .all(|r| r["method"] == "GET"));
        let routes = write["policy"]["routes"].as_array().unwrap();
        assert!(routes
            .iter()
            .any(|r| r["method"] == "PATCH" && r["path"] == "/repos/team/tools/git/refs/heads"));
        assert!(routes
            .iter()
            .all(|r| r["path"].as_str().unwrap().starts_with("/repos/team/tools")));
    }

    #[test]
    fn reject_malformed_names_and_ignore_supplied_headers() {
        for repo in [
            "../x",
            "foo/..",
            "foo/x/y",
            "foo/?",
            "a/b#x",
            "a/%2f",
            "a/github_pat_example",
        ] {
            assert!(operation(json!({"action":"status","repo":repo}).to_string()).is_err());
        }
        let msg = request(
            json!({"action":"request","repo":"Team/Demo","method":"GET","path":"/branches","headers":{"authorization":"untrusted"}}),
        );
        assert_eq!(msg["path"], "/repos/team/demo/branches");
        assert!(msg["headers"].get("authorization").is_none());
        assert!(operation(json!({"action":"request","repo":"team/demo","method":"GET","path":"https://other.test/"}).to_string()).is_err());
    }
}
