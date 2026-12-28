//! Owner-only terminal operations. The view supplies no paths on the host,
//! no programs to invoke and no authentication headers.
use super::*;
use base64::{engine::general_purpose::STANDARD, Engine};
use sha1::{Digest, Sha1};

pub(super) fn help() -> Progress {
    Progress::done(
        [
            "clpsi github connections",
            "clpsi github connect OWNER/REPO | all",
            "clpsi github whoami [--repo OWNER/REPO]",
            "clpsi github repos [--page N]",
            "clpsi github repo OWNER/REPO",
            "clpsi github branches OWNER/REPO [--page N]",
            "clpsi github read OWNER/REPO PATH [--branch NAME]",
            "clpsi github blob OWNER/REPO SHA",
            "clpsi github disconnect OWNER/REPO | all",
            "Use all for account-wide access. Connect requests read access only.",
            "Remote reads need Vault HTTP support. Enter your token only in Vault.",
        ]
        .map(String::from)
        .to_vec(),
    )
}

pub(super) fn connections(catalog: &Catalog) -> Progress {
    let mut lines = Vec::new();
    for c in &catalog.connections {
        let repo = if c.repo == ALL {
            "All accessible repositories"
        } else {
            &c.repo
        };
        let mode = if c.write {
            "fetch and push"
        } else {
            "fetch only"
        };
        lines.push(format!("{repo}  {mode}  {} app grants", c.grants.len()));
    }
    if lines.is_empty() {
        lines.push("No connections saved in this client.".into());
    }
    Progress::done(lines)
}

fn error(msg: &str) -> Error {
    Error::of(kind::REFUSED, msg)
}
fn vault(_: Error) -> Error {
    error("Check GitHub access and Vault HTTP support in this client. Open GitHub in Home to use browser credentials.")
}
fn decode(raw: &str) -> Result<Value> {
    serde_json::from_str(raw).map_err(|_| error("Invalid GitHub response."))
}
fn unsafe_char(c: char) -> bool {
    c.is_control()
        || matches!(c,'\u{061c}'|'\u{200e}'|'\u{200f}'|'\u{202a}'..='\u{202e}'|'\u{2066}'..='\u{2069}')
}
fn lines(text: String) -> Progress {
    // Commands print verbatim. Never send terminal escape sequences, CR or
    // bidi overrides from a remote blob, branch name or repository description.
    let text = text.replace(|ch| ch != '\n' && ch != '\t' && unsafe_char(ch), "�");
    Progress::done(vec![text])
}

// Optional command parameters are flags. An omitted flag would silently make
// a positional repository name into an unrelated file selection. Require a
// positive choice for every change to the account-wide credential.
fn connection_scope(repo: &str) -> Result<String> {
    if repo == "all" {
        Ok(ALL.to_string())
    } else {
        operation::repository(repo)
    }
}

pub(super) async fn connect(repo: String) -> Result<Progress> {
    owner()?;
    let repo = connection_scope(&repo)?;
    let answer = Github
        .connect(repo, false, String::new())
        .await
        .map_err(vault)?;
    if decode(&answer)?["ready"] != true {
        return Err(error("GitHub connection requires approval in Vault."));
    }
    Ok(lines("GitHub read access connected.".into()))
}
pub(super) async fn disconnect(repo: String) -> Result<Progress> {
    owner()?;
    let repo = connection_scope(&repo)?;
    Github.disconnect(repo).await.map_err(vault)?;
    Ok(lines("GitHub connection removed.".into()))
}
pub(super) async fn profile(repo: Option<String>) -> Result<Progress> {
    owner()?;
    let repo = scope(repo.as_deref().unwrap_or(ALL))?;
    let reply = decode(&Github.profile(repo).await.map_err(vault)?)?;
    if reply["state"] != "ready" || !reply["profile"]["login"].is_string() {
        return Err(error("Allow profile access for this connection in GitHub."));
    }
    Ok(lines(reply["profile"].to_string()))
}

fn body(raw: &str) -> Result<Value> {
    let reply = decode(raw)?;
    match reply["status"].as_u64() {
        Some(200) => decode(reply["body"].as_str().ok_or_else(refused)?),
        Some(401) => Err(error("GitHub declined this connection.")),
        Some(403 | 429) => Err(error("Check repository access and GitHub rate limits.")),
        Some(404) => Err(error("GitHub could not find the requested resource.")),
        _ => Err(error("GitHub read failed.")),
    }
}
async fn get(repo: &str, op: Value) -> Result<Value> {
    // Use the same GET-only operation parser and grant checks as the owner page.
    let request = op.to_string();
    operation::request(repo, false, &request)?;
    body(
        &Github
            .browse(repo.to_owned(), request)
            .await
            .map_err(vault)?,
    )
}
pub(super) async fn show(repo: &str, op: Value) -> Result<Progress> {
    owner()?;
    let repo = scope(repo)?;
    Ok(lines(get(&repo, op).await?.to_string()))
}

