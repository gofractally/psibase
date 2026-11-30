//! Homes and jobs (gofractally/psibase#2320).
//!
//! **Home.** An account has one home directory: the content id of an IPFS
//! directory, with the size of everything under it. The bytes live in a
//! provider's file store, outside the chain. Changing the home is one
//! action, however many files changed.
//!
//! **Provider.** An account linked to a domain: where a job addressed to it
//! is brought to be run and where results are fetched.
//!
//! **Job.** An account reserves a run of one WebAssembly command over a
//! directory, with a provider, and budgets for run time, storage growth and
//! (optionally) gas. The provider runs it when it can and posts the result
//! from its own account. Nobody holds a connection open in between. A job
//! holds its program, its input directory and, once complete, its output
//! directory, so they stay available for as long as the job is kept,
//! whatever happens to the account's home meanwhile. What a job made stays
//! with the job: the account saves what it wants from the output into its
//! home, and the job record is the evidence of where those files came from.
//! Dropping the job lets go of everything only the job held.
//!
//! A provider keeps bytes only for what something here holds, at the size
//! stated here: stating less than a file or directory really is gets it
//! refused, not stored cheaply.
//!
//! Storage over time is counted in kilobyte-seconds from block times, and
//! run time in milliseconds as the provider reports it, capped by the
//! reservation. Nothing is charged yet.

pub mod cid;
#[cfg(test)]
mod tests;

/// Most arguments, environment entries or globs a job may carry, and the
/// most bytes of all of them together.
pub const MAX_JOB_STRINGS: usize = 256;
pub const MAX_JOB_TEXT: usize = 16 * 1024;
/// Longest a job may be reserved to run, and to wait.
pub const MAX_RUN_MS: u64 = 10 * 60 * 1000;
pub const MAX_WAIT_SECONDS: u32 = 7 * 24 * 3600;
/// Most directories a job may mount.
pub const MAX_MOUNTS: usize = 8;

/// States of a job.
pub const PENDING: u8 = 0;
pub const COMPLETE: u8 = 1;
pub const FAILED: u8 = 2;
pub const CANCELLED: u8 = 3;

/// Kilobyte-seconds that `bytes` kept for `seconds` add, with the remainder
/// (in byte-seconds, below 1000) carried so nothing is lost to rounding.
pub fn accrue(bytes: u64, seconds: u32, carry: u32) -> (u64, u32) {
    let total = bytes as u128 * seconds as u128 + carry as u128;
    ((total / 1000) as u64, (total % 1000) as u32)
}

pub fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{:02x}", b)).collect()
}

/// A directory the command sees read-only beside its own folder: where, and
/// which directory. Toolchains come this way.
#[derive(Debug, Clone, Default, PartialEq, async_graphql::SimpleObject, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct Mount {
    /// Where the command finds it, e.g. `/sdk`
    pub path: String,
    /// Content id of the directory
    pub root: String,
}

/// The sizes of what a job refers to, stated as for a home.
#[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct Sizes {
    pub wasm: u64,
    pub root: u64,
    /// One for each of the job's mounts, in order
    pub mounts: Vec<u64>,
}

/// What is computed: the objective description of a run. Two providers given
/// the same of these must produce the same result.
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct JobSpec {
    pub wasm: String,
    pub args: Vec<String>,
    pub env: Vec<String>,
    pub root: String,
    pub keep: Vec<String>,
    pub memory: u64,
    pub mounts: Vec<Mount>,
}

impl JobSpec {
    /// Identifies the job whoever runs it. Labelled and versioned, so it can
    /// never be taken for the hash of anything else.
    pub fn hash(&self) -> String {
        let mut bytes = b"psibase/job/v1\n".to_vec();
        bytes.extend(psio::to_pssz(self));
        hex(&psibase::sha256(&bytes))
    }
}

/// What an account sets aside for a job: the most it will be billed, and
/// how long the job may wait.
#[derive(Debug, Clone, Default, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct Budget {
    /// Most run time, milliseconds
    pub max_run_ms: u64,
    /// Most bytes the output may add to the input
    pub max_growth: u64,
    /// If set, the run is metered and ends, objectively, at this much gas
    pub max_gas: Option<u64>,
    /// The job is void if not reported within this many seconds
    pub wait_seconds: u32,
}

/// What came out of a run that ended by itself.
#[derive(Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
pub struct ResultSpec {
    pub output_root: String,
    pub exit_code: i32,
    pub console_hash: String,
}

