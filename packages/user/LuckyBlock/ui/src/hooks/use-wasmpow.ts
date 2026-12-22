import { useCallback, useEffect, useRef, useState } from "react";

import type { Reward, WasmPowPlugin, Work } from "@/lib/plugin";
import { why } from "@/lib/plugin";
import { combine, deadline, expiry, MIN_WINDOW_MS, sendAt, type Batch } from "@/miner/batch";
import { localPayline } from "@/miner/points";
import { MAX_BATCH, practiceWork, SETTLE_MS, SPIN_MS, type Progress, type SpinResult, type WorkerReply, type WorkerRequest } from "@/miner/spin";

type Phase = "idle" | "preparing" | "mining" | "settling";
type Completion = Extract<WorkerReply, { kind: "complete" }>;

const sameEpoch = (left: string, right: string): boolean =>
    /^\d+$/.test(left) && /^\d+$/.test(right) && BigInt(left) === BigInt(right);

const wait = (ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms));

async function chainWork(plugin: WasmPowPlugin, signal: AbortSignal) {
    let work = await plugin.call("work", {});
    signal.throwIfAborted();
    if (!work.active) {
        await plugin.call("tick", {});
        // The read node can still be catching up to the rollover block.
        for (let i = 0; i < 4; i++) {
            signal.throwIfAborted();
            work = await plugin.call("work", {});
            if (work.active) break;
            await wait(400);
        }
    }
    if (!work.active || work.ticket.length !== 98) throw new Error("No active work ticket yet. Pull again in a moment.");
    return work;
}

// Fall back to a local spin on timeout. A late read must not start a tick.
async function tryTicket(live: WasmPowPlugin, signal: AbortSignal) {
    const timer = new AbortController();
    const combined = AbortSignal.any([signal, timer.signal]);
    const timeout = setTimeout(() => timer.abort(), 1_500);
    try {
        return await Promise.race([
            chainWork(live, combined),
            new Promise<null>((resolve) => combined.addEventListener("abort", () => resolve(null), { once: true })),
        ]);
    } finally {
        clearTimeout(timeout);
    }
}

