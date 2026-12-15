// The page's state: who is signed in, what is being hashed, how fast, what
// was found and what was paid. The miner hashes; the plugin does all that
// touches the chain.
import { type ClientPluginState, dock } from "@psibase/common-lib";

import { useCallback, useEffect, useRef, useState } from "react";

import { oneAtATime } from "@/lib/one-at-a-time";
import { type MiningPlugin, type Work, collect, readWork, submit, why } from "@/lib/plugin";
import { pauseWhileHidden } from "@/lib/shown";
import type { GpuMiner } from "@/miner/gpu";
import { expectedHashes, headerFor } from "@/miner/header";
import { type Engine, Miner, graphicsAgrees } from "@/miner/miner";

export type Found = { hash: Uint8Array; state: "sent" | "waiting" | "paid" | "gone" | "refused" | "dropped"; amount: bigint; note?: string };

export type Counts = { found: number; sent: number; taken: number; refused: number; dropped: number; landed: { age: number; ms: number; taken: boolean }[] };

export type Phase = "idle" | "starting" | "mining" | "paused" | "not-started";

/** How often the chain is asked for the newest block, and proofs collected. */
const TICK_MS = 3000;
/** The rate is of the last this many seconds. */
const RATE_SECONDS = 5;

export type Graphics = { state: "unknown" } | { state: "none"; why: string } | { state: "ready"; adapter: string } | { state: "wrong"; adapter: string; why: string };

