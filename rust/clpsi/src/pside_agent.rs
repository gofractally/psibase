//! Invoke the operator's local, trusted PsiDE agent. No broker, wallet,
//! plugin download, shell, inherited Node preloads or deployment capability.
use super::{pside_build as build, pside_verify as verify};
use anyhow::{bail, ensure, Context, Result};
use clap::Parser;
use std::{
    env, fs,
    io::{self, Read},
    path::{Component, Path, PathBuf},
    process::{Command, Stdio},
};

#[derive(Parser)]
#[command(
    name = "clpsi pside agent",
    about = "Explore a project or generate a separate draft with your trusted PsiDE SDK (Node 22.13+)",
    after_help = "With CLPSI_PSIDE_SDK set to the absolute SDK directory, try
  clpsi pside agent --tool apps --query wallet
  clpsi pside agent --tool api --account tokens --query request_payment
  clpsi pside agent --network https://network.example --tool example --account @tickets
  clpsi pside agent --network https://network.example --tool example --account @tickets --path ui/main.tsx
  clpsi pside agent --project ./my-app --tool tree
  clpsi pside agent --project ./my-app --tool rg --query donate
  clpsi pside agent --project ./my-app --tool exec_command --query 'rg --files -g *.rs | head'
  clpsi pside agent --project ./my-app --tool dependencies --action check
  clpsi pside agent --project ./my-app --tool typecheck
  clpsi pside agent --project ./my-app --tool intellisense --query '{\"kind\":\"hover\",\"path\":\"ui/main.tsx\",\"offset\":18}'
  clpsi pside agent --project ./my-app --tool verify
  clpsi pside agent --tool tools
  clpsi pside agent --project ./my-app --tool sed --path ui/main.tsx --line 20 --lines 8
  clpsi pside agent --project ./my-app --tool test
  clpsi pside agent --project ./my-app --tool chain --path tests/ledger.json
  clpsi pside agent --project ./my-app --tool debug --path tests/debug.json
  clpsi pside agent --project ./my-app --tool git-status
  clpsi pside agent --project ./my-app --tool git-branches
  clpsi pside agent --project ./my-app --tool git-log --ref main
  clpsi pside agent --project ./my-app --tool git-show --ref HEAD --path ui/main.tsx
  clpsi pside agent --project ./my-app --tool git-diff --from main --to feature/ui
  clpsi pside agent --project ./my-app --output ./draft 'Create a local branch, edit and test the app, then commit your changes.'

These tools inspect source snapshots without invoking a shell. The apply_patch tool
accepts a patch in --query and requires a separate --output directory.
Use example with --network and --account to list a public app's source. Add --path to read
a file or --query to search. Check the source label for an unconfirmed SDK snapshot.
Use clpsi pside build to write release files."
)]
struct Args {
    /// Absolute path to your trusted local PsiDE installation.
    #[arg(long, env = "CLPSI_PSIDE_SDK")]
    sdk: PathBuf,
    /// Snapshot a local project. Its files stay unchanged.
    #[arg(long, value_name = "DIR")]
    project: Option<PathBuf>,
    /// Save a draft to a new directory outside the project.
    #[arg(long, value_name = "NEW_DIR")]
    output: Option<PathBuf>,
    /// Network origin to consult. Omit to work from the local catalog.
    #[arg(long, value_name = "ORIGIN")]
    network: Option<String>,
    /// Local Studio by default. A gpt-* ID opts into OpenAI API use and charges.
    #[arg(long, value_name = "studio|gpt-...")]
    model: Option<String>,
    /// Run a single SDK tool without a model.
    #[arg(long, value_parser = ["list", "ls", "find", "tree", "search", "grep", "rg",
        "exec_command", "apply_patch", "read_file", "tools", "dependencies", "typecheck", "intellisense", "verify",
        "read", "cat", "head", "tail", "sed", "api", "apps", "example", "docs", "skill", "build", "test",
        "chain", "debug", "git-status", "git-diff", "git-log", "git-show", "git-branches"])]
    tool: Option<String>,
    /// Read an interface or check the pinned project dependencies.
    #[arg(long, value_parser = ["list", "bindings", "check"])]
    action: Option<String>,
    /// Binding language for dependency inspection.
    #[arg(long, value_parser = ["cpp", "rust"])]
    language: Option<String>,
    /// Local branch or revision for git-log or git-show.
    #[arg(long = "ref", value_name = "REV")]
    revision: Option<String>,
    /// Starting revision for git-diff, defaults to HEAD.
    #[arg(long, value_name = "REV")]
    from: Option<String>,
    /// Ending revision for git-diff, defaults to the working files.
    #[arg(long, value_name = "REV")]
    to: Option<String>,
    /// File or folder relative to the project or example root.
    #[arg(long, value_name = "RELATIVE")]
    path: Option<String>,
    /// App account to inspect.
    #[arg(long, value_name = "NAME")]
    account: Option<String>,
    /// Search text or an IntelliSense request encoded as JSON.
    #[arg(long, visible_alias = "pattern", value_name = "TEXT")]
    query: Option<String>,
    /// Start at this offset.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u64).range(..=9_007_199_254_740_991))]
    offset: Option<u64>,
    /// First line to show with cat, head or sed. Line numbers start at 1.
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..))]
    line: Option<u32>,
    /// Number of lines to show with cat, head, tail or sed (1 to 240).
    #[arg(long, value_name = "N", value_parser = clap::value_parser!(u32).range(1..=240))]
    lines: Option<u32>,
    /// One quoted request to the assistant.
    prompt: Option<String>,
}

