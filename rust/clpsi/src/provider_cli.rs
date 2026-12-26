//! Private, operator-initiated calls to the existing @ai, @pside and
//! @github plugins. Neither keys nor general-purpose HTTP enter this layer.
//! The plugins' published interfaces use String envelopes for their models
//! and operations. Reflect packs the method arguments using the installed
//! plugin's PSSZ schema, exactly as it does for the other terminal views.

use crate::{
    driver::{Driver, Unattended},
    reflect::Plugin,
    NodeOptions,
};
use anyhow::{bail, ensure, Context, Result};
use serde_json::{json, Value};
use std::{
    collections::VecDeque,
    io::{self, IsTerminal, Read},
    time::Duration,
};

const AI: &str = "ai";
const GITHUB: &str = "github";
const IDE: &str = "pside";
const PURPOSE: &str = "Answer one terminal prompt";
const MAX_PROMPT: usize = 64 * 1024;
const AI_HELP: &str = "\
clpsi ai connect PROVIDER MODEL [LOOPBACK_ORIGIN]
clpsi ai models
clpsi ai share MODEL
clpsi ai unshare MODEL
clpsi ai ask MODEL PROMPT [--approve-once]
clpsi ai disconnect PROVIDER

Choose openai, claude, gemini, grok or local. Only local takes a loopback
origin such as http://127.0.0.1:1234. Use PROVIDER/MODEL if names collide.
Sharing lets the PsiDE client plugin see a model. Each ask separately
authorizes one call, which can incur provider fees. Use - for a prompt
on stdin. --approve-once replaces the interactive one-call confirmation.";
const GITHUB_HELP: &str = "\
clpsi github connect [OWNER/REPO]
clpsi github whoami [OWNER/REPO]
clpsi github repos [PAGE]
clpsi github repo OWNER/REPO [--gh-once /absolute/path/to/gh]
clpsi github branches OWNER/REPO [PAGE]
clpsi github read OWNER/REPO PATH [BRANCH]
clpsi github blob OWNER/REPO SHA
clpsi github disconnect [OWNER/REPO]

All operations are read-only. Specify one repository when connecting
to limit access. Omit it for discovery across the token's repositories.
Create a fine-grained token at https://github.com/settings/personal-access-tokens/new
with Contents read access only to the repositories you need.
The explicit --gh-once option authorizes one repository metadata GET
using an existing GitHub CLI login. It cannot read files or list accounts.";
const TRUST: &str = "\
Sign in with clpsi login ACCOUNT. Place --light /trusted/network.json
before the app name, or use reviewed --wasm-pins FILE for local development.
Enter provider keys only at the Vault prompt. A locked or restarted Vault
requires a fresh connection.";

enum Command {
    Help,
    GithubConnect(String),
    MetadataOnce(String, std::path::PathBuf),
    GithubDisconnect(String),
    Profile(String),
    Browse(String, Value),
    File {
        repo: String,
        path: String,
        branch: Option<String>,
    },
    AiConnect(Value),
    AiDisconnect(String),
    Models,
    Share(String, bool),
    Ask {
        model: String,
        prompt: String,
        approved: bool,
    },
}

fn repo(value: Option<&str>) -> Result<String> {
    let Some(s) = value else {
        return Ok("*".to_owned());
    };
    let (owner, name) = s.split_once('/').context("Use OWNER/REPO.")?;
    ensure!(
        (1..=39).contains(&owner.len())
            && !owner.starts_with('-')
            && !owner.ends_with('-')
            && owner
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b == b'-')
            && (1..=100).contains(&name.len())
            && !matches!(name, "." | "..")
            && name
                .bytes()
                .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
            && !s.to_ascii_lowercase().contains("github_pat_"),
        "Use a GitHub OWNER/REPO name."
    );
    Ok(s.to_ascii_lowercase())
}

fn page(s: Option<&str>) -> Result<u32> {
    s.unwrap_or("1")
        .parse()
        .ok()
        .filter(|n| *n > 0)
        .context("Choose a positive page number.")
}

fn label(s: &str) -> Result<String> {
    ensure!(
        (1..=180).contains(&s.len())
            && !s.starts_with('-')
            && !s.chars().any(|c| c.is_whitespace() || unsafe_char(c)),
        "Choose a valid model ID."
    );
    Ok(s.to_owned())
}

