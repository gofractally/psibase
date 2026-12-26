//! Exchange one branch with the locally installed Git app. The app never
//! chooses a command, revision expression, path, working tree or remote.
use crate::{driver::Driver, reflect::Plugin};
use anyhow::{bail, ensure, Context, Result};
use base64::{engine::general_purpose::STANDARD, Engine};
use ring::digest::{Context as Hash, SHA1_FOR_LEGACY_USE_ONLY};
use serde_json::{json, Value};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    io::{BufRead, BufReader, Read, Write},
    process::{Child, ChildStdout, Command, Stdio},
};

const LIMIT: usize = 8 * 1024 * 1024;
const CHUNK: usize = 192 * 1024;
const ZERO: &str = "0000000000000000000000000000000000000000";

// Only local Git plumbing. No checkout, filters, hooks, replacement objects
// or on-demand downloads from a partial clone.
fn git() -> Command {
    let mut c = Command::new("git");
    c.args([
        "--no-replace-objects",
        "-c",
        "core.hooksPath=/dev/null",
        "-c",
        "core.fsmonitor=false",
        "-c",
        "protocol.allow=never",
    ])
    .env("GIT_NO_LAZY_FETCH", "1")
    .env("GIT_ALLOW_PROTOCOL", "")
    .env("GIT_TERMINAL_PROMPT", "0")
    .stdin(Stdio::null());
    c
}

fn query(args: &[&str]) -> Result<String> {
    let out = git().args(args).output().context("Could not run Git")?;
    ensure!(
        out.status.success(),
        "git {} failed: {}",
        args[0],
        String::from_utf8_lossy(&out.stderr).trim()
    );
    Ok(String::from_utf8(out.stdout)?
        .trim_end_matches('\n')
        .to_owned())
}

fn oid(id: &str) -> Result<&str> {
    ensure!(
        id.len() == 40
            && id != ZERO
            && id
                .bytes()
                .all(|b| b.is_ascii_digit() || matches!(b, b'a'..=b'f')),
        "Expected a full Git SHA-1 object ID."
    );
    Ok(id)
}

fn names(name: &str, branch: &str) -> Result<()> {
    ensure!(
        name.split('/').count() <= 2
            && name.split('/').all(|part| {
                !part.is_empty()
                    && part.len() <= 96
                    && part.as_bytes()[0].is_ascii_alphanumeric()
                    && part
                        .bytes()
                        .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
                    && !part.contains("..")
                    && !part.ends_with('.')
                    && !part.ends_with(".lock")
            }),
        "Invalid repository name."
    );
    ensure!(
        !branch.is_empty()
            && branch.len() <= 200
            && branch != "HEAD"
            && !branch.starts_with('-')
            && branch.split('/').all(|part| !part.ends_with('.'))
            && !branch.chars().any(char::is_control)
            && git()
                .args(["check-ref-format", &format!("refs/heads/{branch}")])
                .status()?
                .success(),
        "Expected a branch name, not a revision expression."
    );
    Ok(())
}