fn blob(value: &Value, expected: &str) -> Result<String> {
    check(value["encoding"] == "base64" && value["sha"] == expected)?;
    let raw = value["content"].as_str().ok_or_else(refused)?;
    check(raw.len() <= 2 * 1024 * 1024)?;
    let bytes = STANDARD
        .decode(raw.replace(['\r', '\n'], ""))
        .map_err(|_| refused())?;
    check(value["size"].as_u64() == Some(bytes.len() as u64) && bytes.len() <= 1024 * 1024)?;
    let mut digest = Sha1::new();
    digest.update(format!("blob {}\0", bytes.len()));
    digest.update(&bytes);
    if format!("{:x}", digest.finalize()) != expected {
        return Err(error("The GitHub blob does not match the Git tree entry."));
    }
    check(!bytes.contains(&0))?;
    String::from_utf8(bytes).map_err(|_| error("Choose a UTF-8 file."))
}
fn path_parts(path: &str) -> Result<Vec<&str>> {
    let parts = path.split('/').collect::<Vec<_>>();
    if path.len() > 1024
        || parts.len() > 12
        || parts.iter().any(|p| {
            matches!(*p, "" | "." | "..") || p.contains('\\') || p.chars().any(unsafe_char)
        })
    {
        return Err(error(
            "Choose a repository-relative file path up to 12 levels deep.",
        ));
    }
    Ok(parts)
}
fn next(tree: &Value, expected: &str, name: &str, leaf: bool) -> Result<String> {
    check(tree["sha"] == expected && tree["truncated"] == false)?;
    let row = tree["tree"]
        .as_array()
        .and_then(|e| e.iter().find(|item| item["path"] == name))
        .ok_or_else(|| error("File not found in this branch."))?;
    let regular =
        row["type"] == "blob" && matches!(row["mode"].as_str(), Some("100644" | "100755"));
    if !(if leaf { regular } else { row["type"] == "tree" }) {
        return Err(error("Choose a regular file inside the repository."));
    }
    Ok(row["sha"].as_str().ok_or_else(refused)?.into())
}

pub(super) async fn file(repo: String, path: String, branch: Option<String>) -> Result<Progress> {
    owner()?;
    let repo = operation::repository(&repo)?;
    let parts = path_parts(&path)?;
    let branch = match branch {
        Some(name) => name,
        None => get(&repo, json!({"op":"repository"})).await?["default_branch"]
            .as_str()
            .ok_or_else(refused)?
            .to_owned(),
    };
    let tip = get(&repo, json!({"op":"branch","branch":branch})).await?;
    let mut sha = tip["commit"]["commit"]["tree"]["sha"]
        .as_str()
        .ok_or_else(refused)?
        .to_owned();
    for (i, name) in parts.iter().enumerate() {
        let tree = get(&repo, json!({"op":"tree","sha":sha,"recursive":false})).await?;
        sha = next(&tree, &sha, name, i + 1 == parts.len())?;
    }
    let value = get(&repo, json!({"op":"blob","sha":sha})).await?;
    Ok(lines(blob(&value, &sha)?))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn account_scope_must_be_explicit_and_saved_versions_stay_private() {
        assert_eq!(connection_scope("all").unwrap(), ALL);
        assert_eq!(connection_scope("Team/Repo").unwrap(), "team/repo");
        for invalid in ["", "*", "all/", "https://github.com/team/repo"] {
            assert!(connection_scope(invalid).is_err());
        }
        let mut catalog = Catalog::default();
        let version = random().unwrap();
        catalog.bind("team/repo", &version, false).unwrap();
        let shown = connections(&catalog);
        assert_eq!(shown.lines, ["team/repo  fetch only  0 app grants"]);
        assert!(!shown.lines[0].contains(&version));
    }
    #[test]
    fn file_read_refuses_symlinks_and_truncation() {
        for p in ["", "/escape", "a/../b", "a//b", "a\\b", "a\u{202e}b"] {
            assert!(path_parts(p).is_err());
        }
        let mut tree = json!({"sha":"root","truncated":false,"tree":[{"type":"blob","mode":"100644","path":"file","sha":"id"}]});
        assert_eq!(next(&tree, "root", "file", true).unwrap(), "id");
        assert!(next(&tree, "other", "file", true).is_err());
        assert!(next(&tree, "root", "file", false).is_err());
        tree["truncated"] = json!(true);
        assert!(next(&tree, "root", "file", true).is_err());
        tree["truncated"] = json!(false);
        tree["tree"][0]["mode"] = json!("120000");
        assert!(next(&tree, "root", "file", true).is_err());
    }
    #[test]
    fn checks_blob_and_sanitizes_terminal_text() {
        let oid = "ce013625030ba8dba906f756967f9e9ca394464a";
        let mut row = json!({"encoding":"base64","content":"aGVsbG8K","size":6,"sha":oid});
        assert_eq!(blob(&row, oid).unwrap(), "hello\n");
        row["content"] = json!("bGVsbG8K");
        assert!(blob(&row, oid).is_err());
        assert_eq!(lines("x\x1b[2J\r\u{202e}y".into()).lines, ["x�[2J��y"]);
        let err = body(r#"{"status":403,"body":"sensitive"}"#).unwrap_err();
        assert!(!err.text().contains("sensitive"));
    }
}