fn provider(s: &str) -> Result<String> {
    ensure!(
        matches!(s, "openai" | "claude" | "gemini" | "grok" | "local"),
        "Choose a supported AI provider."
    );
    Ok(s.to_owned())
}

fn local_origin(s: &str) -> Result<&str> {
    let port = s
        .strip_prefix("http://127.0.0.1:")
        .or_else(|| s.strip_prefix("http://localhost:"));
    ensure!(
        port.is_some_and(|n| n.parse::<u16>().is_ok_and(|p| p > 0 && n == p.to_string())),
        "Supply an exact loopback origin including a port, such as http://127.0.0.1:1234."
    );
    Ok(s)
}

fn parse(app: &str, args: &[&str]) -> Result<Command> {
    use Command::*;
    Ok(match (app, args) {
        (_, [] | ["help" | "--help" | "-h"]) => Help,
        (GITHUB, ["connect"] | ["connect", _]) => GithubConnect(repo(args.get(1).copied())?),
        (GITHUB, ["disconnect"] | ["disconnect", _]) => GithubDisconnect(repo(args.get(1).copied())?),
        (GITHUB, ["whoami"] | ["whoami", _]) => Profile(repo(args.get(1).copied())?),
        (GITHUB, ["repos"] | ["repos", _]) => Browse("*".into(), json!({"op":"repositories","page":page(args.get(1).copied())?})),
        (GITHUB, ["repo", name, "--gh-once", executable]) => {
            let path = std::path::PathBuf::from(executable);
            ensure!(path.is_absolute() && path.file_name().is_some_and(|n|n=="gh"),
                "Choose an absolute path to the trusted gh executable.");
            MetadataOnce(repo(Some(name))?,path)
        }
        (GITHUB, ["repo", name]) => Browse(repo(Some(name))?, json!({"op":"repository"})),
        (GITHUB, ["branches", name] | ["branches", name, _]) => Browse(repo(Some(name))?, json!({"op":"branches","page":page(args.get(2).copied())?})),
        (GITHUB, ["read", name, path] | ["read", name, path, _]) => {
            ensure!(path.len() <= 1024 && path.split('/').count() <= 12 &&
                path.split('/').all(|part| !matches!(part, ""|"."|"..") && !part.contains('\\') && !part.chars().any(unsafe_char)),
                "Choose a repository-relative file path up to 12 levels deep.");
            File{repo:repo(Some(name))?,path:path.to_string(),branch:args.get(3).map(|s|s.to_string())}
        }
        (GITHUB, ["blob", name, sha]) => {
            ensure!(sha.len() == 40 && sha.bytes().all(|b| b.is_ascii_hexdigit()), "Give the full blob SHA.");
            Browse(repo(Some(name))?, json!({"op":"blob","sha":sha.to_ascii_lowercase()}))
        }
        (AI, ["connect", "local", model, origin]) => AiConnect(json!({"provider":"local","model":label(model)?,"origin":local_origin(origin)?})),
        (AI, ["connect", p, model]) if *p != "local" => AiConnect(json!({"provider":provider(p)?,"model":label(model)?})),
        (AI, ["disconnect", p]) => AiDisconnect(provider(p)?),
        (AI, ["models"]) => Models,
        (AI, ["share" | "unshare", model]) => Share(label(model)?, args[0] == "share"),
        (AI, ["ask", model, text] | ["ask", model, text, "--approve-once"]) => {
            ensure!(*text != "--approve-once", "Give one prompt or use - for stdin.");
            Ask { model: label(model)?, prompt: text.to_string(), approved: args.len()==4 }
        }
        _ => bail!("See clpsi {app} --help for supported arguments. Never give an API key on the command line."),
    })
}

fn unsafe_char(c: char) -> bool {
    c.is_control() || matches!(c, '\u{202a}'..='\u{202e}' | '\u{2066}'..='\u{2069}')
}

fn safe(s: &str) -> String {
    s.chars()
        .filter(|c| !unsafe_char(*c) || matches!(*c, '\n' | '\t'))
        .collect()
}