impl ResultSpec {
    pub fn hash(&self) -> String {
        let mut bytes = b"psibase/result/v1\n".to_vec();
        bytes.extend(psio::to_pssz(self));
        hex(&psibase::sha256(&bytes))
    }
}

#[psibase::service_tables]
pub mod tables {
    use async_graphql::SimpleObject;
    use psibase::AccountNumber;

    /// An account's home directory.
    #[table(name = "HomeTable", index = 0)]
    #[derive(Default, SimpleObject, Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Home {
        #[primary_key]
        pub account: AccountNumber,
        /// Content id of the directory; empty for none
        pub root: String,
        /// Bytes of everything under it, blocks included
        pub size: u64,
        /// When it last changed, seconds since 1970
        pub updated: u32,
    }

    /// Something a home or a job holds: a provider keeps its bytes while it
    /// is here, at this size.
    #[table(name = "HeldTable", index = 1)]
    #[derive(Default, SimpleObject, Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Held {
        #[primary_key]
        pub cid: String,
        pub size: u64,
        /// How many homes and jobs hold it
        pub holders: u32,
    }

    /// What one account keeps and has used.
    #[table(name = "UsageTable", index = 2)]
    #[derive(Default, SimpleObject, Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Usage {
        #[primary_key]
        pub account: AccountNumber,
        /// Bytes in the home now
        pub bytes: u64,
        /// Kilobyte-seconds of storage accrued up to `updated`
        pub kb_seconds: u64,
        /// Byte-seconds below one kilobyte-second, carried forward
        pub carry: u32,
        pub updated: u32,
        /// When the account first kept anything
        pub since: u32,
        /// Run time of its finished jobs, milliseconds, as providers reported
        pub run_ms: u64,
        /// Jobs finished (complete or failed)
        pub jobs: u32,
    }

    impl Usage {
        /// The figures as they stand at `now`.
        pub fn at(mut self, now: u32) -> Self {
            if now > self.updated {
                let (kb, carry) = crate::accrue(self.bytes, now - self.updated, self.carry);
                self.kb_seconds = self.kb_seconds.saturating_add(kb);
                self.carry = carry;
                self.updated = now;
            }
            self
        }
    }

    /// An account that runs jobs, and the domain to reach it at.
    #[table(name = "ProviderTable", index = 3)]
    #[derive(Default, SimpleObject, Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Provider {
        #[primary_key]
        pub account: AccountNumber,
        pub domain: String,
        /// A directory of tools the provider offers to jobs (compilers and
        /// what they need); empty for none
        pub tools: String,
        pub tools_size: u64,
    }

    #[table(name = "JobTable", index = 4)]
    #[derive(Default, SimpleObject, Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Job {
        #[primary_key]
        pub id: u64,
        pub account: AccountNumber,
        pub provider: AccountNumber,

        // What to run
        pub wasm: String,
        pub args: Vec<String>,
        pub env: Vec<String>,
        pub root: String,
        pub keep: Vec<String>,
        pub memory: u64,
        pub mounts: Vec<crate::Mount>,
        pub job_hash: String,

        // The reservation
        pub max_run_ms: u64,
        pub max_growth: u64,
        pub max_gas: Option<u64>,
        pub created: u32,
        pub expires: u32,

        /// 0 pending, 1 complete, 2 failed, 3 cancelled
        pub state: u8,

        // What the provider reported
        /// exited, trapped, time-limit, over-storage, out-of-gas, refused
        pub status: String,
        pub exit_code: i32,
        pub output_root: String,
        pub output_size: u64,
        pub console_hash: String,
        pub result_hash: String,
        pub run_ms: u64,
        pub growth: u64,
        pub gas_used: Option<u64>,
        pub completed: u32,
        /// Unused: a job's output stays with the job until the account
        /// saves from it. Kept so the record's layout does not change.
        pub applied: bool,
    }

    impl Job {
        #[secondary_key(1)]
        fn by_account(&self) -> (AccountNumber, u64) {
            (self.account, self.id)
        }

        /// A provider's queue: its pending jobs, oldest first.
        #[secondary_key(2)]
        fn by_provider(&self) -> (AccountNumber, u8, u64) {
            (self.provider, self.state, self.id)
        }
    }

    #[table(name = "CounterTable", index = 5)]
    #[derive(Default, Debug, Clone, psio::PsszPack, psio::PsszUnpack, psio::PsszView, psio::ToPsszSchema, psio::JsonText, psio::Serde)]
    pub struct Counter {
        pub next_job: u64,
    }
    impl Counter {
        #[primary_key]
        fn pk(&self) {}
    }
}

