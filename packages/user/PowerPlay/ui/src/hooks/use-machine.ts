// THE PAGE'S STATE: who is signed in, the rounds and the person's own as the plugin answers them, the
// spin under way, and the wins found and not yet taken by the chain.
//
// What comes from the chain comes as the answers of two live queries (lib/live.ts); what goes to it is
// one of the plugin's three intents. The tries are made in a background thread (miner/worker.ts). The
// local points of a spin are this page's own game and are no chain's.
import { useCallback, useEffect, useRef, useState } from "react";

import { type MineData, mineQuery } from "@/generated/mine.pql";
import { type PlayData, playQuery } from "@/generated/play.pql";
import { addCounts, addPoints, keepRate, keptCounts, keptPoints, keptRate } from "@/lib/kept";
import { type Answer, WAITING, watch } from "@/lib/live";
import { type PowerPlayPlugin, u64, why } from "@/lib/plugin";
import { closes, collectable, firstNonce, keptBatch, NOT_CLOSED, ready, roundToMine, windowOf, workOf } from "@/lib/rounds";
import { type Batch, combine, deadline, dueAt, expiry, MIN_WINDOW_MS, sendAt } from "@/miner/batch";
import { fromHex } from "@/miner/bytes";
import { localPayline } from "@/miner/points";
import { MAX_BATCH, practiceWork, type Progress, SETTLE_MS, SPIN_MS, type SpinResult, type Work, type WorkerReply, type WorkerRequest } from "@/miner/spin";

type Phase = "idle" | "preparing" | "mining" | "settling";
type Completion = Extract<WorkerReply, { kind: "complete" }>;

export const NOT_STARTED = "Mining has not been started on this network.";
/** How long a pull waits for the chain's part (the round, the person's number) before it spins locally. */
const TICKET_MS = 4_000;

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

function mine(worker: Worker, request: WorkerRequest, signal: AbortSignal, onProgress: (progress: Progress) => void) {
    return new Promise<Completion>((resolve, reject) => {
        const finish = () => {
            worker.onmessage = null;
            worker.onerror = null;
            signal.removeEventListener("abort", cancel);
            clearTimeout(watchdog);
        };
        const fail = (error: Error) => {
            worker.postMessage("stop");
            finish();
            reject(error);
        };
        const cancel = () => fail(signal.reason);
        const watchdog = setTimeout(() => fail(new Error("The mining worker took too long to respond.")), SPIN_MS + 2_000);
        signal.addEventListener("abort", cancel, { once: true });
        worker.onerror = (event) => fail(new Error(event.message || "The mining worker stopped."));
        worker.onmessage = ({ data }: MessageEvent<WorkerReply>) => {
            if (data.id !== request.id) return;
            if (data.kind === "error") return fail(new Error(data.message));
            onProgress(data);
            if (data.kind === "complete") {
                finish();
                resolve(data);
            }
        };
        worker.postMessage(request);
    });
}