fn prompt(input: &str) -> Result<String> {
    let mut text = input.to_owned();
    if input == "-" {
        text.clear();
        io::stdin()
            .take(MAX_PROMPT as u64 + 1)
            .read_to_string(&mut text)?;
    }
    ensure!(
        !text.trim().is_empty() && text.len() <= MAX_PROMPT,
        "Give a nonempty prompt of up to 64 KiB."
    );
    Ok(text)
}

fn session(s: &crate::config::Session) -> Result<&str> {
    let missing = "Sign in with clpsi login ACCOUNT on the selected network first.";
    for part in [&s.user, &s.key, &s.token] {
        ensure!(part.as_deref().is_some_and(|v| !v.is_empty()), "{missing}");
    }
    s.chain
        .as_deref()
        .filter(|v| v.len() == 64 && v.bytes().all(|b| b.is_ascii_hexdigit()))
        .context(missing)
}

pub(crate) async fn dispatch(words: &[String], options: &NodeOptions) -> Result<bool> {
    let Some(app @ (AI | GITHUB)) = words.first().map(String::as_str) else {
        return Ok(false);
    };
    let cmd = parse(
        app,
        &words[1..].iter().map(String::as_str).collect::<Vec<_>>(),
    )?;
    if matches!(cmd, Command::Help) {
        println!(
            "{}\n\n{TRUST}",
            if app == AI { AI_HELP } else { GITHUB_HELP }
        );
        return Ok(true);
    }
    ensure!(crate::light::active() || crate::wasm_pins::active(),
        "Use --light /trusted/network.json before {app}, or --wasm-pins FILE with independently reviewed plugins.");
    ensure!(
        options.dev.is_empty() || crate::wasm_pins::active(),
        "Local app overrides require explicit Wasm pins."
    );
    let mut context = crate::context(options)?;
    let chain = session(&context.session)?;
    // light_cli already compared the live node to this enrolled chain.
    // A local digest list alone has no network identity of its own.
    let same_chain = match crate::light::chain_id() {
        Some(verified) => verified == chain,
        None => context.args.node()?.chain_id().await? == chain,
    };
    ensure!(
        same_chain,
        "The network differs from the signed-in account."
    );
    let mut driver = crate::driver(&mut context).await?;
    driver.terminal(0).unattended = Some(Unattended { approve: false });
    // Keep the broker's existing needs-user denial visible to this CLI.
    // Only the specific AI prompt below may result in an approval.
    driver.terminal(0).can_present = false;
    let result = run(&mut driver, app, cmd).await;
    driver.run_ended();
    // Do not let a plugin or remote API put terminal controls in errors.
    result.map_err(|e| anyhow::anyhow!("{}", safe(&format!("{e:#}"))))?;
    Ok(true)
}

// These are the same named, schema-checked PSSZ calls made by an app's
// own view. No caller may choose its sender, target or method at runtime.
async fn call(plugin: &Plugin, d: &mut Driver, method: &str, args: Value) -> Result<String> {
    let mut events = VecDeque::new();
    let answer = tokio::time::timeout(
        Duration::from_secs(300),
        plugin.call(d, method, &args.to_string(), &mut events),
    )
    .await
    .context("The plugin timed out. Check the provider before retrying.")??;
    Ok(answer)
}

async fn text(plugin: &Plugin, d: &mut Driver, method: &str, args: Value) -> Result<Value> {
    let packed = call(plugin, d, method, args).await?;
    let value = serde_json::from_str::<String>(&packed).context("Expected a plugin text reply.")?;
    serde_json::from_str(&value).context("Unexpected provider reply.")
}

fn check_status(status: u64) -> Result<()> {
    match status {
        200..=299 => Ok(()),
        401 => bail!("GitHub declined this token. Reconnect with clpsi github connect."),
        403 | 429 => bail!("GitHub denied the request. Check repository access and Contents read permissions at https://github.com/settings/personal-access-tokens and the API rate limit."),
        404 => bail!("GitHub did not find this resource. Check its name and token access."),
        n => bail!("GitHub request failed with status {n}."),
    }
}

fn print_json(value: &Value) -> Result<()> {
    println!("{}", safe(&serde_json::to_string_pretty(value)?));
    Ok(())
}