impl Args {
    fn validate(&self) -> Result<()> {
        if self.tool.as_deref() == Some("intellisense") {
            ensure!(
                self.project.is_some() && self.query.is_some(),
                "supply --project and a JSON --query for intellisense"
            );
        }
        if self.tool.as_deref() == Some("apply_patch") {
            ensure!(
                self.output.is_some() && self.project.is_some() && self.query.is_some(),
                "supply --project, --query and a new --output directory for apply_patch"
            );
        } else {
            ensure!(
                self.tool.is_none() || self.output.is_none(),
                "--output requires an agent request or apply_patch"
            );
        }
        ensure!(
            (self.action.is_none() && self.language.is_none())
                || self.tool.as_deref() == Some("dependencies"),
            "--action and --language are for --tool dependencies"
        );
        ensure!(
            self.revision.is_none() || matches!(self.tool.as_deref(), Some("git-log" | "git-show")),
            "use --ref with git-log or git-show"
        );
        ensure!(
            (self.from.is_none() && self.to.is_none()) || self.tool.as_deref() == Some("git-diff"),
            "use --from and --to with git-diff"
        );
        for rev in [&self.revision, &self.from, &self.to].into_iter().flatten() {
            ensure!(
                !rev.is_empty()
                    && !rev.starts_with('-')
                    && rev.len() <= 512
                    && !rev.chars().any(char::is_control),
                "expected a local branch or commit ID"
            );
        }
        if let Some(origin) = &self.network {
            verify::validate_origin(origin)?;
        }
        if self.tool.as_deref() == Some("example") {
            ensure!(
                self.network.is_some(),
                "supply --network ORIGIN for --tool example"
            );
            let account = self.account.as_deref().unwrap_or_default().trim();
            let name = account.strip_prefix('@').unwrap_or(account);
            ensure!(
                name.len() <= 24
                    && name.starts_with(|c: char| c.is_ascii_alphabetic())
                    && name.bytes().all(|c| c.is_ascii_alphanumeric() || c == b'-'),
                "supply a listed app with --account NAME for --tool example"
            );
        }
        if let Some(path) = &self.path {
            ensure!(
                !path.is_empty()
                    && !path.contains('\\')
                    && Path::new(path)
                        .components()
                        .all(|p| matches!(p, Component::Normal(_) | Component::CurDir)),
                "use a relative --path within the project"
            );
        }
        if let Some(model) = &self.model {
            ensure!(
                model == "studio"
                    || (model.starts_with("gpt-")
                        && (5..=128).contains(&model.len())
                        && model
                            .bytes()
                            .all(|c| c.is_ascii_alphanumeric() || b"-_.".contains(&c))),
                "choose --model studio or a gpt-* model ID"
            );
        }
        Ok(())
    }

