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
import { type ProofState, batchKey, payoutKey, payoutPressSends, tryDeposit, tryPayout } from "@/lib/proofs";
import type { Relay } from "@/lib/relay";

export interface OwnProofs {
    /**
     * The person's word that this page need not ask each time: it sends
     * the account's own proofs as soon as each can be made. OFF UNLESS THEY
     * SWITCHED IT ON; off, the page looks and each waits for a press.
     */
    own: boolean;
    setOwn: (on: boolean) => void;
    /**
     * How far each is: a payment in by its output (`<txid>:<index>`), a
     * signed payment out by its batch (`payoutKey`), a withdrawal that
     * waits for its batch by its number (`batchKey`); none: nothing was tried.
     */
    states: Record<string, ProofState>;
    /** Proves one payment in now: what "Prove it now", "Bring headers" and "Try again" press. */
    prove: (payment: DepositPayment) => void;
    /** The account's oldest payment out that two have signed, if any: the one this page works on. */
    payout: SignedPayout | undefined;
    /** Sends that payment to Bitcoin, or proves it, now: what "Send it now", "Prove it now" and "Try again" press. ("Look again" sends only where `own` is on.) */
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
 * WHAT IS SENT WITH NOBODY PRESSING: NOTHING, unless the person switched
 * that on ("Your part"; `own`). Each proof, and having a batch made, is a
 * transaction signed as the person, on their fuel, so by default the page
 * only LOOKS (it reads the wallet's Bitcoin server) and says what waits
 * for their press; the press sends it. With `own` on the page sends each
 * as soon as it can be made, without asking, for as long as it is open.
 * (lib/proofs.ts `tryDeposit` and `tryPayout` are the one place that
 * sends a proof, and take `send`; `make` below sends `make_batch`.)
 *
 * WHEN IT LOOKS. Nothing of the chain is read on a clock. A step is looked
 * at when what it stands on changed: the wallet found the payment deep
 * enough or saw another Bitcoin block, the relay said another block (its
 * live answer), or the bridge said the payment was signed. Each is tried
 * once for each such state; one the chain refused is not tried again until
 * the person presses "Try again". THE ONE TIMER is set to the time the
 * bridge SAID a batch may be made from: when it fires the line says that
 * the batch can be made, and, only where the person switched the page's
 * part on, the page sends its intent. It reads nothing.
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

    /** What a try sends as the account: the plugin's transactions. */
    const headers = useCallback(
        async (brought: string[]) => {
            await bridgePlugin().callAs(account, "bring_headers", { headers: brought });
        },
        [account],
    );

    const run = useCallback(
        (payment: DepositPayment, seen: Relay, send: boolean) =>
            attempt(outpointOf(payment), "reading its proof from Bitcoin…", /already processed/i, "proven, being credited…", (say) =>
                tryDeposit(
                    source,
                    seen,
                    payment.txid,
                    send,
                    {
                        headers,
                        prove: async (proof) => {
                            await bridgePlugin().callAs(account, "prove_deposit", { ...proof, vout: payment.vout });
                        },
                    },
                    say,
                ),
            ),
        [attempt, source, account, headers],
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
        (paid: SignedPayout, seen: Relay, signed: string | undefined, send: boolean) =>
            attempt(payoutKey(paid.batch), "looking for it on Bitcoin…", /already completed/i, "proven, being settled…", (say) =>
                tryPayout(
                    source,
                    seen,
                    paid.txid,
                    signed,
                    send,
                    {
                        headers,
                        prove: async (proof) => {
                            await bridgePlugin().callAs(account, "prove_payout", proof);
                        },
                        broadcast: async (raw) => {
                            await broadcastTx(chain, raw, paid.txid);
                        },
                    },
                    say,
                ),
            ),
        [attempt, source, chain, account, headers],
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
    const mode = own ? "send" : "look";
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
        if (running.current) return;
        // WITH NOBODY PRESSING: each is looked at, and SENT ONLY WHERE THE PERSON SWITCHED THAT ON (`own`).
        // (`mode` is part of what a try stood on: switching it on has what waits sent.)
        // A batch that is due is made from here (it needs nothing of Bitcoin, and no relay block): with `own` only.
        // Without it the line says the batch can be made, and "Start it now" is the person's.
        if (own && queued && due && open && account !== null && !isMock()) {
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
                const at = `${mode}:${relay.height}:${payment.confirmations}`;
                const was = tried.current.get(key);
                if (was === at || was === "failed") continue;
                tried.current.set(key, at);
                void run(payment, relay, own);
                return;
            }
        if (payout) {
            const key = payoutKey(payout.batch);
            const at = `${mode}:${relay.height}:${tip}:${payout.txid}:${raw === undefined ? "" : "whole"}`;
            const was = tried.current.get(key);
            if (was !== at && was !== "failed") {
                tried.current.set(key, at);
                void pay(payout, relay, raw, own);
            }
        }
        // (`busy`: when one is done, the next is looked for.)
    }, [own, mode, able, relay, required, deposits, payouts, payout, raw, tip, busy, run, pay, waiting, queued, due, open, account, make]);

    // THE PERSON'S PRESS sends what is next.
    const prove = useCallback(
        (payment: DepositPayment) => {
            if (!relay || running.current) return;
            tried.current.set(outpointOf(payment), `${mode}:${relay.height}:${payment.confirmations}`);
            void run(payment, relay, true);
        },
        [relay, run, mode],
    );

    const settle = useCallback(() => {
        if (!relay || !payout || running.current) return;
        const key = payoutKey(payout.batch);
        tried.current.set(key, `${mode}:${relay.height}:${tip}:${payout.txid}:${raw === undefined ? "" : "whole"}`);
        void pay(payout, relay, raw, payoutPressSends(states[key], own));
    }, [relay, payout, raw, tip, pay, mode, own, states]);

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