#[psibase::service(name = "ipfs", tables = "tables")]
#[allow(non_snake_case)]
pub mod service {
    use crate::tables::*;
    use crate::{JobSpec, ResultSpec, CANCELLED, COMPLETE, FAILED, PENDING};
    use psibase::services::transact::Wrapper as Transact;
    use psibase::*;

    fn check(condition: bool, message: &str) {
        if !condition {
            abort_message(message);
        }
    }

    fn now() -> u32 {
        Transact::call()
            .currentBlock()
            .time
            .floor::<psibase::psio::time::Seconds>()
            .ticks() as u32
    }

    fn usage_of(account: AccountNumber, now: u32) -> Usage {
        UsageTable::new()
            .get_index_pk()
            .get(&account)
            .unwrap_or(Usage {
                account,
                updated: now,
                since: now,
                ..Default::default()
            })
            .at(now)
    }

    /// One more holder of `cid`, which is `size` bytes.
    fn hold(cid: &str, size: u64) {
        if cid.is_empty() {
            return;
        }
        let table = HeldTable::new();
        let mut held = table.get_index_pk().get(&cid.to_string()).unwrap_or(Held {
            cid: cid.to_string(),
            size,
            holders: 0,
        });
        // The first holder says how big it is; a provider that has it
        // refuses it if that is wrong, so later holders must agree.
        check(held.size == size, "this content is held with another size");
        held.holders += 1;
        table.put(&held).unwrap();
    }

    fn unhold(cid: &str) {
        if cid.is_empty() {
            return;
        }
        let table = HeldTable::new();
        if let Some(mut held) = table.get_index_pk().get(&cid.to_string()) {
            held.holders = held.holders.saturating_sub(1);
            if held.holders == 0 {
                table.remove(&held);
            } else {
                table.put(&held).unwrap();
            }
        }
    }

    fn set_home(account: AccountNumber, root: &str, size: u64, now: u32) {
        let homes = HomeTable::new();
        let old = homes.get_index_pk().get(&account);
        if old.as_ref().is_some_and(|h| h.root == root) {
            return;
        }
        // The new one first, so content both share is never without a holder.
        hold(root, size);
        if let Some(old) = &old {
            unhold(&old.root);
        }
        homes
            .put(&Home { account, root: root.to_string(), size, updated: now })
            .unwrap();
        let mut usage = usage_of(account, now);
        usage.bytes = size;
        UsageTable::new().put(&usage).unwrap();
    }

    /// Makes the directory `root`, `size` bytes in all, the sender's home.
    /// An empty `root` gives the home up.
    #[action]
    fn setHome(root: String, size: u64) {
        let account = get_sender();
        if root.is_empty() {
            check(size == 0, "no directory has no size");
        } else {
            check(crate::cid::is_directory_cid(&root), "not the content id of a directory");
            check(size > 0, "a directory has a size");
        }
        set_home(account, &root, size, now());
        Wrapper::emit().history().homeSet(account, root, size);
    }