export function useMachine(plugin: PowerPlayPlugin | null, practice = false) {
    const live = practice ? null : plugin;
    const [session, setSession] = useState(() => live?.state());
    const [phase, setPhase] = useState<Phase>("idle");
    const [auto, setAutoState] = useState(false);
    const [work, setWork] = useState<Work | null>(null);
    const [play, setPlay] = useState<Answer<PlayData>>(WAITING);
    const [own, setOwn] = useState<Answer<MineData>>(WAITING);
    const [attempts, setAttempts] = useState(0);
    const [rate, setRate] = useState(0);
    const [strength, setStrength] = useState(0);
    const [accepted, setAccepted] = useState(0);
    const [credits, setCredits] = useState(0);
    const [pending, setPending] = useState<Batch | null>(null);
    const [sending, setSending] = useState(false);
    const [collecting, setCollecting] = useState(false);
    const [tooEarly, setTooEarly] = useState(false);
    const [collected, setCollected] = useState(false);
    const [points, setPoints] = useState(keptPoints);
    /** The tries a second of the last spin that finished, kept for the tab: what "next proof" goes by between spins. */
    const [lastRate, setLastRate] = useState(keptRate);
    const rateNow = useRef(0);
    const [localOnly, setLocalOnly] = useState(practice);
    const [networkIssue, setNetworkIssue] = useState("");
    const [result, setResult] = useState<SpinResult | null>(null);
    const [failure, setFailure] = useState("");
    const account = session?.status === "live" ? (session.user ?? "") : "";

    const active = useRef<AbortController | null>(null);
    const worker = useRef<Worker | null>(null);
    const jobId = useRef(0);
    const autoRequested = useRef(false);
    const nextPull = useRef<ReturnType<typeof setTimeout> | null>(null);
    const submitting = useRef<Promise<void> | null>(null);
    const queue = useRef<Batch | null>(null);
    // The newest answers, for a pull under way; and who waits for the next one.
    const playNow = useRef<Answer<PlayData>>(WAITING);
    const ownNow = useRef<Answer<MineData>>(WAITING);
    const waiters = useRef<(() => void)[]>([]);
    /** The window this page last asked the chain to open. */
    const opened = useRef(0);
    /** For a ticket, the first nonce this page has not tried. */
    const tried = useRef(new Map<string, bigint>());
    /** The account whose kept wins were looked at since it signed in ("": nobody's yet). */
    const restored = useRef("");
    // WINS THAT WAIT ARE KEPT ON THE DEVICE until the chain has taken them, so that a page loaded again
    // loses none: by the plugin, in the host's storage (the plugin's `keep`), never in the page's own.
    // (A failure to keep changes nothing here: they wait in the page as before.)
    const retain = useCallback(
        (batch: Batch | null) => {
            const of = batch ?? queue.current;
            if (live && of && live.state().user === of.work.account) {
                const wins = (batch?.winners ?? []).map((w) => ({ nonce: u64(BigInt(w.nonce)), digest: fromHex(w.digest) }));
                void live.call("keep", { window: of.work.window, since: of.since, wins }).catch(() => undefined);
            }
            queue.current = batch;
            setPending(batch);
        },
        [live],
    );

    const setAuto = useCallback((enabled: boolean) => {
        autoRequested.current = enabled;
        setAutoState(enabled);
        if (!enabled && nextPull.current !== null) {
            clearTimeout(nextPull.current);
            nextPull.current = null;
        }
    }, []);

    const stop = useCallback(() => {
        setAuto(false);
        active.current?.abort();
        active.current = null;
        setPhase("idle");
    }, [setAuto]);

    useEffect(() => {
        // Preload the worker and the miner module, but wait for a pull to start work.
        worker.current = new Worker(new URL("../miner/worker.ts", import.meta.url), { type: "module" });
        const onVisibility = () => {
            if (document.hidden) stop();
        };
        document.addEventListener("visibilitychange", onVisibility);
        window.addEventListener("pagehide", stop);
        const offState = live?.onState(setSession);
        const offSession = live?.onSession((state) => {
            stop();
            setSession(state);
            setWork(null);
            setLocalOnly(!state.user);
            setNetworkIssue("");
            // (What waits stays kept for its account, by the plugin: it is asked for when that account is here.)
            queue.current = null;
            setPending(null);
            restored.current = "";
            opened.current = 0;
            tried.current.clear();
            setAttempts(0);
            setRate(0);
            setStrength(0);
            const kept = keptCounts(state.status === "live" ? (state.user ?? "") : "");
            setAccepted(kept.proofs);
            setCredits(kept.shares);
            setResult(null);
            setFailure("");
        });
        return () => {
            offState?.();
            offSession?.();
            queue.current = null;
            window.removeEventListener("pagehide", stop);
            document.removeEventListener("visibilitychange", onVisibility);
            stop();
            worker.current?.terminate();
            worker.current = null;
        };
    }, [live, stop]);

    // The session's counts of whoever is signed in, as kept for this tab.
    useEffect(() => {
        const kept = keptCounts(account);
        setAccepted(kept.proofs);
        setCredits(kept.shares);
    }, [account]);

    const wake = () => {
        for (const waiter of waiters.current.splice(0)) waiter();
    };

    // What mining runs by and the rounds: asked whoever is signed in, or nobody.
    useEffect(() => {
        const tell = (answer: Answer<PlayData>) => {
            playNow.current = answer;
            setPlay(answer);
            wake();
        };
        if (!live) return tell(WAITING);
        return watch(live, playQuery, {}, tell);
    }, [live]);

    // The person's own: asked while somebody is signed in.
    useEffect(() => {
        const tell = (answer: Answer<MineData>) => {
            ownNow.current = answer;
            setOwn(answer);
            wake();
        };
        if (!live || !account) return tell(WAITING);
        return watch(live, mineQuery, {}, tell);
    }, [live, account]);

    /** What `read` gives once it gives something, waiting for answers of the live queries for at most `ms`. */
    const shown = useCallback(async <T>(read: () => T | undefined, signal: AbortSignal, ms: number): Promise<T | undefined> => {
        const until = Date.now() + ms;
        for (;;) {
            const value = read();
            if (value !== undefined || signal.aborted) return value;
            const left = until - Date.now();
            if (left <= 0) return undefined;
            await new Promise<void>((resolve) => {
                const done = () => {
                    clearTimeout(timer);
                    resolve();
                };
                const timer = setTimeout(done, left);
                waiters.current.push(done);
                signal.addEventListener("abort", done, { once: true });
            });
        }
    }, []);

    /**
     * The work of a live spin for `user`: the newest round that takes wins, opened first if the window
     * of now has none (whoever is first in a window opens it; where it is open the chain does nothing).
     */
    const liveWork = useCallback(
        async (plugin: PowerPlayPlugin, user: string, signal: AbortSignal): Promise<{ work: Work; first: bigint } | null> => {
            const me = await shown(() => {
                const me = ownNow.current.data?.me ?? undefined;
                return me?.account === user ? me : undefined;
            }, signal, 1_500);
            const state = await shown(() => playNow.current.data?.state ?? undefined, signal, 1_500);
            if (!me || !state) {
                const error = ownNow.current.error ?? playNow.current.error;
                if (error) throw new Error(error);
                if (playNow.current.data && !playNow.current.data.state) throw new Error(NOT_STARTED);
                return null;
            }
            const pick = () => roundToMine(playNow.current.data?.latest, Date.now());
            let round = pick();
            const now = windowOf(Date.now(), state.windowSeconds);
            if (round?.window !== now && opened.current !== now) {
                opened.current = now;
                const asked = plugin.call("open", {}).catch((error: unknown) => {
                    opened.current = 0;
                    throw error;
                });
                if (round) asked.catch((error: unknown) => setNetworkIssue(why(error)));
                else {
                    await asked;
                    round = await shown(pick, signal, 1_500);
                }
            }
            if (!round) return null;
            const work = workOf(round, me);
            return { work, first: firstNonce(round, tried.current.get(work.ticket)) };
        },
        [shown],
    );

    // One transaction carries a round's wins. Never send a second while the first is not answered,
    // even if Stop ended the animation.
    const flush = useCallback(async () => {
        if (submitting.current) return submitting.current;
        const batch = queue.current;
        if (!batch || !live || document.hidden) return;
        if (Date.now() >= expiry(batch.work)) {
            retain(null);
            throw new Error("The round closed before its wins were sent. Pull again.");
        }
        const current = live.state();
        if (current.status !== "live" || current.user !== batch.work.account || current.session !== session?.session) {
            retain({ ...batch, retry: true });
            throw new Error("Sign in as this account again before sending its wins.");
        }
        setSending(true);
        const request = live
            .call("submit", { window: batch.work.window, nonces: batch.winners.map((w) => u64(BigInt(w.nonce))) })
            .then(() => {
                if (queue.current !== batch) return;
                retain(null);
                setNetworkIssue("");
                const now = addCounts(batch.work.account, batch.winners.length, batch.units);
                setAccepted(now.proofs);
                setCredits(now.shares);
            })
            .catch((error: unknown) => {
                if (queue.current !== batch) return;
                // No answer may mean the transaction is on the chain all the same. It is sent again only
                // when the person says so; the chain takes a nonce once, so nothing is paid twice.
                retain({ ...batch, retry: true });
                throw error;
            })
            .finally(() => {
                submitting.current = null;
                setSending(false);
            });
        submitting.current = request;
        return request;
    }, [live, retain, session?.session]);

    const sendNow = useCallback(() => {
        void flush().catch((error: unknown) => setNetworkIssue(why(error)));
    }, [flush]);

    // A batch is sent by itself when it is due (miner/batch.ts, `dueAt`). While a spin is under way the
    // pull owns the queue.
    useEffect(() => {
        if (!pending || sending || (phase !== "idle" && phase !== "settling")) return;
        let timer: ReturnType<typeof setTimeout>;
        const arm = () => {
            clearTimeout(timer);
            if (document.hidden) return;
            const at = dueAt(pending);
            timer = setTimeout(() => {
                if (queue.current !== pending || document.hidden) return;
                // An early timer must never send, or drop, before its time.
                if (Date.now() < at) return arm();
                if (pending.retry) {
                    retain(null);
                    setNetworkIssue("The round closed. What the chain took of it shows under Rewards.");
                } else sendNow();
            }, Math.max(0, at - Date.now()));
        };
        arm();
        document.addEventListener("visibilitychange", arm);
        return () => {
            clearTimeout(timer);
            document.removeEventListener("visibilitychange", arm);
        };
    }, [pending, phase, sending, sendNow, retain]);

    // WINS KEPT FROM BEFORE THE PAGE WAS LOADED: once the chain's newest rounds and the person's own are
    // here, the plugin is asked what it kept for them (`kept`), and what the chain can still take of it
    // waits again and is sent as any batch is. The rest the chain has already, or its round is closed.
    const latest = play.data?.latest;
    const signedIn = own.data?.me?.account;
    useEffect(() => {
        if (!live || !account || !latest || signedIn !== account || restored.current === account) return;
        restored.current = account;
        void live
            .call("kept", {})
            .then((kept) => {
                const me = ownNow.current.data?.me;
                if (!kept || queue.current || !me || me.account !== account || live.state().user !== account) return;
                const rest = keptBatch(kept, playNow.current.data?.latest, me, Date.now());
                // (The chain has them all: they are kept no more.)
                if (rest === "taken") return void live.call("keep", { window: kept.window, since: 0, wins: [] }).catch(() => undefined);
                // (Nothing of it can be sent by what is held now: it stays kept, and is looked at again when
                // the rounds shown change. The plugin drops it once the chain says its round is closed.)
                if (!rest) return void (restored.current = "");
                retain(rest);
                // (A spin after this tries from past them.)
                const past = BigInt(rest.winners[rest.winners.length - 1].nonce) + 1n;
                if (past > (tried.current.get(rest.work.ticket) ?? 0n)) tried.current.set(rest.work.ticket, past);
            })
            .catch(() => void (restored.current = ""));
    }, [live, account, latest, signedIn, retain]);

    const pull = useCallback(
        async function pull() {
            if (active.current || !worker.current || document.hidden) return;
            if (nextPull.current !== null) clearTimeout(nextPull.current);
            nextPull.current = null;
            const controller = new AbortController();
            active.current = controller;
            const { signal } = controller;
            setFailure("");
            setResult(null);
            setRate(0);
            setAttempts(0);
            setStrength(0);
            setPhase("preparing");

            try {
                // Let the spinning state reach the screen before the first try.
                await new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
                signal.throwIfAborted();
                // While wins are being sent, or wait for the person's word to be sent again, a pull
                // still plays, locally.
                let ticket: { work: Work; first: bigint } | null = null;
                const current = live?.state();
                if (live && current?.status === "live" && current.user && navigator.onLine && !submitting.current && !queue.current?.retry) {
                    const giveUp = new AbortController();
                    const timeout = setTimeout(() => giveUp.abort(), TICKET_MS);
                    const either = AbortSignal.any([signal, giveUp.signal]);
                    try {
                        setNetworkIssue("");
                        ticket = await Promise.race([
                            liveWork(live, current.user, either),
                            new Promise<null>((resolve) => either.addEventListener("abort", () => resolve(null), { once: true })),
                        ]);
                        signal.throwIfAborted();
                        // Wins of another round wait: they go first, and this pull plays locally.
                        const waiting = queue.current;
                        if (ticket && waiting && (waiting.work.ticket !== ticket.work.ticket || waiting.winners.length >= MAX_BATCH)) {
                            sendNow();
                            ticket = null;
                        }
                        if (ticket && sendAt(ticket.work) - Date.now() < MIN_WINDOW_MS) ticket = null;
                    } catch (error) {
                        signal.throwIfAborted();
                        ticket = null;
                        setNetworkIssue(why(error));
                    } finally {
                        clearTimeout(timeout);
                    }
                }
                if (document.hidden) return stop();
                const localSpin = !ticket;
                const job = ticket?.work ?? practiceWork();
                setLocalOnly(localSpin);
                if (ticket) setWork(ticket.work);

                setPhase("mining");
                const request: WorkerRequest = {
                    id: ++jobId.current,
                    ticket: job.ticket,
                    program: job.program,
                    // A local spin begins anywhere: its seed is its own.
                    first: (ticket?.first ?? crypto.getRandomValues(new BigUint64Array(1))[0] >> 1n).toString(),
                    practice: localSpin,
                    limit: localSpin ? MAX_BATCH : MAX_BATCH - (queue.current?.winners.length ?? 0),
                    deadline: deadline(job, performance.timeOrigin + performance.now()),
                };
                const best = await mine(worker.current, request, signal, (progress) => {
                    setAttempts(progress.attempts);
                    setStrength(localPayline(progress.digest, progress.attempts).percentile);
                    rateNow.current = (progress.attempts * 1_000) / Math.max(1, progress.elapsedMs);
                    setRate(rateNow.current);
                });
                signal.throwIfAborted();
                if (document.hidden) return stop();
                if (ticket) {
                    // (Kept for the rounds that take wins now: two at most.)
                    if (!tried.current.has(job.ticket) && tried.current.size >= 4) tried.current.clear();
                    tried.current.set(job.ticket, BigInt(best.next));
                }

                // Settle the game exactly once, whatever the chain says later. A spin that found a proof
                // lands a match (its best try is its best proof): the reels and the points say what
                // the machine says it found.
                const { reels, award, pointUnits, slot } = localPayline(best.digest, best.attempts, best.winners.length ? job.difficulty : undefined);
                setPoints(addPoints(pointUnits));
                if (rateNow.current > 0) setLastRate(keepRate(rateNow.current));
                setResult({
                    work: job,
                    localOnly: localSpin,
                    winners: best.winners,
                    reels,
                    award,
                    slot,
                    pointUnits,
                    shareUnits: best.rewardUnits,
                    attempts: best.attempts,
                    digest: best.digest,
                    bits: best.bits,
                    nonce: best.nonce,
                });
                setPhase("settling");
                // The batch's timer may send while the reels settle. Neither a failure nor the
                // chain's answer changes the local result.
                if (ticket && best.winners.length > 0) {
                    try {
                        retain(combine(queue.current, ticket.work, best.winners, Date.now()));
                    } catch (error) {
                        setNetworkIssue(why(error));
                    }
                }
                await wait(SETTLE_MS);
                signal.throwIfAborted();
                active.current = null;
                setPhase("idle");
                if (autoRequested.current) {
                    nextPull.current = setTimeout(
                        () => {
                            if (autoRequested.current) void pull();
                        },
                        best.winners.length ? 2_400 : 1_050,
                    );
                }
            } catch (error) {
                if (signal.aborted) return;
                setFailure(why(error));
                stop();
            }
        },
        [live, liveWork, stop, retain, sendNow],
    );

    /**
     * THE ONE PRESS: the chain pays the person their share of every round of theirs that has closed by
     * its own block's time, and what they had earned. Pressed before any has, it refuses and takes nothing.
     */
    const collect = useCallback(async () => {
        if (!live) return;
        setCollecting(true);
        setTooEarly(false);
        setCollected(false);
        try {
            await live.call("collect", {});
            setNetworkIssue("");
            setCollected(true);
        } catch (error) {
            const said = why(error);
            if (said.includes(NOT_CLOSED)) setTooEarly(true);
            else setNetworkIssue(said);
        } finally {
            setCollecting(false);
        }
    }, [live]);

    const me = account ? (own.data?.me ?? null) : null;

    return {
        account,
        phase,
        spinning: phase !== "idle" && phase !== "settling",
        busy: phase !== "idle",
        points,
        localOnly: !account || localOnly,
        networkIssue,
        sessionUnits: credits + (pending?.units ?? 0),
        pending,
        sending,
        sendNow,
        discard: () => {
            if (submitting.current) return;
            stop();
            retain(null);
            setNetworkIssue("");
        },
        auto,
        setAuto,
        pull,
        stop,
        result,
        attempts,
        /** The tries a second "next proof" goes by: this spin's so far, or the last finished spin's. */
        pace: rate > 0 ? rate : lastRate,
        strength,
        rate,
        accepted,
        credits,
        work,
        failure,
        inPractice: practice,
        /** What mining runs by; null: not started on this network, or not yet answered. */
        state: play.data?.state ?? null,
        started: !play.data || !!play.data.state,
        /** The newest round the chain has opened and the round of the window before it; null where there is none. */
        rounds: play.data?.latest ?? [],
        /** Changes made elsewhere arrive by themselves. */
        followed: play.followed,
        /** Why what is shown of the chain may be missing, in the plugin's words. */
        chainIssue: play.error ?? (account ? own.error : undefined) ?? "",
        /** The signed-in person's own; null: nobody, or not yet answered. */
        me,
        collect,
        collecting: collecting || !!me?.collecting,
        /** The last press of Collect came before any round of the person's had closed: the chain said so. */
        tooEarly,
        /** The last press of Collect was paid: the amount went to the person's Wallet. */
        collected,
        /** Collect can be pressed: the chain judges, at its block's time, which rounds have closed. */
        canCollect: collectable(me ?? undefined),
        /** The chain has said there is something to collect. */
        ready: ready(me ?? undefined),
        /** When the person's first round not yet said closed closes (the chain's figure), in milliseconds since 1970. */
        closes: closes(me ?? undefined),
    };
}