    fn forward(&self, command: &mut Command) {
        for (key, value) in [
            ("--network", &self.network),
            ("--model", &self.model),
            ("--tool", &self.tool),
            ("--action", &self.action),
            ("--language", &self.language),
            ("--path", &self.path),
            ("--account", &self.account),
            ("--query", &self.query),
            ("--ref", &self.revision),
            ("--from", &self.from),
            ("--to", &self.to),
        ] {
            if let Some(value) = value {
                command.arg(key).arg(value);
            }
        }
        if let Some(offset) = self.offset {
            command.arg("--offset").arg(offset.to_string());
        }
        if let Some(line) = self.line {
            command.arg("--line").arg(line.to_string());
        }
        if let Some(lines) = self.lines {
            command.arg("--lines").arg(lines.to_string());
        }
        if let Some(prompt) = &self.prompt {
            if prompt.starts_with('-') {
                command.arg("--");
            }
            command.arg(prompt);
        }
    }
}

// Node gets a bounded copy of Git data only. Never grant access to the
// original .git directory or copy config, hooks, alternates or remote refs.
fn git_snapshot(project: &Path, source: &Path) -> Result<()> {
    fn hex(s: &str, n: usize) -> bool {
        s.len() == n && s.bytes().all(|b| b.is_ascii_hexdigit())
    }
    fn walk(
        input: &Path,
        out: &Path,
        prefix: &str,
        budget: &mut u64,
        count: &mut u32,
        depth: u8,
    ) -> Result<()> {
        ensure!(
            depth <= 16 && input.symlink_metadata()?.is_dir(),
            "expected an ordinary local Git directory"
        );
        build::private_dir(out)?;
        for item in fs::read_dir(input)? {
            let item = item?;
            let name = item.file_name();
            let name = name.to_str().context("Git paths must be UTF-8")?;
            let key = format!("{prefix}{name}");
            let kind = item.file_type()?;
            let allowed = match prefix {
                "" => matches!(
                    name,
                    "HEAD" | "packed-refs" | "refs" | "objects" | "shallow"
                ),
                "refs/" => name == "heads",
                "objects/" => hex(name, 2) || name == "pack",
                "objects/pack/" => name
                    .strip_prefix("pack-")
                    .and_then(|s| s.split_once('.'))
                    .is_some_and(|(s, ext)| hex(s, 40) && matches!(ext, "pack" | "idx")),
                _ if prefix.starts_with("objects/") => hex(name, 38),
                _ => {
                    prefix.starts_with("refs/heads/")
                        && !name.starts_with('.')
                        && !name.ends_with(".lock")
                }
            };
            if !allowed {
                continue;
            }
            ensure!(
                *count > 0 && !kind.is_symlink(),
                "unsupported Git link or too many Git objects"
            );
            *count -= 1;
            let dest = out.join(name);
            if kind.is_dir() {
                ensure!(
                    matches!(
                        key.as_str(),
                        "objects" | "refs" | "refs/heads" | "objects/pack"
                    ) || key.starts_with("refs/heads/")
                        || (prefix == "objects/" && hex(name, 2)),
                    "invalid Git object directory"
                );
                walk(
                    &item.path(),
                    &dest,
                    &format!("{key}/"),
                    budget,
                    count,
                    depth + 1,
                )?;
            } else {
                ensure!(kind.is_file(), "unsupported Git object");
                let mut options = fs::OpenOptions::new();
                options.read(true);
                #[cfg(unix)]
                {
                    use std::os::unix::fs::OpenOptionsExt;
                    options.custom_flags(libc::O_NOFOLLOW | libc::O_NONBLOCK);
                }
                let file = options.open(item.path())?;
                let stat = file.metadata()?;
                ensure!(
                    stat.is_file() && stat.len() <= *budget,
                    "Git snapshot exceeds 128 MiB"
                );
                let mut dest = fs::File::create_new(dest)?;
                let n = io::copy(&mut file.take(stat.len() + 1), &mut dest)?;
                ensure!(n == stat.len(), "Git object changed while copying");
                *budget -= n;
            }
        }
        Ok(())
    }
    let git = project.join(".git");
    match git.symlink_metadata() {
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(e.into()),
        Ok(_) => walk(
            &git,
            &source.join(".git"),
            "",
            &mut (128_u64 << 20),
            &mut 30000,
            0,
        ),
    }
}

