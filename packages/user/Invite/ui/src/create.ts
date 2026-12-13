// THE CREATING TRANSACTION of the accept page (accept.ts): how its header
// is made, when, and what is done when the chain says the header's time
// was wrong (gofractally/psibase#2512).
//
// Its sender is the invite service's CREDENTIAL ACCOUNT, which every
// visitor of every invite sends from, many at once: so it is a HASH-MODE
// transaction (a sequence of that account could not be shared out between
// strangers). A hash-mode transaction must expire within ten seconds of
// the block that takes it, counted from the CHAIN's time: its header is
// the shared library's `hashTapos` of the head read from
// `/common/tapos/head` (the head block's time + 8 seconds; this computer's
// clock is never read).
//
// Ten seconds is less than a person takes over a passkey. So nothing here
// is made ahead: the head is read, the header made, the transaction signed
// (with the invite's key, which asks nobody) and sent, in one go, AFTER
// the vault's window has made the passkey and told the two public keys.
// If the chain still says the time was wrong (the block it reached was
// later than this allowed for, or the head read was behind), the head is
// read again and the transaction signed again, ONCE. A second refusal of
// that kind is told as the network not confirming in time.
//
// The transaction is paid for out of fuel the invite carries for it. If
// the chain says that fuel did not cover it (`isFuelRefusal`), it is sent
// once more after a moment; a second such refusal is told as the
// invitation's fuel not covering the account (`OUT_OF_FUEL`).
//
// Nothing here touches the page: accept.ts gives it the node (`Node`).

// (This one module of the shared library, from its source, as the vault's page takes it: it imports nothing.)
import { readRefusal, refusalWords } from "../../../CommonApi/common/packages/common-lib/src/refusal";
import { type HeadTapos, type Tapos, hashTapos } from "../../../CommonApi/common/packages/common-lib/src/tapos";

export type Bytes = Uint8Array<ArrayBuffer>;
export type Sent = { ok: true } | { ok: false; why: string };
export type CreatingAction = { sender: string; service: string; method: string; rawData: string };

/** The transaction as `/common/pack/Transaction` reads it. */
export type Unsigned = { tapos: Tapos; actions: CreatingAction[]; claims: { service: string; rawData: string }[] };

/** What the creating transaction needs of the node and of the invite's key. */
export type Node = {
    /** The node's head, asked now (`/common/tapos/head`, never from a cache). */
    head(): Promise<HeadTapos>;
    /** `/common/pack/Transaction` */
    pack(transaction: Unsigned): Promise<Bytes>;
    /** The invite key's signature of the packed transaction. */
    sign(packed: Bytes): Promise<string>;
    /** `/common/pack/SignedTransaction` */
    packSigned(signed: { transaction: Unsigned; proofs: string[] }): Promise<Bytes>;
    /** Sends it and waits for its block. */
    send(signed: Bytes): Promise<Sent>;
    /** Waits so long; a timer where it is left out. */
    pause?(ms: number): Promise<void>;
};

/**
 * Whether the chain's words say that a hash-mode transaction's time was
 * wrong for the block it reached: expired by then, or expiring more than
 * ten seconds after it. Such a transaction was not applied and never will
 * be; the same actions under a new header may be.
 */
export const isTimeRefusal = (why: string): boolean =>
    why.includes("transaction has expired") || why.includes("transaction was submitted too early") || why.includes("The transaction expired before it was in a block");

/**
 * What a reply to a pushed transaction that is NOT a 2xx says, as `send`
 * tells it. The node refuses a transaction it will not even try (its
 * header's time among the reasons) with status 500 and its one answer for
 * a refusal (common-lib refusal.ts), whose words are the service's
 * own: "transaction was submitted too early: ...". Those words are kept
 * when they refuse the time, so that it is signed again; a 401 or 403 is a
 * network that takes nothing from this page ("closed"); of anything else
 * nothing is known but that no answer came ("unreachable").
 */
export const refusalOf = (status: number, body: string): string => {
    if (status === 401 || status === 403) return "closed";
    if (status !== 500) return "unreachable";
    let words: string;
    try {
        words = refusalWords(readRefusal(body));
    } catch {
        return "unreachable";
    }
    return isTimeRefusal(words) ? words : "unreachable";
};

/**
 * Whether the chain's words say that THE INVITATION'S PREPAID FUEL did not
 * cover the transaction: the payer of the creating transaction is the
 * credential's reserve (`cred-sys.<the credential's id>`), filled when the
 * invite was made with what the invite service reckoned the transaction
 * costs (`invite::getGiftCost`). A transaction refused so was tried and
 * not applied: nothing was charged and nothing made. What it is charged
 * for includes the time it took, which is not the same twice (a node that
 * has just started runs the services for the first time), so it is sent
 * once more, after a moment. If it is refused again, the reserve is too
 * small at today's prices, and only whoever made the invite can make
 * another.
 */
export const isFuelRefusal = (why: string): boolean => /(^|[^.\w-])cred-sys\.\d+ has insufficient resource balance/.test(why);

/** What `sendFresh` says when the invitation's prepaid fuel was refused twice. */
export const OUT_OF_FUEL = "invite-fuel";

/** How long before the one more try after a refusal for fuel. */
export const FUEL_PAUSE_MS = 1500;

/** How many times the creating transaction is signed at most: once, and once more after a refusal of its time. */
export const SIGNINGS = 2;

/** What `sendFresh` says when both signings were refused for their time. */
export const NOT_IN_TIME = "not-in-time";

/**
 * Sends `action` as a hash-mode transaction made NOW: reads the head,
 * makes the header from the head's time, signs, sends. On a refusal of the
 * header's time, once more from a head read again. Anything else the chain
 * says is returned as it is; two refusals of the time are `NOT_IN_TIME`.
 */
export const sendFresh = async (node: Node, action: CreatingAction, claim: { service: string; rawData: string }): Promise<Sent> => {
    const pause = node.pause ?? ((ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms)));
    // (Each kind of refusal has its own one more try: at most four sendings.)
    let forTime = 1;
    let forFuel = 1;
    for (;;) {
        const transaction: Unsigned = { tapos: hashTapos(await node.head()), actions: [action], claims: [claim] };
        const proof = await node.sign(await node.pack(transaction));
        const sent = await node.send(await node.packSigned({ transaction, proofs: [proof] }));
        if (sent.ok) return sent;
        if (isTimeRefusal(sent.why)) {
            if (forTime++ >= SIGNINGS) return { ok: false, why: NOT_IN_TIME };
        } else if (isFuelRefusal(sent.why)) {
            if (forFuel++ >= SIGNINGS) return { ok: false, why: OUT_OF_FUEL };
            await pause(FUEL_PAUSE_MS);
        } else return sent;
    }
};
