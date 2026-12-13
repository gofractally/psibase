// CLAIMING AN ACCOUNT THE BOOT LEFT WITHOUT A KEY (gofractally/psibase#2529).
//
// A node that boots a chain leaves its producer's account with no key of
// its own: on auth-delegate, owned by root. The person whose account it is
// makes its passkey HERE, on the chain's Vault, as for any account, and the
// account then takes the two keys that passkey gives.
//
// The page is opened by the node's admin page, `x-admin.<network>`, in a
// window of its own, on a press (page.ts, `?do=claim&account=<name>`). The
// passkey, the vault and the keys are made exactly as in a sign-up
// (page.ts `signUp`, the same derivation, the same labels). THE WINDOW
// THAT OPENED THIS ONE is told the name and the two PUBLIC keys, and
// nothing else; it has the node's vault sign the one transaction that
// gives the account those keys, pushes it, and answers. On "claimed" the
// account is signed in here as after a sign-up.
//
// WHO THE OPENER IS. Every message is posted to the origin
// `x-admin.<network>` and to no other: the browser delivers it only if the
// opener's window is on that origin. Only a message from that origin, from
// the opener's own window, is an answer (invite.ts `openChannel`). And no
// passkey is made until the opener has ANSWERED the first question
// (`begin`): an opener on any other origin never gets it and cannot answer
// it, so for such a window nothing is made and nothing is said.
//
// WHAT IS CHECKED BEFORE A PASSKEY IS MADE. This page is the top of its
// window (never in a frame). The opener, which reads the chain, says the
// name is an account, still on auth-delegate and owned by root
// (`unclaimed`). The vault's host answers one address of another service
// (`/proxy/auth-sig/graphql`: HttpServer, `vaultProxied`), so what this
// page reads itself is that auth-sig has no keys for the name. Neither is
// what protects the account: the chain takes the claim only while the
// account is as the boot left it, and only signed by the node's block key.
//
// This module has no screen in it: page.ts shows what it says.
import { type KeySpec, accountKeys } from "./account-keys";
import type { Channel } from "./invite";

/** The node's admin page's host label: the one opener this page speaks to. */
export const ADMIN_HOST = "x-admin";
/** The member that marks a message as a claim's. */
export const CLAIM_TAG = "claim";

export const adminOrigin = (root: string, protocol: string) => `${protocol}//${ADMIN_HOST}.${root}`;

/** How the account stands, as the opener read it from the chain. */
export type Standing = "unclaimed" | "claimed" | "missing";

/** The opener's answer to `begin`, if it is one about this very name. */
export const readStanding = (said: unknown, account: string): Standing | undefined => {
    const { standing, name } = (said ?? {}) as { standing?: unknown; name?: unknown };
    if (name !== account) return undefined;
    return standing === "unclaimed" || standing === "claimed" || standing === "missing" ? standing : undefined;
};

export type ClaimOutcome = { claimed: true } | { claimed: false; words: string };

/** The opener's answer to `keys`: claimed, or why not, in its words (as text, one line, bounded). */
export const readClaimOutcome = (said: unknown): ClaimOutcome => {
    if (!said || typeof said !== "object") return { claimed: false, words: NO_ANSWER };
    const { claimed, words } = said as { claimed?: unknown; words?: unknown };
    if (claimed === true) return { claimed: true };
    const text = typeof words === "string" ? words.replace(/\s+/g, " ").trim().slice(0, 400) : "";
    return { claimed: false, words: text || "The node's admin page did not say why." };
};

export const NO_ANSWER = "The node's admin page did not answer. Check that it is still open, then try again.";

export const WORDS = {
    framed: "This page makes a passkey, so it is shown only at the top of its own window.",
    noOpener: "This page is reached from this node's admin page, at the step \"Claim your account\". Go back there and start again.",
    notAdmin: "The window that opened this page did not answer as this node's admin page. Nothing was made. Go back to the node's admin page and start again.",
    claimed: (name: string) => `@${name} already has its own keys. Sign in with its passkey; a new one is not made for it here.`,
    missing: (name: string, network: string) => `There is no account @${name} on ${network}.`,
    held: (name: string) => `@${name} is already in this browser. Sign in with its passkey; a new one is not made for it here.`,
};

/** What a passkey prompt unlocked, as far as a claim needs it. */
export interface ClaimUnlocked {
    chainId: Uint8Array;
    root: Uint8Array;
}

/**
 * The two public keys of `account` under the passkey: owner number 0 and
 * active number 0, as a sign-up's (page.ts `signUp`, ops.ts `publicKeys`).
 * Nothing private leaves this function.
 */
export const claimKeys = (unlocked: ClaimUnlocked, account: string): { owner: KeySpec; active: KeySpec } => {
    const made = accountKeys(unlocked.chainId, unlocked.root, account, 0n, 0n);
    made.ownerSecret.fill(0);
    return { owner: { key: made.owner.key, seq: made.owner.seq }, active: { key: made.active.key, seq: made.active.seq } };
};

export interface ClaimSteps<U extends ClaimUnlocked> {
    account: string;
    /** The network's name, for the words. */
    network: string;
    /** The opener on `adminOrigin`, or nothing if this window has none. */
    via: Channel | undefined;
    /** Whether this page is inside a frame. */
    framed: boolean;
    /** Whether auth-sig holds keys for the name; undefined where that could not be read. */
    hasKeys(): Promise<boolean | undefined>;
    /** Whether this browser already holds the account. */
    heldHere(): Promise<boolean>;
    /** Makes the passkey and its vault. Called ONCE, whatever comes after. */
    unlock(): Promise<U>;
    /** The account exists with these keys: signs it in and leaves. */
    signIn(unlocked: U): Promise<void>;
    /** Nothing is done, and why. */
    refuse(words: string): void;
    /** The keys were handed over; the opener is at work. */
    waiting(): void;
    /** The claim failed, in these words. Resolves when the person asks for another try. */
    failed(words: string): Promise<void>;
    /** How long the opener has to answer the keys (a person's touch and a block are in it). */
    answerMs?: number;
}

/**
 * The claim, from the first check to the sign-in. Returns "refused" where
 * nothing was made, "claimed" after the sign-in.
 */
export const runClaim = async <U extends ClaimUnlocked>(steps: ClaimSteps<U>): Promise<"claimed" | "refused"> => {
    const { account, via } = steps;
    const no = (words: string, code?: string): "refused" => {
        if (code) via?.tell("failed", { code });
        steps.refuse(words);
        return "refused";
    };
    if (steps.framed) return no(WORDS.framed);
    if (!via) return no(WORDS.noOpener);
    // The opener proves itself by answering, and says how the account stands.
    const standing = readStanding(await via.ask("begin", { name: account }, 20_000), account);
    if (!standing) return no(WORDS.notAdmin);
    if (standing === "missing") return no(WORDS.missing(account, steps.network), "missing");
    if (standing === "claimed" || (await steps.hasKeys()) === true) return no(WORDS.claimed(account), "claimed");
    if (await steps.heldHere()) return no(WORDS.held(account), "held-here");

    const unlocked = await steps.unlock();
    const keys = claimKeys(unlocked, account);
    for (;;) {
        steps.waiting();
        const outcome = readClaimOutcome(await via.ask("keys", { name: account, owner: keys.owner, active: keys.active }, steps.answerMs ?? 600_000));
        if (outcome.claimed) break;
        // Once more with the SAME keys: no second passkey is made for the name.
        await steps.failed(outcome.words);
    }
    await steps.signIn(unlocked);
    return "claimed";
};