// One persistent process for reading unmodified loose or packed objects.
struct Reader(Child, BufReader<ChildStdout>);
impl Reader {
    fn open() -> Result<Self> {
        let mut child = git()
            .args(["cat-file", "--batch"])
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .spawn()?;
        let output = child.stdout.take().unwrap();
        Ok(Self(child, BufReader::new(output)))
    }
    fn read(&mut self, id: &str, kind: &str) -> Result<Option<Vec<u8>>> {
        writeln!(self.0.stdin.as_mut().unwrap(), "{}", oid(id)?)?;
        let mut line = String::new();
        self.1.read_line(&mut line)?;
        if line == format!("{id} missing\n") {
            return Ok(None);
        }
        let size: usize = line
            .trim_end()
            .strip_prefix(&format!("{id} {kind} "))
            .context("Git object type mismatch")?
            .parse()?;
        ensure!(size <= LIMIT, "Git app objects are limited to 8 MiB each.");
        let mut data = vec![0; size + 1];
        self.1.read_exact(&mut data)?;
        ensure!(data.pop() == Some(b'\n'), "Incomplete Git object.");
        Ok(Some(data))
    }
}
impl Drop for Reader {
    fn drop(&mut self) {
        drop(self.0.stdin.take());
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

fn verify(id: &str, kind: &str, data: &[u8]) -> Result<()> {
    // Standard Git object identity. The bytes include signatures and all
    // original headers; no normalization or re-serialization is permitted.
    let mut hash = Hash::new(&SHA1_FOR_LEGACY_USE_ONLY);
    hash.update(format!("{kind} {}\0", data.len()).as_bytes());
    hash.update(data);
    ensure!(
        hex(hash.finish().as_ref()) == id,
        "Git object {id} failed verification."
    );
    Ok(())
}

// Follow only Git's own tree and parent edges, never IDs suggested by the
// app or found in commit messages. Match the Git app's supported tree modes.
fn children(kind: &str, mut data: &[u8]) -> Result<Vec<(String, &'static str)>> {
    let mut out = Vec::new();
    match kind {
        "commit" => {
            let mut lines = data.split(|b| *b == b'\n');
            let tree = lines
                .next()
                .and_then(|line| line.strip_prefix(b"tree "))
                .context("Missing Git tree")?;
            out.push((oid(std::str::from_utf8(tree)?)?.into(), "tree"));
            for line in lines {
                let Some(id) = line.strip_prefix(b"parent ") else {
                    break;
                };
                out.push((oid(std::str::from_utf8(id)?)?.into(), "commit"));
            }
        }
        "tree" => {
            while !data.is_empty() {
                let end = data
                    .iter()
                    .position(|b| *b == 0)
                    .context("Invalid Git tree")?;
                let (entry, tail) = data.split_at(end);
                let sep = entry
                    .iter()
                    .position(|b| *b == b' ')
                    .context("Invalid Git mode")?;
                let name = &entry[sep + 1..];
                ensure!(
                    !name.is_empty()
                        && name != b"."
                        && name != b".."
                        && !name.eq_ignore_ascii_case(b".git")
                        && !name.contains(&b'/')
                        && !name.contains(&b'\\')
                        && tail.len() >= 21,
                    "Invalid Git tree entry."
                );
                let ty = match &entry[..sep] {
                    b"40000" => "tree",
                    b"100644" | b"100755" => "blob",
                    _ => bail!("The Git app supports ordinary files and directories only."),
                };
                out.push((hex(&tail[1..21]), ty));
                data = &tail[21..];
            }
        }
        "blob" => {}
        _ => bail!("Unsupported Git object type."),
    }
    Ok(out)
}

fn store(id: &str, kind: &str, data: &[u8]) -> Result<()> {
    let mut child = git()
        .args(["hash-object", "--no-filters", "-t", kind, "-w", "--stdin"])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()?;
    let wrote = child.stdin.take().unwrap().write_all(data);
    let output = child.wait_with_output()?;
    wrote?;
    ensure!(
        output.status.success() && output.stdout == format!("{id}\n").as_bytes(),
        "Git rejected object {id}."
    );
    Ok(())
}

// Construct a direct parent path for the app to check independently. No
// branch can be rewound, even if it advanced concurrently in another app.
fn proof(head: &str, old: Option<&str>) -> Result<Vec<String>> {
    let Some(old) = old.filter(|v| *v != head) else {
        return Ok(vec![]);
    };
    let range = format!("{}..{}", oid(old)?, oid(head)?);
    let rows = query(&["rev-list", "--parents", "--ancestry-path", &range])
        .context("Fetch the Git app branch and merge it before saving.")?;
    let mut via = HashMap::new();
    for row in rows.lines() {
        let mut cols = row.split_ascii_whitespace();
        let id = oid(cols.next().context("Missing Git commit")?)?;
        via.insert(id, cols.collect::<Vec<_>>());
    }
    let mut path = Vec::new();
    let mut cursor = head;
    while cursor != old {
        cursor = via
            .get(cursor)
            .and_then(|parents| {
                parents
                    .iter()
                    .copied()
                    .find(|p| *p == old || via.contains_key(p))
            })
            .context("Branch has diverged. Fetch and merge or use a new branch.")?;
        path.push(oid(cursor)?.to_owned());
        ensure!(path.len() <= via.len(), "Invalid Git ancestry.");
    }
    Ok(path)
}

struct App<'a> {
    driver: &'a mut Driver,
    plugin: Plugin,
    name: &'a str,
}
impl App<'_> {
    async fn call(&mut self, mut request: Value) -> Result<Value> {
        request["name"] = json!(self.name);
        let raw = self
            .plugin
            .call(
                self.driver,
                "repository",
                &json!({"request":request.to_string()}).to_string(),
                &mut VecDeque::new(),
            )
            .await?;
        Ok(serde_json::from_str(&serde_json::from_str::<String>(
            &raw,
        )?)?)
    }
    async fn get(&mut self, id: &str, kind: &str) -> Result<Vec<u8>> {
        let mut data = Vec::new();
        let mut size = None;
        loop {
            let row = self
                .call(json!({"op":"get","oid":id,"offset":data.len()}))
                .await?;
            let total = row["size"].as_u64().context("Missing object size")?;
            ensure!(
                total <= LIMIT as u64 && row["kind"] == kind && *size.get_or_insert(total) == total,
                "Inconsistent Git object metadata."
            );
            let text = row["data"].as_str().context("Missing object data")?;
            ensure!(text.len() <= CHUNK * 4 / 3, "Excessive Git chunk.");
            let part = STANDARD.decode(text)?;
            ensure!(
                data.len() + part.len() <= total as usize && (!part.is_empty() || total == 0),
                "Inconsistent Git chunk."
            );
            data.extend_from_slice(&part);
            if data.len() == total as usize {
                return Ok(data);
            }
        }
    }
    async fn put(&mut self, id: &str, kind: &str, data: &[u8]) -> Result<()> {
        for offset in (0..data.len().max(1)).step_by(CHUNK) {
            let end = data.len().min(offset + CHUNK);
            let last = end == data.len();
            let ack = self
                .call(json!({"op":"put","oid":id,"kind":kind,"offset":offset,
                "last":last,"data":STANDARD.encode(&data[offset..end])}))
                .await?;
            ensure!(
                if last {
                    ack["oid"] == id
                } else {
                    ack["offset"] == end
                },
                "Git app did not confirm the object."
            );
        }
        Ok(())
    }

