// The page's state: who is signed in, what is being hashed, how fast, what
// was found and what was paid. The miner hashes; the plugin does all that
// touches the chain.
import type { ClientPluginState } from "@psibase/common-lib";

import { useCallback, useEffect, useRef, useState } from "react";

import { type MiningPlugin, type Work, collect, readWork, submit, why } from "@/lib/plugin";
import type { GpuMiner } from "@/miner/gpu";
import { expectedHashes, headerFor } from "@/miner/header";
import { type Engine, Miner, graphicsAgrees } from "@/miner/miner";

export type Found = { hash: Uint8Array; state: "sent" | "waiting" | "paid" | "gone" | "refused"; amount: bigint; note?: string };

export type Phase = "idle" | "starting" | "mining" | "paused" | "not-started";

/** How often the chain is asked for the newest block, and proofs collected. */
const TICK_MS = 3000;
/**
 * The most proofs that wait to be sent. A proof is one transaction, about
 * one a second; at an easy target many threads find them faster than
 * that. Those that wait longest go stale first (the block they commit to
 * ages past the freshness limit), so of more than this the oldest are
 * dropped.
 */
const MAX_LINE = 16;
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
    /**
     * WHAT THE PERSON LAST ASKED FOR, as a number: one more at every Start,
     * Stop, pause and resume, and when the page goes away. Whatever was
     * waiting on the chain when it changed (the work Start reads, the
     * newest block the timer reads) looks at it when the answer comes, and
     * does nothing if it is no longer the same: a Stop is not undone by an
     * answer that was on its way.
     */
    const asked = useRef(0);
    /** One more at every change of session: what an answer says of the old one is not shown in the new. */
    const session = useRef(0);
    const gpu = useRef<GpuMiner | undefined>(undefined);
    /**
     * Whether the browser draws this page. False in the dock when another
     * app is in front: the dock keeps this page's frame and does not
     * display it, and `document.hidden` stays false in such a frame.
     */
    const drawn = useRef(true);
    /** THE PAGE IS NOT SEEN: its tab is hidden, or its frame is not drawn. */
    const unseen = () => document.hidden || !drawn.current;

    const update = useCallback((next: Found[]) => {
        foundRef.current = next;
        setFound(next);
    }, []);

    /**
     * THE LINE OF PROOFS FOUND AND NOT YET SENT, which is the page's own:
     * one `submit` is with the plugin at a time, and the rest wait HERE,
     * where Stop can drop them. (Handed to the plugin all at once they
     * waited in its line instead, one transaction after another for many
     * seconds after Stop, with the next Start's reading of the work behind
     * them.)
     */
    const line = useRef<{ header: Uint8Array; blockId: Uint8Array }[]>([]);
    const sending = useRef(false);
    const send = () => {
        if (sending.current) return;
        const next = line.current.shift();
        if (!next) return;
        sending.current = true;
        const whose = session.current;
        void (async () => {
            try {
                const hash = await submit(plugin, next.header, next.blockId);
                if (whose === session.current) update([{ hash, state: "waiting", amount: 0n }, ...foundRef.current]);
            } catch (error) {
                // A proof the chain did not take (its block had aged, or the target moved on) is said, and mining goes on.
                if (whose === session.current) update([{ hash: next.header.slice(0, 32), state: "refused", amount: 0n, note: why(error) }, ...foundRef.current]);
            } finally {
                sending.current = false;
                send();
            }
        })();
    };

    const miner = useRef<Miner | null>(null);
    if (!miner.current) {
        miner.current = new Miner({
            hashes: (count) => {
                counted.current.push({ at: performance.now(), count });
                setTotal((n) => n + count);
            },
            found: (id, header) => {
                // (The miner drops what a stopped run found; and nothing is sent when mining is not wanted.)
                if (!wanted.current) return;
                const job = jobs.current.get(id);
                if (!job) return;
                line.current.push({ header, blockId: job.blockId });
                if (line.current.length > MAX_LINE) line.current.splice(0, line.current.length - MAX_LINE);
                send();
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

    /**
     * STOP. When this returns every background thread is terminated and
     * nothing of the miner is left to run (`Miner.stop`); the two timers
     * below end with the phase; and an answer of the chain that was on its
     * way starts nothing (`asked`). A proof found by a batch that was
     * running is dropped, not sent, and so are the proofs that waited to
     * be sent. The ONE proof that was being sent stays sent (a transaction
     * cannot be called back): it is shown, and collected when mining is
     * started again.
     */
    const stop = useCallback(() => {
        asked.current++;
        wanted.current = false;
        line.current = [];
        miner.current!.stop();
        counted.current = [];
        setRate(0);
        setPhase("idle");
    }, []);

    /** THE ONE PRESS. Nothing runs before it. */
    const start = useCallback(async () => {
        if (!user) return;
        const turn = ++asked.current;
        setFailure(null);
        setPhase("starting");
        try {
            const next = await readWork(plugin);
            // (Stop was pressed while the work was read: stopped it stays.)
            if (turn !== asked.current) return;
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
            if (turn !== asked.current) return;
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

    // The rate, each second WHILE MINING: no timer before Start, after Stop or while paused.
    useEffect(() => {
        if (phase !== "mining") return;
        const timer = setInterval(() => {
            const now = performance.now();
            counted.current = counted.current.filter((c) => now - c.at <= RATE_SECONDS * 1000);
            const span = counted.current.length ? Math.max(1, (now - counted.current[0]!.at) / 1000) : 1;
            setRate(counted.current.reduce((sum, c) => sum + c.count, 0) / Math.min(span, RATE_SECONDS));
        }, 1000);
        return () => clearInterval(timer);
    }, [phase]);

    // The chain, every few seconds while mining is wanted: the work (while mining), and what can be collected
    // (also while paused: those proofs were sent). After Stop there is no such timer.
    useEffect(() => {
        if (phase !== "mining" && phase !== "paused") return;
        let busy = false;
        const timer = setInterval(() => {
            if (busy) return;
            busy = true;
            const turn = asked.current;
            const whose = session.current;
            void (async () => {
                try {
                    // WHILE PAUSED THE WORK IS NOT READ: reading it is what sends the account's `note`
                    // transaction when the newest block noted is getting old, and nobody hashes for it.
                    if (phase === "mining") {
                        const next = await readWork(plugin);
                        // (Stopped or paused while the chain was asked: its answer starts nothing.)
                        if (turn !== asked.current) return;
                        const held = current.current;
                        // A NEW COMMITMENT when the plugin answers another block (it has the newest one noted before
                        // the old one is half way to the freshness limit), and a new target with a new window.
                        const same = held && next.blockId.every((b, i) => b === held.blockId[i]) && next.target.every((b, i) => b === held.target[i]);
                        if (next.started && next.blockNum > 0 && !same) {
                            const job = give(next);
                            if (miner.current!.running) miner.current!.setJob(job);
                            else if (wanted.current && (!unseen() || settings.current.keepGoing)) run();
                        }
                    }
                    // The oldest first: they are the first whose window closes.
                    const open = foundRef.current.filter((f) => f.state === "waiting").slice(-8);
                    if (open.length) {
                        const results = await collect(
                            plugin,
                            open.map((f) => f.hash),
                        );
                        // (A collection that was on its way when mining was stopped did happen: it is shown. Another session's is not.)
                        if (whose !== session.current) return;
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
                    if (turn === asked.current) setFailure(null);
                } catch (error) {
                    if (turn === asked.current) setFailure(why(error));
                } finally {
                    busy = false;
                }
            })();
        }, TICK_MS);
        return () => clearInterval(timer);
    }, [plugin, phase, give, update, run]);

    // NOT SEEN (the tab hidden, or in the dock another app in front): the miner stops as Stop stops it (every thread terminated, what a running batch finds dropped, no
    // rate timer, the work not read), unless the person chose to keep going; and starts again, ON WORK READ ANEW,
    // when the page is seen.
    useEffect(() => {
        const seen = () => {
            if (!wanted.current) return;
            if (unseen() && !settings.current.keepGoing) {
                asked.current++;
                line.current = [];
                miner.current!.stop();
                counted.current = [];
                setRate(0);
                setPhase("paused");
            } else if (!unseen() && !miner.current!.running) {
                const turn = ++asked.current;
                setPhase("mining");
                void (async () => {
                    try {
                        const next = await readWork(plugin);
                        if (turn !== asked.current) return;
                        if (next.started && next.blockNum > 0) {
                            give(next);
                            run();
                        }
                    } catch (error) {
                        if (turn === asked.current) setFailure(why(error));
                    }
                })();
            }
        };
        document.addEventListener("visibilitychange", seen);
        // (The whole page is watched: at the top of a tab it is always drawn; in a frame, while the frame is displayed.)
        const watch =
            typeof IntersectionObserver === "undefined"
                ? undefined
                : new IntersectionObserver((entries) => {
                      const now = entries[entries.length - 1]?.isIntersecting;
                      if (now === undefined || now === drawn.current) return;
                      drawn.current = now;
                      seen();
                  });
        watch?.observe(document.documentElement);
        return () => {
            document.removeEventListener("visibilitychange", seen);
            watch?.disconnect();
        };
    }, [plugin, give, run]);

    // Another account, or nobody: everything stops, and what was found is the other account's.
    useEffect(() => {
        const stops = [
            plugin.onState(setState),
            plugin.onSession(() => {
                session.current++;
                stop();
                jobs.current.clear();
                current.current = null;
                setWork(null);
                update([]);
                setPaid(0n);
                setTotal(0);
            }),
        ];
        return () => {
            stops.forEach((s) => s());
            // The page goes away: as Stop.
            asked.current++;
            wanted.current = false;
            line.current = [];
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