function mine(
    worker: Worker,
    request: WorkerRequest,
    signal: AbortSignal,
    onProgress: (progress: Progress) => void,
) {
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

export function useWasmPow(plugin: WasmPowPlugin | null, practice = false) {
    const live = practice ? null : plugin;
    const [session, setSession] = useState(() => live?.state());
    const [phase, setPhase] = useState<Phase>("idle");
    const [auto, setAutoState] = useState(false);
    const [work, setWork] = useState<Work | null>(null);
    const [reward, setReward] = useState<Reward | null>(null);
    const [rewardEpoch, setRewardEpoch] = useState("");
    const [attempts, setAttempts] = useState(0);
    const [rate, setRate] = useState(0);
    const [strength, setStrength] = useState(0);
    const [accepted, setAccepted] = useState(0);
    const [credits, setCredits] = useState(0);
    const [pending, setPending] = useState<Batch | null>(null);
    const [sending, setSending] = useState(false);
    const [points, setPoints] = useState(0);
    const [localOnly, setLocalOnly] = useState(practice);
    const [networkIssue, setNetworkIssue] = useState("");
    const [result, setResult] = useState<SpinResult | null>(null);
    const [failure, setFailure] = useState("");
    const account = session?.status === "live" ? session.user : "";
    const checkedReward = reward && sameEpoch(rewardEpoch, reward.epoch) ? reward : null;

    const active = useRef<AbortController | null>(null);
    const worker = useRef<Worker | null>(null);
    const jobId = useRef(0);
    const autoRequested = useRef(false);
    const nextPull = useRef<ReturnType<typeof setTimeout> | null>(null);
    const submitting = useRef<Promise<void> | null>(null);
    const queue = useRef<Batch | null>(null);
    const retain = useCallback((batch: Batch | null) => {
        queue.current = batch;
        setPending(batch);
    }, []);
    const rewardRequest = useRef(0);
    const selectedEpoch = useRef("");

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
        // Preload the worker and generator, but wait for a pull to start work.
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
            retain(null);
            rewardRequest.current++;
            selectedEpoch.current = "";
            setReward(null);
            setRewardEpoch("");
            setAttempts(0);
            setRate(0);
            setStrength(0);
            setAccepted(0);
            setCredits(0);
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
    }, [live, stop, retain]);

    const selectRewardEpoch = useCallback((epoch: string) => {
        selectedEpoch.current = epoch;
        rewardRequest.current++;
        setRewardEpoch(epoch);
        setReward(null);
    }, []);

    const readReward = useCallback(async (epoch: string) => {
        if (!epoch || !live) return;
        const request = ++rewardRequest.current;
        try {
            const next = await live.call("reward", { epoch });
            if (request === rewardRequest.current && selectedEpoch.current === epoch) setReward(next);
        } catch (error) {
            if (request === rewardRequest.current && selectedEpoch.current === epoch) setNetworkIssue(why(error));
        }
    }, [live]);

    // A signed batch consumes one ticket. Never issue a second submission
    // while the first is outstanding, even if Stop cancelled the animation.
    const flush = useCallback(async () => {
        if (submitting.current) return submitting.current;
        const batch = queue.current;
        if (!batch || !live || document.hidden) return;
        if (Date.now() >= expiry(batch.work)) {
            retain(null);
            throw new Error("The unsubmitted batch expired. Pull for a new ticket.");
        }
        const current = live.state();
        if (current.status !== "live" || current.user !== batch.work.account || current.session !== session?.session) {
            retain({ ...batch, retry: true });
            throw new Error("Reconnect this account before sending proofs.");
        }
        setSending(true);
        const request = live.call("submit_batch", {
            ticket: batch.work.ticket,
            nonces: batch.winners.map(w => w.nonce),
            digests: batch.winners.map(w => w.digest),
        }).then(() => {
            if (queue.current !== batch) return;
            retain(null);
            setNetworkIssue("");
            setAccepted(n => n + batch.winners.length);
            setCredits(n => n + batch.units);
            if (selectedEpoch.current === batch.work.epoch) void readReward(batch.work.epoch);
        }).catch((error: unknown) => {
            if (queue.current !== batch) return;
            // A lost reply may mean a transaction is already on chain.
            // Require explicit retry. The sequence prevents double credit.
            retain({ ...batch, retry: true });
            throw error;
        }).finally(() => {
            submitting.current = null;
            setSending(false);
        });
        submitting.current = request;
        return request;
    }, [live, readReward, retain, session?.session]);

    const sendNow = useCallback(() => {
        void flush().catch((error: unknown) => setNetworkIssue(why(error)));
    }, [flush]);

    // The worker receives the same cutoff as this timer. During mining
    // the pull owns the queue, so the timer cannot invalidate its ticket.
    useEffect(() => {
        if (!pending || sending || (phase !== "idle" && phase !== "settling")) return;
        let timer: ReturnType<typeof setTimeout>;
        const arm = () => {
            clearTimeout(timer);
            if (document.hidden) return;
            const expire = expiry(pending.work);
            const at = pending.retry ? expire : pending.winners.length === MAX_BATCH ? 0 : sendAt(pending.work);
            timer = setTimeout(() => {
                if (queue.current !== pending || document.hidden) return;
                // A failed transaction always needs explicit retry. An early
                // timer callback must never send that transaction again.
                if (Date.now() < at) return arm();
                if (pending.retry) {
                    retain(null);
                    setNetworkIssue("Retry window closed. Check Rewards for any confirmed work.");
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

    const pull = useCallback(async function pull() {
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
            // Let the spinning state reach the screen before the first nonce.
            await new Promise<void>((resolve) => requestAnimationFrame(() => requestAnimationFrame(() => resolve())));
            signal.throwIfAborted();
            // A pending signature owns its ticket. While it is unresolved or
            // awaiting explicit retry, the next pull can still play locally.
            let ticket: Work | null = null;
            const current = live?.state();
            if (live && current?.status === "live" && current.user && navigator.onLine &&
                    !submitting.current && !queue.current?.retry) {
                try {
                    setNetworkIssue("");
                    ticket = queue.current?.work ?? await tryTicket(live, signal);
                    signal.throwIfAborted();
                    if (ticket && (ticket.account !== current.user || ticket.ticket.length !== 98 ||
                            !/^[a-f0-9]+$/i.test(ticket.ticket) || parseInt(ticket.ticket.slice(64, 66), 16) !== ticket.difficulty)) {
                        throw new Error("Invalid work ticket.");
                    }
                    if (ticket && (sendAt(ticket) - Date.now() < MIN_WINDOW_MS ||
                            queue.current?.winners.length === MAX_BATCH)) {
                        if (queue.current) sendNow();
                        ticket = null;
                    }
                } catch (error) {
                    signal.throwIfAborted();
                    ticket = null;
                    setNetworkIssue(why(error));
                }
            }
            if (document.hidden) return stop();
            const localSpin = !ticket;
            const job = ticket ?? practiceWork();
            setLocalOnly(localSpin);
            if (ticket) {
                setWork(ticket);
                if (!selectedEpoch.current || selectedEpoch.current === work?.epoch && work.epoch !== ticket.epoch) {
                    selectRewardEpoch(ticket.epoch);
                    void readReward(ticket.epoch);
                }
            }

            setPhase("mining");
            const request = {
                id: ++jobId.current,
                ticket: job.ticket,
                practice: localSpin,
                limit: localSpin ? MAX_BATCH : MAX_BATCH - (queue.current?.winners.length ?? 0),
                deadline: deadline(job, performance.timeOrigin + performance.now()),
            };
            const best = await mine(worker.current, request, signal, (progress) => {
                setAttempts(progress.attempts);
                setStrength(localPayline(progress.digest, progress.attempts).percentile);
                setRate(progress.attempts * 1_000 / Math.max(1, progress.elapsedMs));
            });
            signal.throwIfAborted();
            if (document.hidden) return stop();

            // Settle the game exactly once, independently of the wallet.
            const { reels, award, pointUnits, slot } = localPayline(best.digest, best.attempts);
            setPoints(total => total + pointUnits);
            setResult({
                work: job, localOnly: localSpin, winners: best.winners,
                reels, award, slot, pointUnits, shareUnits: best.rewardUnits, attempts: best.attempts,
                digest: best.digest, gas: best.gas, bits: best.bits, nonce: best.nonce,
            });
            setPhase("settling");
            // The existing batch timer can send during settling. Neither
            // network failures nor confirmation change the local result.
            if (ticket && best.winners.length > 0) {
                try {
                    retain(combine(queue.current, ticket, best.winners));
                } catch (error) {
                    setNetworkIssue(why(error));
                }
            }
            await wait(SETTLE_MS);
            signal.throwIfAborted();
            active.current = null;
            setPhase("idle");
            if (autoRequested.current) {
                nextPull.current = setTimeout(() => {
                    if (autoRequested.current) void pull();
                }, best.winners.length ? 2_400 : 1_050);
            }
        } catch (error) {
            if (signal.aborted) return;
            setFailure(why(error));
            stop();
        }
    }, [live, readReward, selectRewardEpoch, stop, retain, sendNow, work?.epoch]);

    const claim = useCallback(async () => {
        if (!live || !checkedReward?.available || !checkedReward.closed || checkedReward.claimed || BigInt(checkedReward.claimable_units) === 0n) return;
        const epoch = checkedReward.epoch;
        try {
            await live.call("claim", { epoch });
            setNetworkIssue("");
            await readReward(epoch);
        } catch (error) {
            setNetworkIssue(why(error));
        }
    }, [live, readReward, checkedReward]);

    return {
        account, phase, spinning: phase !== "idle" && phase !== "settling", busy: phase !== "idle",
        points, localOnly: !account || localOnly, networkIssue,
        sessionUnits: credits + (pending?.units ?? 0),
        pending, sending, sendNow, discard: () => {
            if (submitting.current) return;
            stop();
            retain(null);
            setNetworkIssue("");
        },
        auto, setAuto, pull, stop, result, attempts, strength, rate, accepted, credits, work, failure, inPractice: practice,
        reward: checkedReward, rewardEpoch, setRewardEpoch: selectRewardEpoch, readReward, claim,
    };
}
