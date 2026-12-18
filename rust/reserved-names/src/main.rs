use anyhow::{anyhow, Context};
use clap::Parser;
use psibase::{is_account_name, Meta, PackageRef, PackagedService};
use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::BufReader;
use std::path::PathBuf;
use zip::write::{SimpleFileOptions, ZipWriter};

/// Groups of spellings that are easily mistaken for each other when
/// rendered in a subdomain or account name. Every member of a group can be
/// substituted for any other member, including multi-character sequences
/// like `rn`/`m`.
const CONFUSABLE_CLASSES: &[&[&str]] = &[&["i", "l", "1"], &["o", "0"], &["rn", "m"], &["vv", "w"]];

/// Generates a psibase package that reserves account names which could be
/// used to impersonate apps or system accounts.
///
/// The tool collects account names from the given .psi package files and from
/// an optional text file of generic names, generates every confusable
/// variant (swapping i/l/1, o/0, rn/m, and vv/w), and writes a meta-only .psi package
/// that lists them all as accounts. Installing that package creates the
/// accounts owned by the installer, making them unclaimable by ordinary
/// users. It does not block later installation of the real packages, since
/// account creation during installation accepts existing accounts owned by
/// the installer.
///
/// Note that the reservation is a snapshot: names introduced by packages
/// added to the network later are not protected until an updated
/// reserved-names package is generated and installed.
#[derive(Parser)]
#[command(name = "reserved-names", verbatim_doc_comment)]
struct Args {
    /// Paths to .psi package files whose account names should be protected
    #[arg(required_unless_present = "names")]
    packages: Vec<PathBuf>,

    /// Text file with additional names to reserve, one per line
    /// (blank lines and lines starting with '#' are ignored)
    #[arg(long)]
    names: Option<PathBuf>,

    /// Name of the generated package
    #[arg(long, default_value = "ReservedNames")]
    name: String,

    /// Version of the generated package (required with --output)
    #[arg(long)]
    version: Option<String>,

    /// Description of the generated package
    #[arg(
        long,
        default_value = "Reserves account names that could be used to impersonate apps or system accounts"
    )]
    description: String,

    /// Path of the .psi package file to write; if omitted, the reserved
    /// names are printed to stdout instead
    #[arg(short, long)]
    output: Option<PathBuf>,
}

// A 24-character seed can generate 3^24 spellings. Bound work before
// writing a package and never publish an incomplete reservation list.
const MAX_VARIANTS_PER_SEED: usize = 100_000;

/// All spellings of `name` obtained by substituting confusable spellings,
/// including `name` itself.
fn confusable_variants(name: &str) -> anyhow::Result<Vec<String>> {
    fn expand(rest: &str, prefix: &str, results: &mut BTreeSet<String>) -> anyhow::Result<()> {
        let Some(first) = rest.chars().next() else {
            results.insert(prefix.to_string());
            anyhow::ensure!(
                results.len() <= MAX_VARIANTS_PER_SEED,
                "more than {MAX_VARIANTS_PER_SEED} variants for one seed"
            );
            return Ok(());
        };
        // Leave the next character as-is. For multi-character spellings this
        // branch is what allows overlapping matches to be found (e.g. both
        // occurrences of "vv" in "vvv").
        let mut literal = prefix.to_string();
        literal.push(first);
        expand(&rest[first.len_utf8()..], &literal, results)?;
        // Replace any confusable spelling that starts here with each other
        // member of its class.
        for class in CONFUSABLE_CLASSES {
            for spelling in *class {
                if let Some(tail) = rest.strip_prefix(spelling) {
                    for replacement in *class {
                        // Identity replacements are already covered by the
                        // leave-as-is branch above; skip them to avoid an
                        // exponential blow-up of redundant recursive calls.
                        if replacement == spelling {
                            continue;
                        }
                        expand(tail, &format!("{prefix}{replacement}"), results)?;
                    }
                }
            }
        }
        Ok(())
    }
    let mut results = BTreeSet::new();
    expand(name, "", &mut results).with_context(|| format!("expanding account {name}"))?;
    Ok(results.into_iter().collect())
}

/// NAMES THIS PACKAGE NEVER LISTS, whatever the seeds say: the names a boot
/// gives the first producer's account when nobody chooses another (`prod`),
/// and the account that holds a node's key for it (`fndrkey`,
/// `psibase::FOUNDER_KEY_ACCOUNT`). A package's accounts are made owned by
/// the installer, `root`, and the packages service refuses an install
/// whose listed account is anybody else's: a chain whose producer's
/// account is its own (held by a node's key, or on a key) could not
/// finish its boot. Both are shorter than any name an ordinary account can
/// register, so nothing is lost by not reserving them.
const NEVER_RESERVED: [&str; 2] = ["prod", "fndrkey"];

// The spelling set removes repeated inputs. Check numeric identity separately,
// before opening any output file. Distinct spellings may share a 55-bit hash.
fn check_numbers<'a>(
    names: impl IntoIterator<Item = (&'a str, psibase::AccountNumber)>,
) -> anyhow::Result<()> {
    let mut numbers = BTreeMap::new();
    for (name, number) in names {
        if let Some(other) = numbers.insert(number, name) {
            anyhow::ensure!(
                other == name,
                "reserved account number collision: {other} and {name} both use {number}"
            );
        }
    }
    Ok(())
}