async fn browse(owner: &Plugin, d: &mut Driver, repo: &str, operation: Value) -> Result<Value> {
    let v = text(
        owner,
        d,
        "browse",
        json!({"repo":repo,"operation":operation.to_string()}),
    )
    .await
    .context("Check read access and use clpsi github connect for this repository.")?;
    check_status(v["status"].as_u64().context("Missing GitHub status.")?)?;
    let body = v["body"].as_str().context("Missing GitHub data.")?;
    serde_json::from_str(body).context("Invalid GitHub reply.")
}

fn blob(value: &Value, expected: &str) -> Result<String> {
    use base64::{engine::general_purpose::STANDARD, Engine};
    use ring::digest::{Context as Hash, SHA1_FOR_LEGACY_USE_ONLY};
    ensure!(
        value["encoding"] == "base64" && value["sha"] == expected,
        "Unexpected GitHub blob."
    );
    let input = value["content"].as_str().context("Missing blob data.")?;
    let data = STANDARD.decode(input.replace(['\r', '\n'], ""))?;
    ensure!(
        value["size"].as_u64() == Some(data.len() as u64),
        "Incomplete GitHub blob."
    );
    let mut hash = Hash::new(&SHA1_FOR_LEGACY_USE_ONLY);
    hash.update(format!("blob {}\0", data.len()).as_bytes());
    hash.update(&data);
    let oid: String = hash
        .finish()
        .as_ref()
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect();
    ensure!(oid == expected, "GitHub blob did not match the tree entry.");
    ensure!(!data.contains(&0), "Choose a UTF-8 text file.");
    String::from_utf8(data).context("Choose a UTF-8 text file.")
}

// Each path component selects an immutable Git object from its parent.
// No checkout, local path resolution, symlink traversal or remote URLs.
async fn file(
    owner: &Plugin,
    d: &mut Driver,
    repo: &str,
    path: &str,
    branch: Option<String>,
) -> Result<String> {
    let branch = match branch {
        Some(name) => name,
        None => browse(owner, d, repo, json!({"op":"repository"})).await?["default_branch"]
            .as_str()
            .context("Missing default branch.")?
            .to_owned(),
    };
    let tip = browse(owner, d, repo, json!({"op":"branch","branch":branch})).await?;
    let mut sha = tip["commit"]["commit"]["tree"]["sha"]
        .as_str()
        .context("Missing Git tree.")?
        .to_owned();
    let mut parts = path.split('/').peekable();
    while let Some(name) = parts.next() {
        let tree = browse(
            owner,
            d,
            repo,
            json!({"op":"tree","sha":sha,"recursive":false}),
        )
        .await?;
        ensure!(
            tree["sha"] == sha && tree["truncated"] != true,
            "Incomplete Git tree."
        );
        let item = tree["tree"]
            .as_array()
            .and_then(|entries| entries.iter().find(|row| row["path"] == name))
            .context("File not found in this branch.")?;
        ensure!(
            if parts.peek().is_some() {
                item["type"] == "tree"
            } else {
                item["type"] == "blob" && matches!(item["mode"].as_str(), Some("100644" | "100755"))
            },
            "Choose a regular file in the repository."
        );
        sha = item["sha"]
            .as_str()
            .context("Missing object ID.")?
            .to_owned();
    }
    blob(
        &browse(owner, d, repo, json!({"op":"blob","sha":sha})).await?,
        &sha,
    )
}