fn agent(args: Args) -> Result<()> {
    args.validate()?;
    let (sdk, helper) = build::trusted_sdk(&args.sdk)?;
    let node = verify::node()?.canonicalize()?;
    let project = args
        .project
        .as_ref()
        .map(|p| build::source_dir(p, &sdk, &helper))
        .transpose()?;
    ensure!(
        !project.as_ref().is_some_and(|p| node.starts_with(p)),
        "choose a Node installation outside the project"
    );
    let destination = args
        .output
        .as_ref()
        .map(|out| build::new_destination(out, project.as_deref()))
        .transpose()?;
    let parent = destination
        .as_ref()
        .map(|(p, _)| p.clone())
        .unwrap_or_else(env::temp_dir);
    let scratch = build::Scratch::new(&parent.canonicalize()?)?;
    let source = scratch.0.join("source");
    let staging = scratch.0.join("staging");
    let draft = staging.join("draft");
    let mut cmd = Command::new(&node);
    cmd.env_clear()
        .current_dir(&sdk)
        .stdin(Stdio::null())
        .arg("--permission")
        .arg(format!("--allow-fs-read={}", build::grant(&sdk)?));
    if let Some(project) = &project {
        let mut remaining = 64 << 20;
        build::snapshot(project, &source, &mut remaining, 0)?;
        if args.tool.as_deref().map_or(true, |name| {
            name.starts_with("git-") || name == "exec_command"
        }) {
            git_snapshot(project, &source)?;
        }
        cmd.arg(format!("--allow-fs-read={}", build::grant(&source)?));
    }
    if destination.is_some() {
        build::private_dir(&staging)?;
        cmd.arg(format!("--allow-fs-read={}", build::grant(&staging)?))
            .arg(format!("--allow-fs-write={}", build::grant(&staging)?));
    }
    // The test ledger and debugger use an SDK worker. Never grant this to reads.
    if matches!(args.tool.as_deref(), None | Some("chain" | "debug")) {
        cmd.arg("--allow-worker");
    }
    if matches!(
        args.tool.as_deref(),
        None | Some("chain" | "debug" | "build" | "test" | "typecheck" | "intellisense")
    ) {
        if let Err(e) = build::allow_cache(&mut cmd, &sdk, project.as_deref()) {
            eprintln!("Compiler cache unavailable ({e}). Building clean.");
        }
    }
    // A tool uses the local catalog unless an origin is explicitly supplied.
    // Older Node permission models do not mediate network I/O themselves.
    if args.network.is_some() || args.tool.is_none() {
        verify::allow_network(&mut cmd, &node, &sdk, args.network.is_some())?;
    }
    if args.tool.is_none() && args.model.as_deref().is_some_and(|m| m.starts_with("gpt-")) {
        if let Some(key) = env::var_os("OPENAI_API_KEY") {
            cmd.env("OPENAI_API_KEY", key);
        }
    }
    cmd.arg(helper).arg("agent");
    if project.is_some() {
        cmd.arg("--project").arg(&source);
    }
    if destination.is_some() {
        cmd.arg("--output").arg(&draft);
    }
    args.forward(&mut cmd);
    let result = cmd
        .output()
        .context("starting Node with the trusted PsiDE SDK")?;
    let clean = |bytes: &[u8]| {
        let mut s = String::from_utf8_lossy(bytes).into_owned();
        if let Some(path) = &project {
            s = s.replace(source.to_string_lossy().as_ref(), &path.to_string_lossy());
        }
        if let Some((_, path)) = &destination {
            s = s.replace(draft.to_string_lossy().as_ref(), &path.to_string_lossy());
        }
        s.retain(|c| !c.is_control() || matches!(c, '\n' | '\t'));
        s
    };
    if !result.status.success() {
        eprint!("{}", clean(&result.stdout));
        bail!("agent failed. {}", clean(&result.stderr).trim());
    }
    if let Some((_, dest)) = &destination {
        let mut report: serde_json::Value = serde_json::from_slice(&result.stdout)
            .context("expected a JSON reply from the PsiDE agent")?;
        if let Some(output) = report.get("output") {
            ensure!(
                output.as_str() == draft.to_str()
                    && draft.symlink_metadata()?.is_dir()
                    && draft.join("pside.json").symlink_metadata()?.is_file(),
                "the SDK did not produce a PsiDE project"
            );
            build::install(&draft, dest)
                .context("installing the draft without overwriting existing files")?;
            report["output"] = serde_json::Value::String(dest.to_string_lossy().into_owned());
        } else {
            // A question can have a valid answer without a proposed edit.
            ensure!(
                report["message"].is_string() && !draft.try_exists()?,
                "the SDK returned an incomplete draft report"
            );
        }
        println!("{}", serde_json::to_string_pretty(&report)?);
    } else {
        print!("{}", clean(&result.stdout));
    }
    eprint!("{}", clean(&result.stderr));
    Ok(())
}

