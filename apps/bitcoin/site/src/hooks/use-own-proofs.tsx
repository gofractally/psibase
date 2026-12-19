import { type ReactNode, createContext, useCallback, useContext, useEffect, useMemo, useRef, useState } from "react";

import { useBridge } from "@/hooks/use-bridge";
import { useRelay } from "@/hooks/use-relay";
import { useWallet } from "@/hooks/use-wallet";
import { type DepositPayment, outpointOf } from "@/lib/bridge";
import { bridgePlugin } from "@/lib/bridge-plugin";
import { loadOwnProofs, saveOwnProofs } from "@/lib/prefs";
import { type ProofState, depositStep } from "@/lib/proofs";
import type { Relay } from "@/lib/relay";

export interface OwnProofs {
    /** This page brings the account's own proofs by itself, as soon as each can be made. */
    own: boolean;
    setOwn: (on: boolean) => void;
    /** How far each payment's proof is, by output (`<txid>:<index>`); none: nothing was tried. */
    states: Record<string, ProofState>;
    /** Proves one payment now: what "Prove it now" and "Try again" press. */
    prove: (payment: DepositPayment) => void;
    /** A proof is on its way. */
    busy: boolean;
}

const Ctx = createContext<OwnProofs | null>(null);

export const useOwnProofs = (): OwnProofs => {
    const value = useContext(Ctx);
    if (!value) throw new Error("useOwnProofs outside OwnProofsProvider");
    return value;
};

const words = (e: unknown) => (e instanceof Error ? e.message : String(e));

/**
 * EACH PERSON BRINGS THEIR OWN PROOF. A deposit counts here by a proof
 * against a header the relay has; this has the page bring both for the
 * signed-in account's own deposits, from the wallet's own Bitcoin server,
 * so that nobody else's relayer is needed (lib/proofs.ts says what is
 * brought; the plugin sends it as ONE transaction).
 *
 * WHEN IT ACTS. Nothing here runs on a clock. A proof is tried when what
 * it stands on changed: the wallet found the payment deep enough, or the
 * relay said another block (its live answer). Each payment is tried once
 * for each such state; a proof the chain refused is not tried again until
 * the person presses "Try again".
 */
export const OwnProofsProvider = ({ children }: { children: ReactNode }) => {
    const { status, proofs: source } = useWallet();
    const bridge = useBridge();
    const { relay } = useRelay();
    const account = status?.account ?? null;
    const required = bridge.overview?.bridge.ready ? bridge.overview.bridge.required : undefined;

    const [own, setOwnState] = useState(loadOwnProofs);
    const [states, setStates] = useState<Record<string, ProofState>>({});
    const [busy, setBusy] = useState(false);
    /** What each payment was last tried at (the relay's block and Bitcoin's confirmations), or "failed". */
    const tried = useRef(new Map<string, string>());
    const running = useRef(false);

    const setOwn = useCallback((on: boolean) => {
        saveOwnProofs(on);
        setOwnState(on);
    }, []);

    const run = useCallback(
        async (payment: DepositPayment, seen: Relay) => {
            const key = outpointOf(payment);
            const say = (state: ProofState | undefined) =>
                setStates((was) => {
                    const next = { ...was };
                    if (state) next[key] = state;
                    else delete next[key];
                    return next;
                });
            running.current = true;
            setBusy(true);
            say({ kind: "working", what: "reading its proof from Bitcoin…" });
            try {
                const step = await depositStep(source, seen, payment.txid);
                if (step.kind === "wait") say({ kind: "waiting", why: step.why });
                else if (step.kind === "headers") {
                    say({ kind: "working", what: `bringing ${step.headers.length} Bitcoin headers to the relay…` });
                    await bridgePlugin().callAs(account, "bring_headers", { headers: step.headers });
                    // (The relay's next word is what has the rest brought.)
                    say({ kind: "working", what: "more Bitcoin headers to bring…" });
                } else {
                    const count = step.proof.headers.length;
                    say({
                        kind: "working",
                        what: count ? `bringing ${count} Bitcoin header${count === 1 ? "" : "s"} and its proof…` : "bringing its proof…",
                    });
                    await bridgePlugin().callAs(account, "prove_deposit", { ...step.proof, vout: payment.vout });
                    // (The bridge's own word that it credited the output takes the line away.)
                    say({ kind: "working", what: "proven, being credited…" });
                }
            } catch (e) {
                // Somebody else proved it meanwhile: that is the same outcome.
                if (/already processed/i.test(words(e))) say({ kind: "working", what: "proven, being credited…" });
                else {
                    tried.current.set(key, "failed");
                    say({ kind: "failed", why: words(e) });
                }
            } finally {
                running.current = false;
                setBusy(false);
            }
        },
        [source, account],
    );

    const deposits = bridge.deposits;
    const able = relay !== undefined && account !== null && bridge.sameNetwork && required !== undefined;

    useEffect(() => {
        // What is no longer in progress has nothing to say.
        const open = new Set(deposits.map(outpointOf));
        for (const key of tried.current.keys()) if (!open.has(key)) tried.current.delete(key);
        setStates((was) => (Object.keys(was).every((key) => open.has(key)) ? was : Object.fromEntries(Object.entries(was).filter(([key]) => open.has(key)))));
        if (!own || !able || !relay || required === undefined || running.current) return;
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
        // (`busy`: when one is done, the next is looked for.)
    }, [own, able, relay, required, deposits, busy, run]);

    const prove = useCallback(
        (payment: DepositPayment) => {
            if (!relay || running.current) return;
            tried.current.set(outpointOf(payment), `${relay.height}:${payment.confirmations}`);
            void run(payment, relay);
        },
        [relay, run],
    );

    const value = useMemo(() => ({ own, setOwn, states, prove, busy }), [own, setOwn, states, prove, busy]);
    return <Ctx.Provider value={value}>{children}</Ctx.Provider>;
};