    async fn transfer(&mut self, head: &str, saving: bool) -> Result<usize> {
        let mut local = Reader::open()?;
        let mut stack = vec![(head.to_owned(), "commit", false)];
        let mut done = HashSet::new();
        let mut count = 0;
        while let Some((id, kind, ready)) = stack.pop() {
            if done.contains(&(id.clone(), kind)) {
                continue;
            }
            oid(&id)?;
            if saving && !ready && self.call(json!({"op":"has","oid":id})).await? == true {
                done.insert((id, kind));
                continue;
            }
            let known = local.read(&id, kind)?;
            let missing = known.is_none();
            let bytes = match known {
                Some(data) => data,
                None if saving => {
                    bail!("Missing local Git object {id}. A complete local branch is required.")
                }
                None => self.get(&id, kind).await?,
            };
            verify(&id, kind, &bytes)?;
            if !ready {
                let edges = children(kind, &bytes)?;
                if saving && !edges.is_empty() {
                    // On the second pass re-read from disk rather than keeping
                    // all historical commits and trees resident in memory.
                    stack.push((id, kind, true));
                    stack.extend(edges.into_iter().map(|(id, k)| (id, k, false)));
                    continue;
                }
                stack.extend(edges.into_iter().map(|(id, k)| (id, k, false)));
            }
            if saving {
                self.put(&id, kind, &bytes).await?;
            } else if missing {
                store(&id, kind, &bytes)?;
            }
            if saving || missing {
                count += 1
            }
            done.insert((id, kind));
        }
        Ok(count)
    }
}