pub(super) fn run(words: &[String]) -> Result<()> {
    agent(Args::parse_from(
        std::iter::once("clpsi pside agent").chain(words.iter().map(String::as_str)),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn intellisense_query_requires_a_snapshot_and_cannot_write() {
        let args = |argv: &[&str]| {
            Args::try_parse_from(
                ["agent", "--sdk", "/sdk", "--tool", "intellisense"]
                    .into_iter()
                    .chain(argv.iter().copied()),
            )
            .unwrap()
        };
        let query = r#"{"kind":"definition","path":"ui/main.tsx","offset":18}"#;
        assert!(args(&["--query", query]).validate().is_err());
        assert!(args(&["--project", "demo"]).validate().is_err());
        let flags = ["--project", "demo", "--query", query];
        let read = args(&flags);
        read.validate().unwrap();
        let mut command = Command::new("node");
        read.forward(&mut command);
        assert!(command.get_args().any(|v| v == query));
        assert!(args(&[flags.as_slice(), &["--output", "copy"]].concat())
            .validate()
            .is_err());
    }

    #[test]
    fn snapshot_tools_keep_writes_in_a_new_draft() {
        let base = ["agent", "--sdk", "/sdk", "--project", "app", "--tool"];
        let args = |extra: &[&str]| {
            Args::try_parse_from(base.into_iter().chain(extra.iter().copied())).unwrap()
        };
        assert!(args(&["apply_patch", "--query", "patch"])
            .validate()
            .is_err());
        assert!(
            args(&["apply_patch", "--query", "patch", "--output", "copy"])
                .validate()
                .is_ok()
        );
        assert!(args(&["exec_command", "--output", "copy"])
            .validate()
            .is_err());
        let read = args(&["dependencies", "--action", "bindings", "--language", "cpp"]);
        read.validate().unwrap();
        let mut cmd = Command::new("node");
        read.forward(&mut cmd);
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [
                "--tool",
                "dependencies",
                "--action",
                "bindings",
                "--language",
                "cpp"
            ]
        );
        assert!(Args::try_parse_from(base.into_iter().chain([
            "dependencies",
            "--action",
            "remove"
        ]))
        .is_err());
    }

    #[test]
    fn exposed_tools_and_values_are_forwarded_as_separate_arguments() {
        for name in [
            "list",
            "search",
            "read",
            "api",
            "apps",
            "docs",
            "skill",
            "test",
            "grep",
            "ls",
            "cat",
            "find",
            "rg",
            "tree",
            "head",
            "tail",
            "sed",
            "build",
            "verify",
            "typecheck",
            "read_file",
            "exec_command",
            "tools",
            "git-status",
            "git-diff",
            "git-log",
            "git-show",
            "git-branches",
            "chain",
            "debug",
        ] {
            let args = Args::try_parse_from([
                "agent",
                "--sdk",
                "/sdk",
                "--tool",
                name,
                "--query",
                "two words",
                "--offset",
                "42",
            ])
            .unwrap();
            args.validate().unwrap();
            let mut cmd = Command::new("node");
            args.forward(&mut cmd);
            assert_eq!(
                cmd.get_args().collect::<Vec<_>>(),
                ["--tool", name, "--query", "two words", "--offset", "42"]
            );
        }
    }

    #[test]
    fn git_tool_arguments_and_snapshot_stay_local() {
        let args = Args::try_parse_from([
            "agent",
            "--sdk",
            "/sdk",
            "--tool",
            "git-diff",
            "--from",
            "main",
            "--to",
            "feature/edit",
        ])
        .unwrap();
        args.validate().unwrap();
        let mut cmd = Command::new("node");
        args.forward(&mut cmd);
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [
                "--tool",
                "git-diff",
                "--from",
                "main",
                "--to",
                "feature/edit"
            ]
        );
        let scratch = build::Scratch::new(&env::temp_dir()).unwrap();
        let src = scratch.0.join("project");
        let out = scratch.0.join("snapshot");
        fs::create_dir_all(&out).unwrap();
        for file in [
            "HEAD",
            "refs/heads/feature/test",
            "shallow",
            "refs/remotes/origin/main",
            "config",
            "hooks/post-checkout",
            "objects/info/alternates",
            "objects/ab/12345678901234567890123456789012345678",
        ] {
            let path = src.join(".git").join(file);
            fs::create_dir_all(path.parent().unwrap()).unwrap();
            fs::write(path, "fixture").unwrap();
        }
        git_snapshot(&src, &out).unwrap();
        assert!(out.join(".git/HEAD").is_file());
        assert!(out.join(".git/shallow").is_file());
        assert!(out.join(".git/refs/heads/feature/test").is_file());
        assert!(out
            .join(".git/objects/ab/12345678901234567890123456789012345678")
            .is_file());
        for name in ["config", "hooks", "objects/info", "refs/remotes"] {
            assert!(!out.join(".git").join(name).exists());
        }
        for name in ["git-push", "git-fetch", "git-exec", "git-config"] {
            assert!(Args::try_parse_from(["agent", "--sdk", "/sdk", "--tool", name]).is_err());
        }
    }

    #[test]
    fn listed_examples_require_a_network_and_account_without_a_local_project() {
        let base = ["agent", "--sdk", "/sdk", "--tool", "example"];
        let origin = "https://network.example";
        let parsed = |extra: &[&str]| {
            Args::try_parse_from(base.into_iter().chain(extra.iter().copied())).unwrap()
        };
        for extra in [
            &["--account", "@tickets"][..],
            &["--network", origin],
            &["--network", origin, "--account", "@"],
            &["--network", origin, "--account", "../tickets"],
            &[
                "--network",
                origin,
                "--account",
                "@tickets",
                "--path",
                "../config",
            ],
            &[
                "--network",
                "https://network.example/path",
                "--account",
                "tickets",
            ],
        ] {
            assert!(parsed(extra).validate().is_err());
        }
        for (option, value) in [("--path", "ui/main.tsx"), ("--query", "two words")] {
            let args = parsed(&["--network", origin, "--account", "@tickets", option, value]);
            args.validate().unwrap();
            assert!(args.project.is_none());
            let mut cmd = Command::new("node");
            args.forward(&mut cmd);
            let forwarded = cmd.get_args().collect::<Vec<_>>();
            assert_eq!(&forwarded[..4], ["--network", origin, "--tool", "example"]);
            assert!(forwarded.windows(2).any(|w| w == ["--account", "@tickets"]));
            assert!(forwarded.windows(2).any(|w| w == [option, value]));
        }
    }

    #[test]
    fn numbered_source_options_and_literal_patterns() {
        let args = Args::try_parse_from([
            "agent",
            "--sdk",
            "/sdk",
            "--tool",
            "sed",
            "--path",
            "ui/app.tsx",
            "--line",
            "12",
            "--lines",
            "6",
        ])
        .unwrap();
        let mut cmd = Command::new("node");
        args.forward(&mut cmd);
        assert_eq!(
            cmd.get_args().collect::<Vec<_>>(),
            [
                "--tool",
                "sed",
                "--path",
                "ui/app.tsx",
                "--line",
                "12",
                "--lines",
                "6"
            ]
        );
        let args = Args::try_parse_from([
            "agent",
            "--sdk",
            "/sdk",
            "--tool",
            "rg",
            "--pattern",
            "one [two]",
        ])
        .unwrap();
        assert_eq!(args.query.as_deref(), Some("one [two]"));
        for bad in [
            ["--line", "0"],
            ["--lines", "241"],
            ["--lines", "-1"],
            ["--offset", "9007199254740992"],
        ] {
            assert!(Args::try_parse_from(["agent", "--sdk", "/sdk", bad[0], bad[1]]).is_err());
        }
    }

    #[test]
    fn no_publishing_flags_custom_model_urls_or_path_escapes() {
        for option in ["--apply", "--sign", "--allow-deploy", "--node", "--api-key"] {
            assert!(Args::try_parse_from(["agent", "--sdk", "/sdk", option, "x"]).is_err());
        }
        for (option, value) in [
            ("--path", "../key"),
            ("--path", "/tmp"),
            ("--network", "http://example.com"),
            ("--model", "http://example.com"),
        ] {
            assert!(
                Args::try_parse_from(["agent", "--sdk", "/sdk", option, value])
                    .unwrap()
                    .validate()
                    .is_err()
            );
        }
    }
}
