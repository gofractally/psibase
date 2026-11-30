#![allow(non_snake_case)]

use crate::tables::{HeldTable, HomeTable, Job, JobTable, UsageTable};
use crate::Wrapper as Ipfs;
use crate::{Budget, JobSpec, Mount, Sizes, CANCELLED, COMPLETE, FAILED, PENDING};
use psibase::*;

const TOOL: &str = "bafkreib7ogwh5vwiqvyq5xtqqev2zs7sasunzb3ztnetym5bt4beqzrzvi";
const HOME_A: &str = "bafybeigxz24hsfrxlbj3pmcadmigx3pj5gzhfhf6hi6omdconcjlm25awa";
const HOME_B: &str = "bafybeihubjgo7w6yxamj3rdaac6nglgsyibo3kcl4scoaaayi3ztymeubm";
const HOME_C: &str = "bafybeihebldciivgbhw4aodn4eafq2tvnrv245fklgw5j2bag42ied3nnq";
const CONSOLE: &str = "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855";

struct People {
    alice: AccountNumber,
    bob: AccountNumber,
    node: AccountNumber,
}

fn people(chain: &psibase::Chain) -> People {
    let p = People { alice: account!("alice"), bob: account!("bob"), node: account!("node") };
    for who in [p.alice, p.bob, p.node] {
        chain.new_account(who).unwrap();
    }
    Ipfs::push_from(chain, p.node).setDomain("x-ipfs.example.com".into()).get().unwrap();
    p
}

fn held(cid: &str) -> Option<(u64, u32)> {
    HeldTable::with_service(Ipfs::SERVICE)
        .get_index_pk()
        .get(&cid.to_string())
        .map(|h| (h.size, h.holders))
}

fn home(who: AccountNumber) -> String {
    HomeTable::with_service(Ipfs::SERVICE).get_index_pk().get(&who).map(|h| h.root).unwrap_or_default()
}

fn usage(who: AccountNumber) -> crate::tables::Usage {
    UsageTable::with_service(Ipfs::SERVICE).get_index_pk().get(&who).unwrap()
}

fn job(id: u64) -> Job {
    JobTable::with_service(Ipfs::SERVICE).get_index_pk().get(&id).unwrap()
}

/// alice reserves `tool count ...` over HOME_A with the node.
fn reserve(chain: &psibase::Chain, p: &People, max_run_ms: u64, max_growth: u64) -> u64 {
    Ipfs::push_from(chain, p.alice)
        .reserve(
            p.node,
            JobSpec {
                wasm: TOOL.into(),
                args: vec!["tool".into(), "count".into(), "/notes/a.txt".into(), "/out/count.txt".into()],
                env: vec!["LANG=C".into()],
                root: HOME_A.into(),
                keep: vec!["out/**".into()],
                memory: 1 << 30,
                mounts: vec![Mount { path: "/sdk".into(), root: HOME_C.into() }],
            },
            Sizes { wasm: 2_000_000, root: 1000, mounts: vec![3000] },
            Budget { max_run_ms, max_growth, max_gas: None, wait_seconds: 3600 },
        )
        .get()
        .unwrap()
}

fn fails<T: std::fmt::Debug>(result: Result<T, psibase::Error>, why: &str) {
    let err = result.unwrap_err();
    assert!(err.to_string().contains(why), "{err}");
}