export const useMiner = (plugin: MiningPlugin) => {
    const [state, setState] = useState<ClientPluginState>(() => plugin.state());
    const [phase, setPhase] = useState<Phase>("idle");
    const [work, setWork] = useState<Work | null>(null);
    const [rate, setRate] = useState(0);
    const [total, setTotal] = useState(0);
    const [found, setFound] = useState<Found[]>([]);
    const [paid, setPaid] = useState(0n);
    /** Proofs found and not sent, because a newer one took their place while another was being sent. */
    const [notSent, setUnsent] = useState(0);
    const [failure, setFailure] = useState<string | null>(null);
    const [threads, setThreads] = useState(() => Math.max(1, Math.min(4, (navigator.hardwareConcurrency || 2) - 1)));
    const [effort, setEffort] = useState(0.5);
    const [engine, setEngine] = useState<Engine>("threads");
    const [keepGoing, setKeepGoing] = useState(false);
    const [graphics, setGraphics] = useState<Graphics>({ state: "unknown" });

    const user = state.status === "starting" ? undefined : state.user;

    /** The jobs given out: which block each header commits to. */
    const jobs = useRef(new Map<number, Work>());
    const jobId = useRef(0);
    const current = useRef<Work | null>(null);
    const counted = useRef<{ at: number; count: number }[]>([]);
    const foundRef = useRef<Found[]>([]);
    const settings = useRef({ threads, effort, engine, keepGoing });
    settings.current = { threads, effort, engine, keepGoing };
    const wanted = useRef(false);
    const gpu = useRef<GpuMiner | undefined>(undefined);

    const update = useCallback((next: Found[]) => {
        foundRef.current = next;
        setFound(next);
    }, []);

    // WHAT BECAME OF EVERY PROOF, counted since the page was opened (the list a person sees holds the newest
    // few): found by the miner, sent to the chain, taken or refused by it, dropped unsent. And for each one that
    // was sent, how old its block was, in blocks, when the chain answered, and how long the sending took. For a
    // walk to read (`window.__mining`); nothing is decided by it.
    const counts = useRef<Counts>({ found: 0, sent: 0, taken: 0, refused: 0, dropped: 0, landed: [] }).current;
    useEffect(() => {
        (window as unknown as { __mining?: Counts }).__mining = counts;
    }, [counts]);
    /** How many blocks behind the newest block the page knows of a job's block is. */
    const ageOf = (job: Work) => Math.max(0, (current.current?.blockNum ?? job.blockNum) - job.blockNum);

    // ONE PROOF IS SENT AT A TIME, the newest found meanwhile waits, and one that is late is not sent
    // (lib/one-at-a-time.ts says why).
    const line = useRef(
        oneAtATime<{ header: Uint8Array; job: Work }>({
            // LATE: its block is more than half the freshness limit behind the newest the page knows.
            late: ({ job }) => ageOf(job) > Math.floor((job.freshThrough - job.blockNum) / 2),
            dropped: ({ header }, why) => {
                counts.dropped += 1;
                // (One let go because a newer was found is counted, and not listed one by one.)
                if (why === "replaced") setUnsent((n) => n + 1);
                else update([{ hash: header.slice(0, 32), state: "dropped", amount: 0n }, ...foundRef.current]);
            },
            send: async ({ header, job }) => {
                counts.sent += 1;
                const began = performance.now();
                try {
                    const hash = await submit(plugin, header, job.blockId);
                    counts.taken += 1;
                    counts.landed.push({ age: ageOf(job), ms: Math.round(performance.now() - began), taken: true });
                    update([{ hash, state: "waiting", amount: 0n }, ...foundRef.current]);
                } catch (error) {
                    // A proof the chain did not take (the target moved on, say) is said, and mining goes on.
                    counts.refused += 1;
                    counts.landed.push({ age: ageOf(job), ms: Math.round(performance.now() - began), taken: false });
                    update([{ hash: header.slice(0, 32), state: "refused", amount: 0n, note: why(error) }, ...foundRef.current]);
                }
            },
        }),
    ).current;

    const miner = useRef<Miner | null>(null);
    if (!miner.current) {
        miner.current = new Miner({
            hashes: (count) => {
                counted.current.push({ at: performance.now(), count });
                setTotal((n) => n + count);
            },
            found: (id, header) => {
                const job = jobs.current.get(id);
                if (!job) return;
                counts.found += 1;
                line.found({ header, job });
            },
            failed: (reason) => setFailure(reason),
        });
    }

    const give = useCallback((next: Work) => {
        const id = ++jobId.current;
        jobs.current.set(id, next);
        // Jobs older than the two newest can no longer be hashed for.
        for (const old of jobs.current.keys()) if (old < id - 8) jobs.current.delete(old);
        current.current = next;
        setWork(next);
        return { id, header: headerFor(next.commitment), target: next.target };
    }, []);

    const run = useCallback(() => {
        const job = current.current;
        if (!job) return;
        const s = settings.current;
        const engine: Engine = s.engine === "gpu" && gpu.current ? "gpu" : "threads";
        miner.current!.start({ engine, threads: s.threads, effort: s.effort }, { id: jobId.current, header: headerFor(job.commitment), target: job.target });
    }, []);

    const stop = useCallback(() => {
        wanted.current = false;
        miner.current!.stop();
        counted.current = [];
        setRate(0);
        setPhase("idle");
    }, []);

    /** THE ONE PRESS. Nothing runs before it. */
    const start = useCallback(async () => {
        if (!user) return;
        setFailure(null);
        setPhase("starting");
        try {
            const next = await readWork(plugin);
            if (!next.started) {
                setWork(null);
                setPhase("not-started");
                return;
            }
            wanted.current = true;
            // (A block number of 0: the service has noted no block yet; the next reading has one.)
            if (next.blockNum > 0) {
                give(next);
                run();
            }
            setPhase("mining");
        } catch (error) {
            setFailure(why(error));
            setPhase("idle");
        }
    }, [plugin, user, give, run]);

    // What the browser offers to compute on: asked once, when the page knows who is signed in. Nothing is hashed by this.
    const looked = useRef(false);
    useEffect(() => {
        if (!user || looked.current) return;
        looked.current = true;
        void (async () => {
            const got = await Miner.graphics();
            if ("scan" in got) {
                const check = await graphicsAgrees(got).catch((error: unknown) => ({ agrees: false, gpu: -1, wasm: -1, error: why(error) }));
                if (check.agrees) {
                    gpu.current = got;
                    miner.current!.useGraphics(got);
                    setGraphics({ state: "ready", adapter: got.adapter });
                    setEngine("gpu");
                } else {
                    setGraphics({ state: "wrong", adapter: got.adapter, why: `its hashes differ from the threads' (${check.gpu} against ${check.wasm})` });
                }
            } else {
                setGraphics({ state: "none", why: got.why ?? "none" });
            }
        })();
    }, [user]);

    // A change of threads or engine starts the miner again on the same job; a change of effort does not.
    useEffect(() => {
        if (miner.current!.running) run();
    }, [threads, engine, run]);
    useEffect(() => {
        miner.current!.setEffort(effort);
    }, [effort]);

    // The rate, each second.
    useEffect(() => {
        const timer = setInterval(() => {
            const now = performance.now();
            counted.current = counted.current.filter((c) => now - c.at <= RATE_SECONDS * 1000);
            const span = counted.current.length ? Math.max(1, (now - counted.current[0]!.at) / 1000) : 1;
            setRate(counted.current.reduce((sum, c) => sum + c.count, 0) / Math.min(span, RATE_SECONDS));
        }, 1000);
        return () => clearInterval(timer);
    }, []);

    // The chain, every few seconds while mining is wanted: the work, and what can be collected.
    useEffect(() => {
        if (phase !== "mining" && phase !== "paused") return;
        let busy = false;
        const timer = setInterval(() => {
            // (Not shown and not told to keep going: nothing is asked of the chain; the next turn after the page
            // is shown again reads it.)
            if (busy || (!dock.visible() && !settings.current.keepGoing)) return;
            busy = true;
            void (async () => {
                try {
                    const next = await readWork(plugin);
                    const held = current.current;
                    // A NEW COMMITMENT when the plugin answers another block (it has the newest one noted before
                    // the old one is half way to the freshness limit), and a new target with a new window.
                    const same = held && next.blockId.every((b, i) => b === held.blockId[i]) && next.target.every((b, i) => b === held.target[i]);
                    if (next.started && next.blockNum > 0 && !same) {
                        const job = give(next);
                        if (miner.current!.running) miner.current!.setJob(job);
                        else if (wanted.current && (dock.visible() || settings.current.keepGoing)) run();
                    }
                    // The oldest first: they are the first whose window closes.
                    const open = foundRef.current.filter((f) => f.state === "waiting").slice(-8);
                    if (open.length) {
                        const results = await collect(
                            plugin,
                            open.map((f) => f.hash),
                        );
                        let gained = 0n;
                        const next = foundRef.current.map((f) => {
                            const r = results.find((r) => r.header.every((b, i) => b === f.hash[i]));
                            if (!r || f.state !== "waiting" || r.state === "waiting") return f;
                            gained += r.amount;
                            return { ...f, state: r.state, amount: r.amount };
                        });
                        update(next);
                        if (gained > 0n) setPaid((p) => p + gained);
                    }
                    setFailure(null);
                } catch (error) {
                    setFailure(why(error));
                } finally {
                    busy = false;
                }
            })();
        }, TICK_MS);
        return () => clearInterval(timer);
    }, [plugin, phase, give, update, run]);

    // NOT SHOWN TO THE PERSON (another tab, or another app in front of this one in the dock): the miner stops,
    // unless the person chose to keep going; and starts again when the page is seen. The dock's word, not the
    // document's (lib/shown.ts).
    useEffect(
        () =>
            pauseWhileHidden(dock, {
                wanted: () => wanted.current,
                keepGoing: () => settings.current.keepGoing,
                running: () => miner.current!.running,
                pause: () => {
                    miner.current!.stop();
                    counted.current = [];
                    setPhase("paused");
                },
                resume: () => {
                    run();
                    setPhase("mining");
                },
            }),
        [run],
    );

    // Another account, or nobody: everything stops, and what was found is the other account's.
    useEffect(() => {
        const stops = [
            plugin.onState(setState),
            plugin.onSession(() => {
                stop();
                jobs.current.clear();
                current.current = null;
                setWork(null);
                update([]);
                line.clear();
                setUnsent(0);
                setPaid(0n);
                setTotal(0);
            }),
        ];
        return () => {
            stops.forEach((s) => s());
            miner.current!.stop();
        };
    }, [plugin, stop, update]);

    const expected = work ? expectedHashes(work.target) : 0;

    return {
        user,
        phase,
        work,
        rate,
        total,
        found,
        notSent,
        paid,
        failure,
        /** Seconds a proof is expected to take at the measured rate; 0: not known. */
        wait: rate > 0 && expected > 0 ? expected / rate : 0,
        expected,
        threads,
        setThreads,
        effort,
        setEffort,
        engine,
        setEngine,
        keepGoing,
        setKeepGoing,
        graphics,
        start,
        stop,
    };
};