struct Generated {
    reserved: Vec<String>,
    /// Seeds for which neither the base name nor any confusable variant
    /// is a valid AccountNumber, so nothing was reserved for them.
    unused_seeds: Vec<String>,
}

/// Generates the reserved name list: every confusable variant of `seeds`
/// (including the seeds themselves), minus variants that aren't valid
/// primary account names (for example, over-length after substitution).
///
/// Names that real packages create are reserved too. This doesn't prevent
/// installing those packages later: account creation during installation
/// uses auth-delegate's newAccount, which accepts an existing account as
/// long as it is owned by the installer.
fn generate(seeds: &BTreeSet<String>) -> anyhow::Result<Generated> {
    let mut reserved = BTreeSet::new();
    let mut unused_seeds = Vec::new();
    for seed in seeds {
        if NEVER_RESERVED.contains(&seed.as_str()) {
            continue;
        }
        let mut any_valid = false;
        for variant in confusable_variants(seed)? {
            if is_account_name(&variant) {
                any_valid = true;
                reserved.insert(variant);
            }
        }
        if !any_valid {
            unused_seeds.push(seed.clone());
        }
    }
    // (Nor as a confusable spelling of another seed.)
    for name in NEVER_RESERVED {
        reserved.remove(name);
    }
    check_numbers(
        reserved
            .iter()
            .map(|name| (name.as_str(), name.parse().expect("validated spelling"))),
    )?;
    Ok(Generated {
        reserved: reserved.into_iter().collect(),
        unused_seeds,
    })
}

fn read_names_file(path: &PathBuf) -> Result<Vec<String>, anyhow::Error> {
    let contents = std::fs::read_to_string(path)
        .with_context(|| format!("Failed to read {}", path.display()))?;
    let mut names = vec![];
    for line in contents.lines() {
        let name = line.trim();
        if name.is_empty() || name.starts_with('#') {
            continue;
        }
        if !is_account_name(name) {
            return Err(anyhow!(
                "Invalid account name {} in {}",
                name,
                path.display()
            ));
        }
        names.push(name.to_string());
    }
    Ok(names)
}

/// Writes a meta-only .psi package (a zip archive containing just meta.json)
/// whose accounts are the reserved names.
fn write_package(args: &Args, reserved: &[String]) -> Result<(), anyhow::Error> {
    let path = args.output.as_ref().unwrap();
    let version = args
        .version
        .as_ref()
        .ok_or_else(|| anyhow!("--version is required when writing a package with --output"))?;

    let meta = Meta {
        name: args.name.clone(),
        version: version.clone(),
        scope: "network".to_string(),
        description: args.description.clone(),
        // Account creation during installation goes through these services
        depends: ["Accounts", "AuthDelegate"]
            .iter()
            .map(|name| PackageRef {
                name: name.to_string(),
                version: "*".to_string(),
            })
            .collect(),
        accounts: reserved.iter().map(|name| name.parse().unwrap()).collect(),
        services: vec![],
        exports: vec![],
    };

    let file =
        File::create(path).with_context(|| format!("Failed to create {}", path.display()))?;
    let mut out = ZipWriter::new(file);
    out.start_file("meta.json", SimpleFileOptions::DEFAULT)?;
    // Keep the original strings. AccountNumber::Display can only print a
    // diagnostic hash for the registration actions that most need a name.
    let mut archive_meta = serde_json::to_value(&meta)?;
    archive_meta["accounts"] = serde_json::to_value(reserved)?;
    serde_json::to_writer(&mut out, &archive_meta)?;
    out.finish()?;
    Ok(())
}

fn main() -> Result<(), anyhow::Error> {
    let args = Args::parse();

    let mut seeds = BTreeSet::new();
    let mut package_accounts = 0;
    for path in &args.packages {
        let file =
            File::open(path).with_context(|| format!("Failed to open {}", path.display()))?;
        let package = PackagedService::new(BufReader::new(file))
            .with_context(|| format!("Failed to read package {}", path.display()))?;
        for account in package.get_accounts() {
            // Reserving the base account is sufficient for subaccounts,
            // since creating a subaccount requires the base account's
            // approval.
            let name = package.account_name(*account).primary_name();
            // The 'x-' prefix is reserved for infrastructure providers and
            // cannot be claimed by ordinary users, so there is nothing to
            // protect. Confusable variants of an 'x-' name still start with
            // 'x-', so they are covered by the same rule.
            if name.starts_with("x-") {
                continue;
            }
            if seeds.insert(name) {
                package_accounts += 1;
            }
        }
    }

    if let Some(names) = &args.names {
        seeds.extend(read_names_file(names)?);
    }

    let generated = generate(&seeds)?;

    if !generated.unused_seeds.is_empty() {
        eprintln!(
            "warning: {} seed name(s) produced no valid account names to reserve:",
            generated.unused_seeds.len()
        );
        for name in &generated.unused_seeds {
            eprintln!("  {}", name);
        }
    }
    eprintln!(
        "{} account name(s) from {} package(s), {} name(s) reserved",
        package_accounts,
        args.packages.len(),
        generated.reserved.len()
    );

    if let Some(output) = &args.output {
        write_package(&args, &generated.reserved)?;
        eprintln!("Wrote {}", output.display());
    } else {
        for name in &generated.reserved {
            println!("{}", name);
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests;