#[psibase::test_case(packages("Ipfs"))]
fn a_home_is_one_root(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let p = people(&chain);
    Ipfs::push_from(&chain, p.alice).setHome(HOME_A.into(), 1000).get()?;
    assert_eq!(home(p.alice), HOME_A);
    assert_eq!(held(HOME_A), Some((1000, 1)));
    assert_eq!(usage(p.alice).bytes, 1000);
    assert_eq!(Ipfs::push(&chain).heldSize(HOME_A.into()).get()?, Some(1000));

    // Another account with the same directory: one thing held twice
    Ipfs::push_from(&chain, p.bob).setHome(HOME_A.into(), 1000).get()?;
    assert_eq!(held(HOME_A), Some((1000, 2)));
    // The size of content is what its first holder said
    fails(Ipfs::push_from(&chain, p.bob).setHome(HOME_B.into(), 5).get().and_then(|_| {
        Ipfs::push_from(&chain, p.alice).setHome(HOME_B.into(), 6).get()
    }), "held with another size");

    // Moving on releases the old root; giving the home up releases it all
    Ipfs::push_from(&chain, p.alice).setHome(HOME_C.into(), 3000).get()?;
    assert_eq!(held(HOME_A), None);
    assert_eq!(usage(p.alice).bytes, 3000);
    Ipfs::push_from(&chain, p.alice).setHome("".into(), 0).get()?;
    assert_eq!(held(HOME_C), None);
    assert_eq!(usage(p.alice).bytes, 0);

    fails(Ipfs::push_from(&chain, p.alice).setHome(TOOL.into(), 5).get(), "not the content id of a directory");
    fails(Ipfs::push_from(&chain, p.alice).setHome(HOME_A.into(), 0).get(), "has a size");
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn a_job_from_reservation_to_result(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let p = people(&chain);
    Ipfs::push_from(&chain, p.alice).setHome(HOME_A.into(), 1000).get()?;
    let id = reserve(&chain, &p, 5000, 1 << 20);
    let j = job(id);
    assert_eq!((j.state, j.account, j.provider), (PENDING, p.alice, p.node));
    assert_eq!(j.job_hash.len(), 64);
    // The job holds its program, its input and what it mounts
    assert_eq!(held(TOOL), Some((2_000_000, 1)));
    assert_eq!(held(HOME_C), Some((3000, 1)));
    assert_eq!(held(HOME_A), Some((1000, 2)));
    // It is in the provider's queue, and nobody else's
    let waiting = Ipfs::push(&chain).waiting(p.node, 0, 10).get()?;
    assert_eq!(waiting.iter().map(|j| j.id).collect::<Vec<_>>(), vec![id]);
    assert!(Ipfs::push(&chain).waiting(p.bob, 0, 10).get()?.is_empty());
    assert!(Ipfs::push(&chain).waiting(p.node, id, 10).get()?.is_empty());

    // Only the provider reports it
    let report = |who| {
        Ipfs::push_from(&chain, who)
            .complete(id, "exited".into(), 0, HOME_B.into(), 1300, CONSOLE.into(), 1200, 300, None)
            .get()
    };
    fails(report(p.alice), "only the job's provider");
    fails(report(p.bob), "only the job's provider");
    report(p.node)?;

    let j = job(id);
    assert_eq!((j.state, j.status.as_str(), j.run_ms, j.growth), (COMPLETE, "exited", 1200, 300));
    assert_eq!(j.result_hash.len(), 64);
    // What the job made stays with the job; the home is as it was
    assert_eq!(home(p.alice), HOME_A);
    assert_eq!(held(HOME_B), Some((1300, 1)));
    assert_eq!(held(HOME_A), Some((1000, 2)));
    let u = usage(p.alice);
    assert_eq!((u.bytes, u.run_ms, u.jobs), (1000, 1200, 1));
    // The account saves from the output by making it (or part of it) its home
    Ipfs::push_from(&chain, p.alice).setHome(HOME_B.into(), 1300).get()?;
    assert_eq!(held(HOME_B), Some((1300, 2)));
    assert_eq!(held(HOME_A), Some((1000, 1)));
    assert!(Ipfs::push(&chain).waiting(p.node, 0, 10).get()?.is_empty());
    fails(report(p.node), "not waiting");

    // Dropping the job lets go of what only it held
    fails(Ipfs::push_from(&chain, p.bob).release(id).get(), "not your job");
    Ipfs::push_from(&chain, p.alice).release(id).get()?;
    assert_eq!(held(HOME_A), None);
    assert_eq!(held(TOOL), None);
    assert_eq!(held(HOME_C), None);
    assert_eq!(held(HOME_B), Some((1300, 1)));
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn the_same_job_has_the_same_hash(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let p = people(&chain);
    let first = reserve(&chain, &p, 5000, 1 << 20);
    // The budget is not part of what is computed
    let second = reserve(&chain, &p, 9000, 5);
    assert_eq!(job(first).job_hash, job(second).job_hash);
    let other = Ipfs::push_from(&chain, p.alice)
        .reserve(
            p.node,
            JobSpec { wasm: TOOL.into(), args: vec!["tool".into(), "fail".into()], env: vec![],
                      root: HOME_A.into(), keep: vec![], memory: 1 << 30, mounts: vec![] },
            Sizes { wasm: 2_000_000, root: 1000, mounts: vec![] },
            Budget { max_run_ms: 5000, max_growth: 0, max_gas: None, wait_seconds: 3600 },
        )
        .get()?;
    assert_ne!(job(first).job_hash, job(other).job_hash);
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn a_home_that_moved_is_left_alone(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let p = people(&chain);
    Ipfs::push_from(&chain, p.alice).setHome(HOME_A.into(), 1000).get()?;
    let id = reserve(&chain, &p, 5000, 1 << 20);
    // alice changes her home while the job waits; the job keeps its input
    Ipfs::push_from(&chain, p.alice).setHome(HOME_C.into(), 3000).get()?;
    assert_eq!(held(HOME_A), Some((1000, 1)));
    Ipfs::push_from(&chain, p.node)
        .complete(id, "exited".into(), 0, HOME_B.into(), 1300, CONSOLE.into(), 10, 300, None)
        .get()?;
    assert_eq!(home(p.alice), HOME_C);
    // The output is held by the job, for her to apply
    assert_eq!(held(HOME_B), Some((1300, 1)));
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn budgets_are_caps(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let p = people(&chain);
    let id = reserve(&chain, &p, 5000, 100);
    let report = |status: &str, run_ms, growth| {
        Ipfs::push_from(&chain, p.node)
            .complete(id, status.into(), 0, HOME_B.into(), 1300, CONSOLE.into(), run_ms, growth, None)
            .get()
    };
    fails(report("exited", 5001, 50), "more run time than was reserved");
    fails(report("exited", 100, 101), "more storage than was reserved");
    // A run that was stopped is billed and keeps nothing
    report("time-limit", 5000, 0)?;
    let j = job(id);
    assert_eq!((j.state, j.output_root.as_str()), (FAILED, ""));
    assert_eq!(held(HOME_B), None);
    assert_eq!(usage(p.alice).run_ms, 5000);
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn an_expired_job_is_cancelled_not_completed(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let p = people(&chain);
    let id = reserve(&chain, &p, 5000, 100);
    fails(Ipfs::push_from(&chain, p.alice).cancel(id).get(), "has not expired");
    fails(Ipfs::push_from(&chain, p.alice).release(id).get(), "still waiting");
    chain.start_block_after(Seconds::from_ticks(3601).into());
    fails(
        Ipfs::push_from(&chain, p.node)
            .complete(id, "exited".into(), 0, HOME_B.into(), 1300, CONSOLE.into(), 10, 10, None)
            .get(),
        "expired",
    );
    fails(Ipfs::push_from(&chain, p.bob).cancel(id).get(), "not your job");
    Ipfs::push_from(&chain, p.alice).cancel(id).get()?;
    assert_eq!(job(id).state, CANCELLED);
    Ipfs::push_from(&chain, p.alice).release(id).get()?;
    assert_eq!(held(TOOL), None);
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn refuses_bad_reservations(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let p = people(&chain);
    let try_it = |provider, wasm: &str, env: Vec<String>, memory, max_run_ms, wait| {
        Ipfs::push_from(&chain, p.alice)
            .reserve(
                provider,
                JobSpec { wasm: wasm.into(), args: vec!["x".into()], env, root: HOME_A.into(), keep: vec![], memory, mounts: vec![] },
                Sizes { wasm: 10, root: 1000, mounts: vec![] },
                Budget { max_run_ms, max_growth: 0, max_gas: None, wait_seconds: wait },
            )
            .get()
    };
    fails(try_it(p.bob, TOOL, vec![], 1 << 30, 1000, 60), "does not run jobs");
    fails(try_it(p.node, "nonsense", vec![], 1 << 30, 1000, 60), "not the content id of a file");
    fails(try_it(p.node, TOOL, vec!["NOVALUE".into()], 1 << 30, 1000, 60), "NAME=VALUE");
    fails(try_it(p.node, TOOL, vec![], 1, 1000, 60), "memory");
    fails(try_it(p.node, TOOL, vec![], 1 << 30, crate::MAX_RUN_MS + 1, 60), "run time");
    fails(try_it(p.node, TOOL, vec![], 1 << 30, 1000, 0), "wait");
    fails(Ipfs::push_from(&chain, p.node).setDomain("Not A Domain".into()).get(), "not a domain");
    let mounted = |path: &str, sizes: Vec<u64>| {
        Ipfs::push_from(&chain, p.alice)
            .reserve(
                p.node,
                JobSpec { wasm: TOOL.into(), args: vec![], env: vec![], root: HOME_A.into(), keep: vec![], memory: 1 << 30,
                          mounts: vec![Mount { path: path.into(), root: HOME_C.into() }] },
                Sizes { wasm: 10, root: 1000, mounts: sizes },
                Budget { max_run_ms: 1000, max_growth: 0, max_gas: None, wait_seconds: 60 },
            )
            .get()
    };
    fails(mounted("sdk", vec![5]), "absolute and plain");
    fails(mounted("/sdk/../etc", vec![5]), "absolute and plain");
    fails(mounted("/", vec![5]), "absolute and plain");
    fails(mounted("/sdk", vec![]), "sizes do not match");
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn a_provider_offers_tools(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let p = people(&chain);
    fails(Ipfs::push_from(&chain, p.bob).setTools(HOME_C.into(), 3000).get(), "setDomain");
    Ipfs::push_from(&chain, p.node).setTools(HOME_C.into(), 3000).get()?;
    assert_eq!(held(HOME_C), Some((3000, 1)));
    let row = Ipfs::push(&chain).getProvider(p.node).get()?.unwrap();
    assert_eq!((row.domain.as_str(), row.tools.as_str()), ("x-ipfs.example.com", HOME_C));
    // Changing the domain keeps the tools; withdrawing them lets go
    Ipfs::push_from(&chain, p.node).setDomain("other.example.com".into()).get()?;
    assert_eq!(Ipfs::push(&chain).getProvider(p.node).get()?.unwrap().tools, HOME_C);
    Ipfs::push_from(&chain, p.node).setTools("".into(), 0).get()?;
    assert_eq!(held(HOME_C), None);
    Ok(())
}

#[psibase::test_case(packages("Ipfs"))]
fn storage_time_accrues_by_block_time(chain: psibase::Chain) -> Result<(), psibase::Error> {
    let p = people(&chain);
    Ipfs::push_from(&chain, p.alice).setHome(HOME_A.into(), 50_000_000).get()?;
    let before = usage(p.alice);
    assert_eq!(before.kb_seconds, 0);
    chain.start_block_after(Seconds::from_ticks(10).into());
    let stored = usage(p.alice);
    assert_eq!(stored.clone().at(stored.updated + 10).kb_seconds, 500_000);
    Ipfs::push_from(&chain, p.alice).setHome("".into(), 0).get()?;
    let after = usage(p.alice);
    let seconds = (after.updated - before.updated) as u64;
    assert!(seconds >= 10, "{seconds}");
    assert_eq!(after.kb_seconds, 50_000 * seconds);
    assert_eq!(after.clone().at(after.updated + 1000).kb_seconds, after.kb_seconds);
    Ok(())
}
