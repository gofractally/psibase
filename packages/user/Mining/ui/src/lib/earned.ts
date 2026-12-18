// WHAT THE ACCOUNT HAS EARNED AND NOT CLAIMED (gofractally/psibase#2550): one amount, held by the app's client
// plugin, which keeps it current from the service's events and tells this page at every change. The page asks
// for it once, is told after that, and shows it as it is given: it adds nothing up, asks nothing again and
// keeps no pending state of its own (a claim on its way is the plugin's `claiming`).
import type { MiningPlugin, WireEarned } from "./plugin";

import { amountWords } from "./words";

export type Earned = { known: boolean; amount: bigint; token: number; precision: number; tokenLabel: string; claiming: boolean };

export const earnedFromWire = (w: WireEarned): Earned => ({
    known: w.known,
    amount: BigInt(w.amount),
    token: w.token,
    precision: w.precision,
    tokenLabel: w.token_label,
    claiming: w.claiming,
});

/** An amount of it in words, with the token's label as it is given: "12.5 psi". The amount alone where no token is known. */
export const earnedWords = (e: Earned, amount: bigint = e.amount): string => `${amountWords(amount, e.precision)} ${e.tokenLabel}`.trim();

/**
 * WHAT THE PAGE SHOWS: the amount's words, and the one button. The button is there always and can be pressed
 * only when there is an amount to claim and no claim is on its way.
 */
export const earnedShown = (e: Earned | null): { amount: string; button: string; canClaim: boolean } => {
    if (!e || !e.known) return { amount: "—", button: "Claim", canClaim: false };
    return { amount: earnedWords(e), button: e.claiming ? "Claiming…" : "Claim", canClaim: e.amount > 0n && !e.claiming };
};

/** What the page says after a claim was applied: where the amount went, in one sentence. */
export const claimedWords = (e: Earned, amount: bigint): string =>
    `Claimed ${earnedWords(e, amount)}: sent to your Wallet in one transfer. If your Wallet does not take ${e.tokenLabel || "the token"} in by itself, it waits there for you to accept.`;

/**
 * FOLLOWS what the plugin holds: asked ONCE, then each `earned_changed` replaces it. What the plugin said in an
 * event is never replaced by the older answer of the first asking. Returns the stop.
 */
export const followEarned = (plugin: MiningPlugin, show: (earned: Earned) => void, failed: (error: unknown) => void = () => undefined): (() => void) => {
    let told = false;
    let stopped = false;
    const stop = plugin.on("earned_changed", ({ earned }) => {
        told = true;
        if (!stopped) show(earnedFromWire(earned));
    });
    plugin.call("earned", {}).then((earned) => {
        if (!told && !stopped) show(earnedFromWire(earned));
    }, failed);
    return () => {
        stopped = true;
        stop();
    };
};
