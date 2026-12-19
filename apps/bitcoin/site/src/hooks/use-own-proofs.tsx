import { type ReactNode, createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";

import { payoutQuery } from "@/generated/payout.pql";
import { useBridge } from "@/hooks/use-bridge";
import { useLiveQuery } from "@/hooks/use-live-query";
import { useRelay } from "@/hooks/use-relay";
import { useWallet } from "@/hooks/use-wallet";
import { broadcastTx } from "@/lib/bitcoin/esplora";
import { type DepositPayment, type QueuedWithdrawal, type SignedPayout, outpointOf, queuedWithdrawals, signedPayouts } from "@/lib/bridge";
import { bridgePlugin } from "@/lib/bridge-plugin";
import { isMock } from "@/lib/keys-select";
import { loadOwnProofs, saveOwnProofs } from "@/lib/prefs";
import { type ProofState, batchKey, depositStep, payoutKey, payoutStep } from "@/lib/proofs";
import type { Relay } from "@/lib/relay";

export interface OwnProofs {
    /** This page brings the account's own proofs by itself, as soon as each can be made. */
    own: boolean;
    setOwn: (on: boolean) => void;
    /**
     * How far each is: a payment in by its output (`<txid>:<index>`), a
     * signed payment out by its batch (`payoutKey`), a withdrawal that
     * waits for its batch by its number (`batchKey`); none: nothing was tried.
     */
    states: Record<string, ProofState>;
    /** Proves one payment in now: what "Prove it now" and "Try again" press. */
    prove: (payment: DepositPayment) => void;
    /** The account's oldest payment out that two have signed, if any: the one this page works on. */
    payout: SignedPayout | undefined;
    /** Sends that payment to Bitcoin, or proves it, now: what "Send it now" and "Try again" press. */
    settle: () => void;
    /** The account's oldest withdrawal that waits for a batch, if any: the one this page has the batch made for. */
    queued: QueuedWithdrawal | undefined;
    /** The time the bridge named for that batch has come, by this device's clock. */
    due: boolean;
    /** Has the batch made now: what "Start it now" and "Try again" press. */
    start: () => void;
    /** One of them is on its way. */
    busy: boolean;
}

const Ctx = createContext<OwnProofs | null>(null);

export const useOwnProofs = (): OwnProofs => {
    const value = useContext(Ctx);
    if (!value) throw new Error("useOwnProofs outside OwnProofsProvider");
    return value;
};

const words = (e: unknown) => (e instanceof Error ? e.message : String(e));
/** How long after the time the bridge named the page waits before it has a batch made: this device's clock may be ahead of the chain's. */
const DUE_MARGIN_MS = 3000;
const count = (headers: string[]) => `${headers.length} Bitcoin header${headers.length === 1 ? "" : "s"}`;

/**
 * EACH PERSON BRINGS THEIR OWN PROOF. What happened on Bitcoin counts here
 * by a proof against a header the relay has; this has the page bring both
 * for the signed-in account's own payments, from the wallet's own Bitcoin
 * server, so that nobody else's relayer is needed (lib/proofs.ts says what
 * is brought; the plugin sends it as ONE transaction).
 *
 * A PAYMENT IN is proven once Bitcoin has made it deep enough.
 *
 * A PAYMENT OUT that two of the three signers have signed is whole, and
 * public on this network (the page's `payout` query): this sends it to
 * Bitcoin where Bitcoin does not have it, and proves it once Bitcoin has
 * confirmed it, which settles the withdrawal.
 *
 * A WITHDRAWAL THAT WAITS FOR ITS BATCH has the batch made from here, once
 * the time the bridge named for it has come (`make_batch`: the bridge
 * fixes the payment and asks its signers; their signatures reach the
 * bridge in the signers' own transactions, and the bridge says each).
 * Nobody else has to start a payment out.
 *
 * WHEN IT ACTS. Nothing of the chain is read on a clock. A step is tried
 * when what it stands on changed: the wallet found the payment deep enough
 * or saw another Bitcoin block, the relay said another block (its live
 * answer), or the bridge said the payment was signed. Each is tried once
 * for each such state; one the chain refused is not tried again until the
 * person presses "Try again". THE ONE TIMER is set to the time the bridge
 * SAID a batch may be made from: when it fires the page sends its intent,
 * and reads nothing.
 */
export const OwnProofsProvider = ({ children }: { children: ReactNode }) => {
    const { status, proofs: source, source: chain, scan } = useWallet();
    const bridge = useBridge();
    const { relay } = useRelay();
    const account = status?.account ?? null;
    const required = bridge.overview?.bridge.ready ? bridge.overview.bridge.required : undefined;

    const [own, setOwnState] = useState(loadOwnProofs);
    const [states, setStates] = useState<Record<string, ProofState>>({});
    const [busy, setBusy] = useState(false);
    /** What each was last tried at (what it stands on, as text), or "failed". */
    const tried = useRef(new Map<string, string>());
    const running = useRef(false);

    const setOwn = useCallback((on: boolean) => {
        saveOwnProofs(on);
        setOwnState(on);
    }, []);

    /** One try of one of them: `work` says how far it is as it goes; `done` is the chain's refusal that means somebody else did it. */
    const attempt = useCallback(async (key: string, first: string, done: RegExp, settled: string, work: (say: (state: ProofState) => void) => Promise<void>) => {
        const say = (state: ProofState) => setStates((was) => ({ ...was, [key]: state }));
        running.current = true;
        setBusy(true);
        say({ kind: "working", what: first });
        try {
            await work(say);
        } catch (e) {
            // Somebody else did it meanwhile: that is the same outcome.
            if (done.test(words(e))) say({ kind: "working", what: settled });
            else {
                tried.current.set(key, "failed");
                say({ kind: "failed", why: words(e) });
            }
        } finally {
            running.current = false;
            setBusy(false);
        }
    }, []);

    const run = useCallback(
        (payment: DepositPayment, seen: Relay) =>
            attempt(outpointOf(payment), "reading its proof from Bitcoin…", /already processed/i, "proven, being credited…", async (say) => {
                const step = await depositStep(source, seen, payment.txid);
                if (step.kind === "wait") say({ kind: "waiting", why: step.why });
                else if (step.kind === "headers") {
                    say({ kind: "working", what: `bringing ${count(step.headers)} to the relay…` });
                    await bridgePlugin().callAs(account, "bring_headers", { headers: step.headers });
                    // (The relay's next word is what has the rest brought.)
                    say({ kind: "working", what: "more Bitcoin headers to bring…" });
                } else {
                    say({ kind: "working", what: step.proof.headers.length ? `bringing ${count(step.proof.headers)} and its proof…` : "bringing its proof…" });
                    await bridgePlugin().callAs(account, "prove_deposit", { ...step.proof, vout: payment.vout });
                    // (The bridge's own word that it credited the output takes the line away.)
                    say({ kind: "working", what: "proven, being credited…" });
                }
            }),
        [attempt, source, account],
    );

    // THE ACCOUNT'S OLDEST SIGNED PAYMENT OUT, and its whole transaction as
    // the bridge has it (a live query, opened while there is such a payment).
    const payouts = useMemo(() => signedPayouts(bridge.overview?.mine.withdrawals ?? []), [bridge.overview]);
    const payout = payouts[0];
    const batch = payout?.batch;
    const asked = useMemo(() => (batch === undefined ? undefined : { batch }), [batch]);
    const whole = useLiveQuery(!isMock() && account !== null ? bridgePlugin() : undefined, "payout", payoutQuery, asked, null);
    const raw = whole.data?.payout ?? undefined;

    const pay = useCallback(
        (paid: SignedPayout, seen: Relay, signed: string | undefined) =>
            attempt(payoutKey(paid.batch), "looking for it on Bitcoin…", /already completed/i, "proven, being settled…", async (say) => {
                const step = await payoutStep(source, seen, paid.txid, signed);
                if (step.kind === "wait") say({ kind: "waiting", why: step.why });
                else if (step.kind === "send") {
                    say({ kind: "working", what: "sending it to Bitcoin…" });
                    await broadcastTx(chain, step.raw, paid.txid);
                    // (The wallet's next look at Bitcoin, or the relay's next block, is what has it proven.)
                    say({ kind: "waiting", why: "Sent to Bitcoin, waiting for a block." });
                } else if (step.kind === "headers") {
                    say({ kind: "working", what: `bringing ${count(step.headers)} to the relay…` });
                    await bridgePlugin().callAs(account, "bring_headers", { headers: step.headers });
                    say({ kind: "working", what: "more Bitcoin headers to bring…" });
                } else {
                    say({ kind: "working", what: step.proof.headers.length ? `bringing ${count(step.proof.headers)} and its proof…` : "bringing its proof…" });
                    await bridgePlugin().callAs(account, "prove_payout", step.proof);
                    // (The bridge's own word that the withdrawal is paid takes the line away.)
                    say({ kind: "working", what: "proven, being settled…" });
                }
            }),
        [attempt, source, chain, account],
    );

    // THE ACCOUNT'S OLDEST WITHDRAWAL THAT WAITS FOR A BATCH, and whether the
    // time the bridge named for it has come (this device's clock, a little
    // late rather than early: the chain's clock is what the bridge goes by).
    const waiting = useMemo(() => queuedWithdrawals(bridge.overview?.mine.withdrawals ?? []), [bridge.overview]);
    const queued = waiting[0];
    const dueAt = queued?.due;
    const [reached, setReached] = useState(0);
    useEffect(() => {
        if (dueAt === undefined) return;
        const left = dueAt * 1000 + DUE_MARGIN_MS - Date.now();
        if (left <= 0) {
            setReached(dueAt);
            return;
        }
        const timer = setTimeout(() => setReached(dueAt), left);
        return () => clearTimeout(timer);
    }, [dueAt]);
    const due = dueAt !== undefined && reached >= dueAt;
    const open = bridge.overview?.bridge.ready === true && !bridge.overview.bridge.paused && !bridge.overview.bridge.relayPaused;

    const make = useCallback(
        (asked: QueuedWithdrawal) =>
            attempt(batchKey(asked.id), "having the batch made…", /no pending withdrawals/i, "in a batch, being signed…", async (say) => {
                await bridgePlugin().callAs(account, "make_batch", {});
                // (The bridge's own word that the withdrawal is in a batch takes this line's place.)
                say({ kind: "working", what: "the signers are asked…" });
            }),
        [attempt, account],
    );

    const deposits = bridge.deposits;
    const able = relay !== undefined && account !== null && bridge.sameNetwork;
    /** The newest Bitcoin block the wallet has seen: a payment out is looked for again at each. */
    const tip = scan?.tipHeight ?? 0;

    useEffect(() => {
        // What is no longer in progress has nothing to say.
        const inProgress = new Set(deposits.map(outpointOf));
        for (const p of payouts) inProgress.add(payoutKey(p.batch));
        for (const w of waiting) inProgress.add(batchKey(w.id));
        for (const key of tried.current.keys()) if (!inProgress.has(key)) tried.current.delete(key);
        setStates((was) =>
            Object.keys(was).every((key) => inProgress.has(key)) ? was : Object.fromEntries(Object.entries(was).filter(([key]) => inProgress.has(key))),
        );
        if (!own || running.current) return;
        // A batch that is due: made from here (it needs nothing of Bitcoin, and no relay block).
        if (queued && due && open && account !== null && !isMock()) {
            const key = batchKey(queued.id);
            const at = `due:${queued.due}`;
            const was = tried.current.get(key);
            if (was !== at && was !== "failed") {
                tried.current.set(key, at);
                void make(queued);
                return;
            }
        }
        if (!able || !relay) return;
        if (required !== undefined)
            for (const payment of deposits) {
                if (payment.confirmations < required) continue;
                const key = outpointOf(payment);
                const at = `${relay.height}:${payment.confirmations}`;
                const was = tried.current.get(key);
                if (was === at || was === "failed") continue;
                tried.current.set(key, at);
                void run(payment, relay);
                return;
            }
        if (payout) {
            const key = payoutKey(payout.batch);
            const at = `${relay.height}:${tip}:${payout.txid}:${raw === undefined ? "" : "whole"}`;
            const was = tried.current.get(key);
            if (was !== at && was !== "failed") {
                tried.current.set(key, at);
                void pay(payout, relay, raw);
            }
        }
        // (`busy`: when one is done, the next is looked for.)
    }, [own, able, relay, required, deposits, payouts, payout, raw, tip, busy, run, pay, waiting, queued, due, open, account, make]);

    const prove = useCallback(
        (payment: DepositPayment) => {
            if (!relay || running.current) return;
            tried.current.set(outpointOf(payment), `${relay.height}:${payment.confirmations}`);
            void run(payment, relay);
        },
        [relay, run],
    );

    const settle = useCallback(() => {
        if (!relay || !payout || running.current) return;
        tried.current.set(payoutKey(payout.batch), `${relay.height}:${tip}:${payout.txid}:${raw === undefined ? "" : "whole"}`);
        void pay(payout, relay, raw);
    }, [relay, payout, raw, tip, pay]);

    const start = useCallback(() => {
        if (!queued || account === null || running.current) return;
        tried.current.set(batchKey(queued.id), `due:${queued.due}`);
        void make(queued);
    }, [queued, account, make]);

    const value = useMemo(
        () => ({ own, setOwn, states, prove, payout, settle, queued, due, start, busy }),
        [own, setOwn, states, prove, payout, settle, queued, due, start, busy],
    );
    return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
};
