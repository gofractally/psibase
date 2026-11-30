#[allow(warnings)]
mod bindings;
mod errors;

use bindings::exports::ipfs::plugin::api::{Budget, Guest as Api, Job};
use bindings::exports::ipfs::plugin::authorized::Guest as Authorized;
use errors::ErrorType;
use ipfs::Wrapper as Ipfs;
use psibase::AccountNumber;
use psibase_plugin::{trust::*, *};

struct IpfsPlugin;

impl TrustConfig for IpfsPlugin {
    fn capabilities() -> Capabilities {
        Capabilities {
            low: &[],
            medium: &["Giving up a job that expired, or dropping a finished one"],
            high: &[
                "Replacing your home directory, which decides which of your files are kept",
                "Reserving a command to be run in your name, which is billed to you up to the budget given",
                "Reading your files, your jobs and how much storage and run time you have used",
            ],
        }
    }
}

fn check_root(root: &str) -> Result<(), ErrorType> {
    if root.is_empty() || ipfs::cid::is_directory_cid(root) {
        Ok(())
    } else {
        Err(ErrorType::NotADirectoryCid)
    }
}

fn check_env(env: &[String]) -> Result<(), ErrorType> {
    match env.iter().find(|e| !e.find('=').is_some_and(|at| at > 0)) {
        Some(bad) => Err(ErrorType::BadEnvironment(bad.clone())),
        None => Ok(()),
    }
}

fn check_run_time(ms: u64) -> Result<(), ErrorType> {
    if ms == 0 || ms > ipfs::MAX_RUN_MS {
        Err(ErrorType::RunTimeOutOfRange(ipfs::MAX_RUN_MS))
    } else {
        Ok(())
    }
}

impl Api for IpfsPlugin {
    #[psibase_plugin::authorized(High)]
    fn set_home(root: String, size: u64) -> Result<(), Error> {
        let root = root.trim().to_string();
        check_root(&root)?;
        Ipfs::add_to_tx().setHome(root, size);
        Ok(())
    }

    #[psibase_plugin::authorized(High)]
    fn reserve(provider: String, job: Job, budget: Budget) -> Result<(), Error> {
        let provider = AccountNumber::from_exact(&provider)
            .map_err(|_| ErrorType::NotAnAccount(provider.clone()))?;
        if !ipfs::cid::is_file_cid(&job.wasm) {
            return Err(ErrorType::NotAFileCid.into());
        }
        check_root(&job.root)?;
        check_env(&job.env)?;
        check_run_time(budget.max_run_ms)?;
        Ipfs::add_to_tx().reserve(
            provider,
            ipfs::JobSpec {
                wasm: job.wasm,
                args: job.args,
                env: job.env,
                root: job.root,
                keep: job.keep,
                memory: job.memory,
                mounts: job
                    .mounts
                    .iter()
                    .map(|m| ipfs::Mount { path: m.path.clone(), root: m.root.clone() })
                    .collect(),
            },
            ipfs::Sizes {
                wasm: job.wasm_size,
                root: job.root_size,
                mounts: job.mounts.iter().map(|m| m.size).collect(),
            },
            ipfs::Budget {
                max_run_ms: budget.max_run_ms,
                max_growth: budget.max_growth,
                max_gas: budget.max_gas,
                wait_seconds: budget.wait_seconds,
            },
        );
        Ok(())
    }

    #[psibase_plugin::authorized(Medium)]
    fn cancel(id: u64) -> Result<(), Error> {
        Ipfs::add_to_tx().cancel(id);
        Ok(())
    }

    #[psibase_plugin::authorized(Medium)]
    fn release(id: u64) -> Result<(), Error> {
        Ipfs::add_to_tx().release(id);
        Ok(())
    }
}

impl Authorized for IpfsPlugin {
    // What a user keeps and runs is private: another app must be allowed by
    // the user before it may read it.
    #[psibase_plugin::authorized(High)]
    fn graphql(query: String) -> Result<String, Error> {
        host::server::post_graphql_get_json(&query)
    }
}

bindings::export!(IpfsPlugin with_types_in bindings);

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_home_is_a_directory_or_nothing() {
        assert!(check_root("").is_ok());
        assert!(check_root("bafybeigxz24hsfrxlbj3pmcadmigx3pj5gzhfhf6hi6omdconcjlm25awa").is_ok());
        assert!(check_root("bafkreib7ogwh5vwiqvyq5xtqqev2zs7sasunzb3ztnetym5bt4beqzrzvi").is_err());
        assert!(check_root("not-a-cid").is_err());
    }

    #[test]
    fn environment_and_budget_are_checked_before_a_transaction_is_built() {
        assert!(check_env(&["A=1".to_string(), "B=".to_string()]).is_ok());
        assert!(check_env(&["NOVALUE".to_string()]).is_err());
        assert!(check_env(&["=x".to_string()]).is_err());
        assert!(check_run_time(1).is_ok());
        assert!(check_run_time(0).is_err());
        assert!(check_run_time(ipfs::MAX_RUN_MS + 1).is_err());
    }
}