async fn run(d: &mut Driver, app: &str, cmd: Command) -> Result<()> {
    use Command::*;
    let setup = matches!(
        cmd,
        GithubConnect(_) | MetadataOnce(..) | GithubDisconnect(_) | AiConnect(_) | AiDisconnect(_)
    );
    d.enable_provider(app, setup)?;
    let owner = Plugin::join(d, app)?;
    match cmd {
        MetadataOnce(repo, gh) => {
            d.github_once(&repo, gh)?;
            let v = text(
                &owner,
                d,
                "connect",
                json!({"repo":repo,"write":false,"ticket":""}),
            )
            .await?;
            ensure!(
                v["ready"] == true,
                "The single GitHub metadata read was not authorized."
            );
            d.github_ready()?;
            let response = browse(&owner, d, &repo, json!({"op":"repository"})).await?;
            ensure!(
                response["full_name"]
                    .as_str()
                    .is_some_and(|v| v.eq_ignore_ascii_case(&repo)),
                "GitHub returned a different repository."
            );
            print_json(&response)?;
        }
        GithubConnect(repo) => {
            let v = text(
                &owner,
                d,
                "connect",
                json!({"repo":repo,"write":false,"ticket":""}),
            )
            .await?;
            ensure!(v["ready"] == true, "GitHub connection was not authorized.");
            println!("GitHub read access connected for {repo}.");
        }
        GithubDisconnect(repo) => {
            call(&owner, d, "disconnect", json!({"repo":repo})).await?;
            println!("Disconnected GitHub for {repo}.");
        }
        Profile(repo) => {
            let v = text(&owner, d, "profile", json!({"repo":repo})).await?;
            if let Some(status) = v["status"].as_u64() {
                check_status(status)?;
            }
            ensure!(
                v["state"] == "ready" && v["profile"]["login"].is_string(),
                "Connect GitHub for this scope using clpsi github connect."
            );
            print_json(&v["profile"])?;
        }
        Browse(repo, op) => print_json(&browse(&owner, d, &repo, op).await?)?,
        File { repo, path, branch } => {
            let content = file(&owner, d, &repo, &path, branch).await?;
            if io::stdout().is_terminal() {
                print!("{}", safe(&content));
            } else {
                print!("{content}");
            }
        }
        AiConnect(config) => {
            let v = text(&owner, d, "connect", json!({"config":config.to_string()})).await?;
            ensure!(v["ready"] == true, "AI connection was not authorized.");
            println!("Model connected. Use clpsi ai share MODEL to make it available to PsiDE.");
        }
        AiDisconnect(provider) => {
            call(&owner, d, "forget_provider", json!({"provider":provider})).await?;
            println!("Disconnected {provider}.");
        }
        Models | Share(..) | Ask { .. } => {
            let v = text(&owner, d, "settings", json!({})).await?;
            let rows = v["models"].as_array().context("Missing model catalog.")?;
            match cmd {
                Models => print_json(&Value::Array(rows.iter().map(|r| json!({
                    "provider":r["provider"],"model":r["model"],"ready":r["ready"],"sharedWithPsiDE":shared(r)
                })).collect()))?,
                Share(model, enable) => {
                    let chosen = select(rows, &model, enable)?;
                    let selected = sharing(rows, chosen, enable)?;
                    call(&owner,d,"share",json!({"app":IDE,"connections":serde_json::to_string(&selected)?})).await?;
                    println!("{}",if enable {"Model shared with PsiDE."} else {"Model removed from PsiDE."});
                }
                Ask { model, prompt: input, approved } => {
                    let chosen = select(rows, &model, true)?;
                    ensure!(shared(chosen),"Share this model first with clpsi ai share MODEL.");
                    ask(&owner,d,chosen,&prompt(&input)?, approved).await?;
                }
                _=>unreachable!(),
            }
        }
        Help => unreachable!(),
    }
    Ok(())
}

fn shared(row: &Value) -> bool {
    row["apps"]
        .as_array()
        .is_some_and(|a| a.iter().any(|app| app == IDE))
}
fn select<'a>(models: &'a [Value], selection: &str, ready: bool) -> Result<&'a Value> {
    let mut matches = models.iter().filter(|m| {
        let Some(model) = m["model"].as_str() else {
            return false;
        };
        let Some(provider) = m["provider"].as_str() else {
            return false;
        };
        selection == model || selection == format!("{provider}/{model}")
    });
    let row = matches
        .next()
        .context("Choose a model from clpsi ai models.")?;
    ensure!(
        matches.next().is_none(),
        "Ambiguous model. Choose PROVIDER/MODEL."
    );
    ensure!(
        !ready || row["ready"] == true,
        "Reconnect this provider with clpsi ai connect."
    );
    ensure!(row["connection"].is_string(), "Missing model connection.");
    Ok(row)
}

fn sharing<'a>(rows: &'a [Value], chosen: &Value, enable: bool) -> Result<Vec<&'a str>> {
    rows.iter()
        .filter(|r| {
            if r["connection"] == chosen["connection"] {
                enable
            } else {
                shared(r)
            }
        })
        .map(|r| {
            r["connection"]
                .as_str()
                .context("Missing model connection.")
        })
        .collect()
}