pub async fn run(driver: &mut Driver, verb: &str, args: &[String]) -> Result<()> {
    let [name, rest @ ..] = args else {
        bail!("Usage: clpsi git {verb} NAME [BRANCH]")
    };
    ensure!(
        rest.len() <= 1 && matches!(verb, "fetch" | "save"),
        "Usage: clpsi git {verb} NAME [BRANCH]"
    );
    ensure!(
        query(&["rev-parse", "--show-object-format"])? == "sha1",
        "Use a local SHA-1 Git repository."
    );
    let branch = match rest.first() {
        Some(b) => b.clone(),
        None => query(&["symbolic-ref", "--quiet", "HEAD"])?
            .strip_prefix("refs/heads/")
            .context("Specify a branch name.")?
            .to_owned(),
    };
    names(name, &branch)?;
    let plugin = Plugin::start(driver, "git")?;
    let mut app = App {
        plugin,
        driver,
        name,
    };
    let state = app
        .call(json!({"op":"refs"}))
        .await
        .context("Open or create this repository in Git first.")?;
    let refs = state["refs"].as_object().context("Invalid Git refs")?;
    let remote = refs
        .get(&branch)
        .map(|v| oid(v.as_str().context("Invalid Git ref")?))
        .transpose()?;
    if verb == "save" {
        ensure!(state["write"] == true, "Git write access is required.");
        let target = format!("refs/heads/{branch}");
        let head = query(&["show-ref", "--verify", "--hash", &target])?;
        let path = proof(oid(&head)?, remote)?;
        let n = app.transfer(&head, true).await?;
        let ack = app
            .call(json!({"op":"advance","branch":branch,"expected":remote,"oid":head,"path":path}))
            .await?;
        ensure!(
            ack["refs"][&branch] == head,
            "Git did not confirm the branch."
        );
        println!("Saved {name}/{branch} at {head} ({n} new objects).");
    } else {
        let head = remote.context("No such branch in the Git app.")?;
        let tracking = format!("refs/remotes/psibase/{}/{branch}", name.replace('/', "%2F"));
        ensure!(
            !git()
                .args(["symbolic-ref", "--quiet", &tracking])
                .status()?
                .success(),
            "Refusing to update a symbolic tracking ref."
        );
        let prior = git()
            .args(["rev-parse", "--verify", "--quiet", &tracking])
            .output()?;
        let old = match prior.status.code() {
            Some(0) => oid(std::str::from_utf8(&prior.stdout)?.trim())?,
            Some(1) => ZERO,
            _ => bail!("Cannot read the local tracking ref."),
        };
        let n = app.transfer(head, false).await?;
        if old != ZERO {
            ensure!(
                git()
                    .args(["merge-base", "--is-ancestor", old, head])
                    .status()?
                    .success(),
                "The local tracking branch has diverged. No ref was updated."
            );
        }
        query(&["update-ref", "--no-deref", &tracking, head, old])?;
        println!("Fetched {tracking} at {head} ({n} new objects). Working tree unchanged.");
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_revision_expressions_and_non_atomic_ref_names() {
        assert!(names("demo", "work/one").is_ok());
        for branch in [
            "-h",
            "../main",
            ".git/x",
            "HEAD",
            "topic.lock",
            "main~1",
            "a\nb",
            "a@{1}",
        ] {
            assert!(names("demo", branch).is_err(), "{branch:?}");
        }
        assert!(names("pside/name", "test").is_ok());
        for name in [
            "",
            "other/name/deeper",
            "other/",
            "other/..",
            "other%2Fname",
            "../main",
            "-remote",
            "repo.lock",
        ] {
            assert!(names(name, "main").is_err());
        }
        for bad in [
            ZERO,
            "HEAD",
            "main^2",
            "0123456789abcdef0123456789abcdef0123456Z",
        ] {
            assert!(oid(bad).is_err());
        }
    }

    #[test]
    fn object_checks_bind_type_and_raw_bytes() {
        let empty = "e69de29bb2d1d6434b8b29ae775ad8c2e48c5391";
        assert!(verify(empty, "blob", b"").is_ok());
        assert!(verify(empty, "blob", b"\n").is_err());
        assert!(verify(empty, "tree", b"").is_err());
    }

    #[test]
    fn walk_only_real_commit_edges_and_ordinary_files() {
        let tree = "1".repeat(40);
        let left = "2".repeat(40);
        let right = "3".repeat(40);
        let ignored = "4".repeat(40);
        let commit = format!("tree {tree}\nparent {left}\nparent {right}\nauthor A\ncommitter A\n\nparent {ignored}\n");
        assert_eq!(
            children("commit", commit.as_bytes()).unwrap(),
            vec![(tree, "tree"), (left, "commit"), (right, "commit")]
        );
        let row = |header: &[u8]| [header, &[0], &[17; 20]].concat();
        assert_eq!(
            children("tree", &row(b"100755 build")).unwrap(),
            vec![("11".repeat(20), "blob")]
        );
        for header in [
            "100644 .GIT",
            "40000 ..",
            "100644 path/file",
            "120000 link",
            "160000 sub",
        ] {
            assert!(children("tree", &row(header.as_bytes())).is_err());
        }
        assert!(children("tree", b"100644 main\0").is_err());
    }
}