    /// Says where jobs addressed to the sender are brought to be run, and
    /// where their results are fetched: a domain name.
    #[action]
    fn setDomain(domain: String) {
        check(
            !domain.is_empty()
                && domain.len() <= 253
                && domain
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'.' || b == b'-' || b == b':'),
            "not a domain name",
        );
        let table = ProviderTable::new();
        let mut row = table.get_index_pk().get(&get_sender()).unwrap_or_default();
        row.account = get_sender();
        row.domain = domain;
        table.put(&row).unwrap();
    }

    /// Offers the directory `root` (`size` bytes in all) as the sender's
    /// tools: programs and what they need, for jobs to run and mount. An
    /// empty `root` withdraws it.
    #[action]
    fn setTools(root: String, size: u64) {
        let table = ProviderTable::new();
        let Some(mut row) = table.get_index_pk().get(&get_sender()) else {
            abort_message("say where you are reached first (setDomain)");
        };
        if root.is_empty() {
            check(size == 0, "no directory has no size");
        } else {
            check(crate::cid::is_directory_cid(&root), "not the content id of a directory");
            check(size > 0, "a directory has a size");
        }
        if row.tools != root {
            hold(&root, size);
            unhold(&row.tools);
            row.tools = root;
            row.tools_size = size;
            table.put(&row).unwrap();
        }
    }

    /// Reserves a run of `job` with `provider`, within `budget`. `sizes`
    /// are the sizes of the job's program, input directory and mounts,
    /// stated as for a home. Returns the job's number.
    #[action]
    fn reserve(provider: AccountNumber, job: JobSpec, sizes: crate::Sizes, budget: crate::Budget) -> u64 {
        let JobSpec { wasm, args, env, root, keep, memory, mounts } = job;
        let (wasm_size, root_size) = (sizes.wasm, sizes.root);
        check(
            mounts.len() <= crate::MAX_MOUNTS && sizes.mounts.len() == mounts.len(),
            "too many mounts, or their sizes do not match",
        );
        for (i, mount) in mounts.iter().enumerate() {
            check(
                mount.path.len() > 1
                    && mount.path.len() <= 64
                    && mount.path.starts_with('/')
                    && !mount.path.ends_with('/')
                    && !mount.path.contains("//")
                    && mount.path.split('/').all(|part| part != "." && part != "..")
                    && mount.path.bytes().all(|b| b.is_ascii_graphic()),
                "a mount's path is absolute and plain",
            );
            check(
                mounts[..i].iter().all(|other| other.path != mount.path),
                "two mounts at the same path",
            );
            check(crate::cid::is_directory_cid(&mount.root), "a mount is not the content id of a directory");
            check(sizes.mounts[i] > 0, "a directory has a size");
        }
        let crate::Budget { max_run_ms, max_growth, max_gas, wait_seconds } = budget;
        let account = get_sender();
        check(
            ProviderTable::new().get_index_pk().get(&provider).is_some(),
            "that account does not run jobs",
        );
        check(crate::cid::is_file_cid(&wasm), "wasm is not the content id of a file");
        check(wasm_size > 0, "a program has a size");
        if root.is_empty() {
            check(root_size == 0, "no directory has no size");
        } else {
            check(crate::cid::is_directory_cid(&root), "root is not the content id of a directory");
            check(root_size > 0, "a directory has a size");
        }
        let strings = args.len() + env.len() + keep.len();
        let text: usize = args.iter().chain(&env).chain(&keep).map(|s| s.len() + 1).sum();
        check(
            strings <= crate::MAX_JOB_STRINGS && text <= crate::MAX_JOB_TEXT,
            "too many arguments, or too long",
        );
        check(
            args.iter().chain(&env).chain(&keep).all(|s| !s.contains('\0')),
            "arguments cannot contain a zero byte",
        );
        check(
            env.iter().all(|e| e.find('=').is_some_and(|at| at > 0)),
            "environment entries are NAME=VALUE",
        );
        check(memory >= 65536 && memory <= 4 << 30, "memory is between one page and 4 GiB");
        check(max_run_ms > 0 && max_run_ms <= crate::MAX_RUN_MS, "run time is out of range");
        check(
            wait_seconds > 0 && wait_seconds <= crate::MAX_WAIT_SECONDS,
            "the wait is out of range",
        );

        let counters = CounterTable::new();
        let mut counter = counters.get_index_pk().get(&()).unwrap_or_default();
        counter.next_job += 1;
        counters.put(&counter).unwrap();
        let id = counter.next_job;

        hold(&wasm, wasm_size);
        hold(&root, root_size);
        for (mount, size) in mounts.iter().zip(&sizes.mounts) {
            hold(&mount.root, *size);
        }

        let now = now();
        let spec = JobSpec {
            wasm: wasm.clone(),
            args: args.clone(),
            env: env.clone(),
            root: root.clone(),
            keep: keep.clone(),
            memory,
            mounts: mounts.clone(),
        };
        JobTable::new()
            .put(&Job {
                id,
                account,
                provider,
                job_hash: spec.hash(),
                wasm,
                args,
                env,
                root,
                keep,
                memory,
                mounts,
                max_run_ms,
                max_growth,
                max_gas,
                created: now,
                expires: now + wait_seconds,
                state: PENDING,
                ..Default::default()
            })
            .unwrap();
        Wrapper::emit().history().reserved(id, account, provider);
        id
    }

    /// The provider's report of a job. `status` is `exited` for a command
    /// that ended by itself (whatever it returned); anything else is why it
    /// did not, and then nothing it made is kept.
    #[action]
    fn complete(
        id: u64,
        status: String,
        exit_code: i32,
        output_root: String,
        output_size: u64,
        console_hash: String,
        run_ms: u64,
        growth: u64,
        gas_used: Option<u64>,
    ) {
        let jobs = JobTable::new();
        let Some(mut job) = jobs.get_index_pk().get(&id) else {
            abort_message("no such job");
        };
        check(get_sender() == job.provider, "only the job's provider reports it");
        check(job.state == PENDING, "the job is not waiting");
        let now = now();
        check(now <= job.expires, "the job has expired");
        check(
            !status.is_empty() && status.len() <= 32 && status.bytes().all(|b| b.is_ascii_lowercase() || b == b'-'),
            "not a status",
        );
        check(console_hash.len() == 64 && console_hash.bytes().all(|b| b.is_ascii_hexdigit()), "not a console hash");
        // What is billed never exceeds what was reserved.
        check(run_ms <= job.max_run_ms, "more run time than was reserved");

        job.status = status;
        job.exit_code = exit_code;
        job.console_hash = console_hash;
        job.run_ms = run_ms;
        job.gas_used = gas_used;
        job.completed = now;
        if job.status == "exited" {
            check(growth <= job.max_growth, "more storage than was reserved");
            if output_root.is_empty() {
                check(output_size == 0, "no directory has no size");
            } else {
                check(crate::cid::is_directory_cid(&output_root), "not the content id of a directory");
                check(output_size > 0, "a directory has a size");
            }
            hold(&output_root, output_size);
            job.state = COMPLETE;
            job.growth = growth;
            job.output_root = output_root;
            job.output_size = output_size;
            job.result_hash = ResultSpec {
                output_root: job.output_root.clone(),
                exit_code,
                console_hash: job.console_hash.clone(),
            }
            .hash();
            // What the job made stays with the job, held by it. The
            // account's home changes only when the account changes it.
        } else {
            job.state = FAILED;
        }
        jobs.put(&job).unwrap();

        let mut usage = usage_of(job.account, now);
        usage.run_ms = usage.run_ms.saturating_add(run_ms);
        usage.jobs += 1;
        UsageTable::new().put(&usage).unwrap();
        Wrapper::emit().history().completed(id, job.account, job.provider, job.state, run_ms);
    }

    /// Gives up a job that expired without a report.
    #[action]
    fn cancel(id: u64) {
        let jobs = JobTable::new();
        let Some(mut job) = jobs.get_index_pk().get(&id) else {
            abort_message("no such job");
        };
        check(get_sender() == job.account, "not your job");
        check(job.state == PENDING, "the job is not waiting");
        check(now() > job.expires, "the job has not expired yet");
        job.state = CANCELLED;
        job.completed = now();
        jobs.put(&job).unwrap();
    }

    /// Drops a job that is no longer waiting, and with it the job's hold on
    /// its program, its input and its output.
    #[action]
    fn release(id: u64) {
        let jobs = JobTable::new();
        let Some(job) = jobs.get_index_pk().get(&id) else {
            abort_message("no such job");
        };
        check(get_sender() == job.account, "not your job");
        check(job.state != PENDING, "the job is still waiting");
        unhold(&job.wasm);
        unhold(&job.root);
        unhold(&job.output_root);
        for mount in &job.mounts {
            unhold(&mount.root);
        }
        jobs.remove(&job);
    }

    /// The size of `cid` if a home or a job holds it. What a provider asks
    /// before it accepts or keeps content. Only reads, and opens the table
    /// that way: a provider asks from outside a transaction.
    #[action]
    fn heldSize(cid: String) -> Option<u64> {
        HeldTable::read().get_index_pk().get(&cid).map(|h| h.size)
    }

    #[action]
    fn getJob(id: u64) -> Option<Job> {
        JobTable::read().get_index_pk().get(&id)
    }

    /// Up to `limit` of a provider's waiting jobs with numbers above
    /// `after`, oldest first.
    #[action]
    fn waiting(provider: AccountNumber, after: u64, limit: u32) -> Vec<Job> {
        JobTable::read()
            .get_index_by_provider()
            .range((provider, PENDING, after.saturating_add(1))..=(provider, PENDING, u64::MAX))
            .take(limit.min(50) as usize)
            .collect()
    }

    #[action]
    fn getProvider(account: AccountNumber) -> Option<Provider> {
        ProviderTable::read().get_index_pk().get(&account)
    }

    #[event(history)]
    pub fn homeSet(account: AccountNumber, root: String, size: u64) {}

    #[event(history)]
    pub fn reserved(id: u64, account: AccountNumber, provider: AccountNumber) {}

    #[event(history)]
    pub fn completed(id: u64, account: AccountNumber, provider: AccountNumber, state: u8, run_ms: u64) {}

    // Referenced so the constant is part of the interface readers see.
    #[allow(dead_code)]
    const _STATES: [u8; 4] = [PENDING, COMPLETE, FAILED, CANCELLED];
}