fn model_request(model: &Value, prompt: &str) -> Value {
    json!({"connection":model["connection"], "provider":model["provider"],
        "model":model["model"], "purpose":PURPOSE, "format":"chat",
        "input":{"messages":[{"role":"user","content":prompt}]}})
}

fn review(scope: &Value, user: &str, station: &Value) -> Result<()> {
    let target = &scope["scope"];
    ensure!(
        scope["user"] == user
            && target["app"] == IDE
            && target["purpose"] == PURPOSE
            && target["format"] == "chat"
            && target["tools"] == false
            && target["images"] == false
            && ["provider", "model", "connection"].iter().all(|k| {
                station[*k].is_string()
                    && target[*k] == station[*k]
                    && scope["connection"][*k] == station[*k]
            })
            && scope["connection"]["origin"] == station["origin"]
            && station["origin"].is_string(),
        "The AI permission does not match this prompt. Nothing was approved."
    );
    Ok(())
}

fn approve(model: &Value) -> Result<()> {
    ensure!(io::stdin().is_terminal() && io::stderr().is_terminal(),
        "Use an interactive terminal or explicitly authorize this single request with --approve-once.");
    eprintln!("Allow one PsiDE text request to {} via {} at {}? Provider charges may apply. Type yes to continue.",
        safe(model["model"].as_str().context("Missing model.")?),
        safe(model["provider"].as_str().context("Missing provider.")?),
        safe(model["origin"].as_str().context("Missing model origin.")?));
    let mut line = String::new();
    io::stdin().read_line(&mut line)?;
    ensure!(line.trim() == "yes", "No model request authorized.");
    Ok(())
}

async fn ask(
    owner: &Plugin,
    d: &mut Driver,
    model: &Value,
    prompt: &str,
    approved: bool,
) -> Result<()> {
    // PsiDE's view is the initiating app. AI checks sharing, validates the
    // complete input and returns a request ID before it grants any calls.
    if !approved {
        approve(model)?;
    }
    let ide = Plugin::join(d, IDE)?;
    let args = json!({"request":model_request(model, prompt).to_string()});
    let rejected = call(&ide, d, "ai_submit", args.clone())
        .await
        .err()
        .context("Expected a new one-time approval before inference.")?;
    let error = psibase_client_plugin::Error::new(rejected.to_string());
    let Some((AI, id)) = error.needed() else {
        return Err(rejected);
    };
    ensure!(
        id.len() == 32 && id.bytes().all(|b| b.is_ascii_hexdigit()),
        "Invalid model request ID."
    );
    let scope = text(owner, d, "request", json!({"id":id})).await?;
    review(&scope, &d.user, model)?;
    call(owner, d, "decide", json!({"id":id,"calls":1,"seconds":60})).await?;
    d.provider_prompt()?;
    let answer = text(&ide, d, "ai", args).await?;
    let content = answer["choices"][0]["message"]["content"]
        .as_str()
        .context("The model did not return a text answer.")?;
    println!("{}", safe(content));
    Ok(())
}

#[cfg(test)]
pub(crate) async fn test_run(d: &mut Driver, app: &str, args: &[&str]) -> Result<()> {
    run(d, app, parse(app, args)?).await
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn github_requests_have_fixed_read_only_operation_shapes() {
        for (args, expected_repo, expected_op) in [
            (vec!["repos"], "*", json!({"op":"repositories","page":1})),
            (
                vec!["branches", "Owner/Repo", "3"],
                "owner/repo",
                json!({"op":"branches","page":3}),
            ),
            (
                vec!["repo", "owner/repo"],
                "owner/repo",
                json!({"op":"repository"}),
            ),
        ] {
            let Command::Browse(name, op) = parse(GITHUB, &args).unwrap() else {
                panic!()
            };
            assert_eq!(name, expected_repo);
            assert_eq!(op, expected_op);
        }
        for args in [
            vec!["repos", "0"],
            vec!["profile", "--token"],
            vec!["repo", "../example"],
            vec!["blob", "o/r", "not-a-sha"],
            vec!["connect", "o/r", "--write"],
            vec!["connect", "https://github.com/o/r"],
            vec!["repo", "o/r/release"],
        ] {
            assert!(parse(GITHUB, &args).is_err());
        }
    }
    #[test]
    fn connect_rejects_remote_overrides_and_cli_secrets() {
        assert!(parse(AI, &["connect", "local", "model", "http://127.0.0.1:1234"]).is_ok());
        for bad in [
            "http://localhost:1234/path",
            "http://localhost:0",
            "http://user@localhost:223",
            "http://example.com:443",
            "https://localhost:8999",
            "http://[::]:8080",
        ] {
            assert!(parse(AI, &["connect", "local", "m", bad]).is_err());
        }
        assert!(parse(AI, &["connect", "openai", "m", "--api-key"]).is_err());
        assert!(parse(AI, &["ask", "m", "hello", "--yes"]).is_err());
        assert!(parse(AI, &["ask", "m", "--approve-once"]).is_err());
    }
    #[test]
    fn session_must_have_all_login_fields() {
        let valid = crate::config::Session {
            user: Some("alice".into()),
            chain: Some("ab".repeat(32)),
            key: Some("k".into()),
            token: Some("session".into()),
            ..Default::default()
        };
        assert!(session(&valid).is_ok());
        for invalid in [
            crate::config::Session {
                user: None,
                ..valid.clone()
            },
            crate::config::Session {
                token: Some(String::new()),
                ..valid.clone()
            },
            crate::config::Session {
                chain: Some("oops".into()),
                ..valid.clone()
            },
            crate::config::Session {
                key: None,
                ..valid.clone()
            },
        ] {
            assert!(session(&invalid).is_err());
        }
    }
    #[test]
    fn model_selection_keeps_all_existing_grants_and_rejects_ambiguity() {
        let rows = vec![
            json!({"provider":"local","model":"abc","connection":"a","apps":["pside"],"ready":true}),
            json!({"provider":"openai","model":"abc","connection":"b","apps":["another"],"ready":true}),
            json!({"provider":"openai","model":"old","connection":"c","apps":[],"ready":false}),
        ];
        assert!(select(&rows, "abc", true).is_err());
        assert!(select(&rows, "old", true).is_err());
        let m = select(&rows, "openai/abc", true).unwrap();
        assert_eq!(sharing(&rows, m, true).unwrap(), ["a", "b"]);
        assert_eq!(sharing(&rows, m, false).unwrap(), ["a"]);
    }
    #[test]
    fn one_prompt_no_tools_images_extra_grants_or_redirects() {
        let model = json!({"provider":"openai","connection":"one","model":"abc","origin":"https://api.openai.com"});
        let request = model_request(&model, "Hello");
        let mut scope = json!({"user":"alice","scope":{"provider":"openai","connection":"one","model":"abc","app":"pside","purpose":PURPOSE,"format":"chat","tools":false,"images":false},"connection":model});
        assert!(review(&scope, "alice", &model).is_ok());
        assert!(review(&scope, "bob", &model).is_err());
        assert_eq!(
            request["input"],
            json!({"messages":[{"role":"user","content":"Hello"}]})
        );
        for k in [
            "app",
            "purpose",
            "tools",
            "images",
            "provider",
            "model",
            "format",
            "connection",
        ] {
            let mut other = scope.clone();
            other["scope"][k] = json!("other");
            assert!(review(&other, "alice", &model).is_err());
        }
        scope["connection"]["origin"] = json!("https://example.com");
        assert!(review(&scope, "alice", &model).is_err());
        assert_eq!(safe("A\x1bB\u{202e}C"), "ABC");
    }
    #[test]
    fn read_text_rejects_ambiguous_paths_and_mismatched_blobs() {
        for bad in ["", "a/../b", "/root", "a//b", "a/.", "a\\b"] {
            assert!(parse(GITHUB, &["read", "a/b", bad]).is_err());
        }
        assert!(parse(GITHUB, &["read", "a/b", "lib/foo.md", "main"]).is_ok());
        let sha = "ce013625030ba8dba906f756967f9e9ca394464a";
        let mut data = json!({"sha":sha,"encoding":"base64","size":6,"content":"aGVsbG8K\n"});
        assert_eq!(blob(&data, sha).unwrap(), "hello\n");
        data["content"] = json!("SGVsbG8K");
        assert!(blob(&data, sha).is_err());
    }
}
