// THE CREATING TRANSACTION of the accept page (accept.ts): how its header
// is made, when, and what is done when the chain says the header's time
// was wrong (gofractally/psibase#2512).
//
// Its sender is the invite service's CREDENTIAL ACCOUNT, which every
// visitor of every invite sends from, many at once: so it is a HASH-MODE
// transaction (a sequence of that account could not be shared out between
// strangers). A hash-mode transaction must expire within ten seconds of
// the block that takes it, counted from the CHAIN's time: its header ends
// 8 seconds after the time of the head read from `/common/tapos/head`
// (this computer's clock is never read).
//
// IT IS PACKED HERE, in the form of doc/consensus/claims.md (sections 2, 3
// and 8), with the shared library's module transaction-bytes.ts: the node
// packs nothing of it. What is asked of the node before it is sent is its
// SIGNING HEAD (the block to name, the head's time, and the pair the
// budget for the one signature is counted in) and WHICH CODE CHECKS A KEY
// NOW. The invite's key signs for the WHOLE id of the block the
// transaction names.
//
// THE CLAIM'S CHECKER (gofractally/psibase#3275). The invite's key is a
// key no auth service has stored: its claim names the hash of the code
// that the default checker ACCOUNT of the key's type holds now, all 32
// bytes of it, which this page's host answers at `/common/checkers`. It
// is read with the head for each signing and never kept: the code an
// account holds may be replaced at any block. Where the hash cannot be
// had nothing is signed and nothing stands in for it, and the person is
// told which of two kinds it is: THIS
// NETWORK CANNOT (its host has no such list, or the list has no entry for
// that account: `NETWORK_CANNOT`, and pressing again does not mend it), or
// the network DID NOT ANSWER as it should (`NO_ANSWER`, and pressing again
// may be answered).
//
// Ten seconds is less than a person takes over a passkey. So nothing here
// is made ahead: the head is read, the header made, the transaction signed
// (with the invite's key, which asks nobody) and sent, in one go, AFTER
// the vault's window has made the passkey and told the two public keys.
// If the chain still says the time was wrong (the block it reached was
// later than this allowed for, or the head read was behind), the head is
// read again and the transaction signed again, ONCE. A second refusal of
// that kind is told as the network not confirming in time. After any
// other refusal (one that names another block than was signed among them)
// nothing is signed again by itself.
//
// The transaction is paid for out of fuel the invite carries for it. If
// the chain says that fuel did not cover it (`isFuelRefusal`), it is sent
// once more after a moment; a second such refusal is told as the
// invitation's fuel not covering the account (`OUT_OF_FUEL`).
//
// Nothing here touches the page: accept.ts gives it the node (`Node`).

// (A method's number from psio's own codec, an account's from the pages' shared one, and these five modules of the
// shared library, from their sources: none imports anything of a page. The signing head and its one reader are taken
// where the library hands them to a signer, its module tapos.ts: the one of the five that brings the format library.)
import { methodToNumber } from "../../../../../external/psio/js/src/compress-name";
import { accountNumber } from "../../../../shared-ui/lib/account-codec.ts";
import { type Checker, cannotCheckHere, checkerOf, fetchCheckers } from "../../../CommonApi/common/packages/common-lib/src/checkers";
import { readRefusal, refusalWords } from "../../../CommonApi/common/packages/common-lib/src/refusal";
import { type SigningHead, readSigningHead } from "../../../CommonApi/common/packages/common-lib/src/tapos";
import { HASH_SIGN_AHEAD_SECONDS, packSignedTransaction, packTransaction, signatureBudget, whatAKeySigns } from "../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { verifierForKeyType } from "../../../CommonApi/common/packages/common-lib/src/verifier";
// (The page's sentences that are not this file's: of the way the person chose, and of the fuel. Neither imports anything.)
import { wayWords } from "./arrival";
import { outOfFuel } from "./rows";

/**
 * The default checker ACCOUNT of the invite's key, a P-256 key, BY THE ONE TABLE of key types and their checker
 * accounts (common-lib verifier.ts, the twin of psibase/verifier): this page keeps no name of its own. The invite's
 * key is claimed with the hash of the code this account holds when the transaction is signed, as this host answers it
 * (`sendFresh`): the name is what the hash is looked up by, never what the claim carries.
 */
export const INVITE_KEY_CHECKER = verifierForKeyType("secp256r1");

export type Bytes = Uint8Array<ArrayBuffer>;
/** `detail`: the chain's own words for a refusal this page has no code for (`refusalDetail`), to be shown behind "Details". */
export type Sent = { ok: true } | { ok: false; why: string; detail?: string };
/** The creating action as the invite service gives it: names, and the packed arguments in hex. */
export type CreatingAction = { sender: string; service: string; method: string; rawData: string };
/**
 * The claim of the invite's key: the key in hex, and `account`, the NAME of the default checker account of a key of
 * its type. The account is not what the claim carries: what it carries is the hash of the code that account holds
 * when the transaction is signed, whole (`Node.checkers`).
 */
export type CreatingClaim = { account: string; rawData: string };

/** What the creating transaction needs of the node and of the invite's key. */
export type Node = {
    /** The node's signing head, asked now (`askHead`: never from a cache). */
    head(): Promise<SigningHead>;
    /** Which code checks a key, asked now (`askCheckers`: never from a cache). */
    checkers(): Promise<Checker[]>;
    /** The invite key's signature (hex) of the 86 bytes it is handed: a signer that hashes what it is given (link.ts `sign`). */
    sign(preimage: Bytes): Promise<string>;
    /** Sends the packed signed transaction and waits for its block. */
    send(signed: Bytes): Promise<Sent>;
    /** Waits so long; a timer where it is left out. */
    pause?(ms: number): Promise<void>;
};

/** The node's signing head, asked of this page's own host and never answered from a cache: packed bytes, 67 today. */
export const askHead = async (): Promise<SigningHead> => {
    const reply = await fetch("/common/tapos/head", { cache: "no-store" });
    if (!reply.ok) throw new Error(`the network did not say where its chain is (${reply.status})`);
    return readSigningHead(new Uint8Array(await reply.arrayBuffer()));
};

/**
 * Which code checks a key now, asked of this page's own host and never answered from a cache (common-lib
 * checkers.ts `fetchCheckers`): the host's list, as it is at this asking. Throws in the library's words where the
 * host did not answer one.
 */
export const askCheckers = (): Promise<Checker[]> => fetchCheckers();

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
 * What `sendFresh` says where the budget's function gives nothing: nothing is signed then, and never with a budget
 * of 0. To the person it is `NETWORK_CANNOT` (`codeOf`): pressing again never helps; these words stay for "Details".
 */
export const LIMIT_TOO_SMALL = "the chain's limit for proofs does not cover one signature";

/**
 * What `sendFresh` says where THIS NETWORK CANNOT check the invite's key: its host has no list of the code that
 * checks a key, or the list has no entry for the key type's checker account. Nothing is signed, and pressing again
 * does not mend it. Also the code the vault's window is told and the person's sentence goes by.
 */
export const NETWORK_CANNOT = "network-cannot";

/**
 * What `sendFresh` says where the list was NOT ANSWERED as it should be (no answer, another status, an answer that
 * is not the list). Nothing is signed; pressing again may be answered. Also the code, as above.
 */
export const NO_ANSWER = "no-answer";

/**
 * What the person is told of each on the invitation's page. "Press again" is said only where pressing again can
 * help; the library's own words for what happened are kept behind "Details" (`failedReply`).
 */
export const LIST_FAILED: { [code: string]: string } = {
    [NETWORK_CANNOT]: "This network cannot create accounts from invitations yet. Your invitation was not used. Tell whoever invited you.",
    [NO_ANSWER]: "The network did not answer. Your invitation was not used: press again.",
};

/**
 * What the person is told, on the invitation's page, of a failure the vault's window names by its code. (What is
 * said of the way the person chose is arrival.ts `wayWords`; what is said of the fuel is rows.ts `outOfFuel`.)
 */
export const FAILED: { [code: string]: string } = {
    "name-taken": "That name was taken a moment ago. Choose another.",
    "name-invalid": "That name cannot be an account's. Choose another.",
    "ticket-unknown": "This invitation can no longer be used.",
    "ticket-expired": "This invitation has expired.",
    closed: "This network does not take new accounts from this page yet. Tell whoever invited you.",
    "held-here": "This browser already holds an account of that name. Choose another name.",
    "not-confirmed": "The network did not confirm the account in time. Nothing was lost: press again.",
    refused: "The account was not created. Press again, or ask for a new invitation.",
    failed: "The account was not created. Press again.",
    // (The list of the code that checks a key could not be had: this network cannot, or it did not answer.)
    ...LIST_FAILED,
};

/**
 * WHAT A PRESS CAN STILL DO AFTER A FAILURE. `again`: the same press may work now, and the button is as it was.
 * `rename`: only another name can work; the name field is open and the button stays disabled until the name is
 * changed and checked anew. `stop`: nothing on this page can work; the button and the name field stay disabled,
 * with the sentence shown, until the page is loaded again (which reads everything anew).
 */
export type After = "again" | "rename" | "stop";

/**
 * The kind of EVERY failure the page has a sentence for, AS DATA BESIDE THE SENTENCE: FAILED's codes, the three of
 * the chosen way (arrival.ts `wayWords`) and the fuel's (`OUT_OF_FUEL`). The button goes by this table and never by
 * a sentence's words; that each sentence says what its kind does is held by after-failure.test.ts.
 */
export const AFTER: { [code: string]: After } = {
    "not-confirmed": "again",
    refused: "again",
    failed: "again",
    [NO_ANSWER]: "again",
    noWindow: "again",
    cancelled: "again",
    "name-taken": "rename",
    "name-invalid": "rename",
    "held-here": "rename",
    [NETWORK_CANNOT]: "stop",
    closed: "stop",
    "ticket-unknown": "stop",
    "ticket-expired": "stop",
    unsupported: "stop",
    [OUT_OF_FUEL]: "stop",
};

/**
 * What the page says of the failure `code`, and what a press can still do after it. `said`: the way the person
 * chose, and who would be asked for a new invitation (for the fuel's sentence). A word that is no code of the
 * page's is `failed`'s.
 */
export const failureOf = (code: string, said: { otherWay: boolean; fromHost: boolean; inviter: string }): { text: string; after: After } => {
    const known = Object.hasOwn(AFTER, code) ? code : "failed";
    const text =
        known === OUT_OF_FUEL
            ? outOfFuel(said.fromHost, said.inviter)
            : known === "noWindow" || known === "cancelled" || known === "unsupported"
              ? wayWords(said.otherWay)[known]
              : FAILED[known]!;
    return { text, after: AFTER[known]! };
};

/**
 * THE BUTTON AND THE NAME FIELD, for the name the field holds now. `busy`: the vault's window is open for a press
 * already made. `checked`, `free`: the name the last check answered for, and its answer. `after`, `failedName`: what
 * the last failure left (`AFTER`) and the name it was for; neither: nothing failed yet.
 *
 * `press`: the button can be pressed. `field`: the name can be typed. `reason`: the failure's sentence is why the
 * button cannot be pressed for this name, and stays shown.
 */
export const formOf = (name: string, now: { busy: boolean; checked: string; free: boolean; after?: After; failedName?: string }): { press: boolean; field: boolean; reason: boolean } => {
    const stopped = now.after === "stop";
    // (The earlier "is free" is not kept for the name that just failed: only another name is pressed.)
    const sameName = now.after === "rename" && name === now.failedName;
    return { press: !stopped && !sameName && !now.busy && now.free && now.checked === name, field: !stopped && !now.busy, reason: stopped || sameName };
};

/**
 * What is said where the hash of the code that checks a key could not be had (`e`: what reading it threw): one of
 * the two kinds (common-lib checkers.ts `cannotCheckHere`), with the library's or the browser's own words as `detail`.
 */
const notChecked = (e: unknown): { ok: false; why: string; detail?: string } => {
    const detail = refusalDetail(e instanceof Error ? e.message : String(e), undefined);
    return { ok: false, why: cannotCheckHere(e) ? NETWORK_CANNOT : NO_ANSWER, ...(detail === undefined ? {} : { detail }) };
};

/** `name` as an account's number; throws for a name that is none. */
const accountOf = (name: string): bigint => {
    const account = accountNumber(name);
    if (account === 0n) throw new Error(`${name} is not an account's name`);
    return account;
};

/** The bytes `hex` writes; throws for text that is not whole bytes in hex. */
const bytesOf = (hex: string): Bytes => {
    if (!/^(?:[0-9a-f]{2})*$/i.test(hex)) throw new Error(`${hex.slice(0, 16)} is not bytes in hex`);
    return Uint8Array.from(hex.match(/../g) ?? [], (pair) => parseInt(pair, 16));
};

/**
 * Sends `action` as a hash-mode transaction made NOW: reads the head,
 * makes the header from the head's time, signs, sends. On a refusal of the
 * header's time, once more from a head read again. Anything else the chain
 * says is returned as it is; two refusals of the time are `NOT_IN_TIME`.
 *
 * Each signing reads the head ONCE and is made of that head alone: the
 * time its header ends at, the block it names, the pair its budget is
 * counted in (the smallest that covers the one signature), and the id of
 * the block the key signs for. Where the chain's limit does not cover one
 * signature nothing is signed: `LIMIT_TOO_SMALL`. A name that is no
 * account's, or bytes that are not hex, throw before the node is asked
 * anything.
 *
 * Each signing also reads, ONCE, which code checks a key: what the claim
 * names is the hash of the code `claim.account` holds at that reading, so
 * a second signing carries what the host answers then. Where that hash
 * cannot be had nothing is signed and nothing is sent, and what is said
 * is one of two kinds (common-lib checkers.ts `cannotCheckHere`):
 * `NETWORK_CANNOT` where the host has no such list or the list has no
 * entry for the account, `NO_ANSWER` for a list that was not answered as
 * it should be. The library's or the browser's own words go with either
 * as `detail`. (A head that cannot be read throws.)
 */
export const sendFresh = async (node: Node, action: CreatingAction, claim: CreatingClaim): Promise<Sent> => {
    const pause = node.pause ?? ((ms: number) => new Promise<void>((resolve) => setTimeout(resolve, ms)));
    // (What every signing of it carries, as the chain has it: names as numbers, hex as bytes.)
    const actions = [{ sender: accountOf(action.sender), service: accountOf(action.service), method: methodToNumber(action.method), rawData: bytesOf(action.rawData) }];
    const checkerAccount = accountOf(claim.account);
    const key = bytesOf(claim.rawData);
    // (Each kind of refusal has its own one more try: at most four sendings.)
    let forTime = 1;
    let forFuel = 1;
    for (;;) {
        const head = await node.head();
        const claimBudget = signatureBudget(head.claimGasLimit, head.claimGasSetup, 1);
        if (claimBudget === null) return { ok: false, why: LIMIT_TOO_SMALL, detail: LIMIT_TOO_SMALL };
        // (The hash of the code the key type's checker account holds now: of this reading, for this signing alone.)
        let verifier: Uint8Array;
        try {
            verifier = checkerOf(await node.checkers(), checkerAccount).codeHash;
        } catch (e) {
            return notChecked(e);
        }
        const packed = packTransaction({
            tapos: { expiration: head.headTime + BigInt(HASH_SIGN_AHEAD_SECONDS), flags: 0, refBlockIndex: head.refBlockIndex, claimBudget },
            actions,
            claims: [{ verifier, rawData: key }],
        });
        // (The signing is handed the head the header was made of: it refuses any other's block.)
        const { preimage } = await whatAKeySigns(packed, head);
        const proof = bytesOf(await node.sign(new Uint8Array(preimage)));
        const sent = await node.send(new Uint8Array(packSignedTransaction(packed, [proof])));
        if (sent.ok) return sent;
        if (isTimeRefusal(sent.why)) {
            if (forTime++ >= SIGNINGS) return { ok: false, why: NOT_IN_TIME };
        } else if (isFuelRefusal(sent.why)) {
            if (forFuel++ >= SIGNINGS) return { ok: false, why: OUT_OF_FUEL };
            await pause(FUEL_PAUSE_MS);
        } else return sent;
    }
};

// ------------------------------------------------ a refusal with no code
//
// The creating push can be answered "received, tried, NOT applied" (HTTP 200 with an outcome that is not `ok`) for a
// reason this page has no words for. The person is told plainly that the account was not made and to press again;
// THE CHAIN'S OWN WORDS ARE KEPT, for whoever is asked to help: written to the console once, and shown behind
// "Details" under the sentence, here and in the vault's window. As text, bounded, and with nothing of the
// invitation's secret, of a private key or of an address's fragment in them.

/** The most of the chain's words that is kept. */
export const MAX_DETAIL = 500;

/**
 * The chain's words for a push that was not applied: its outcome and its error, as one line of plain text of at
 * most `MAX_DETAIL` characters. Every one of `secrets` (the invitation's secret, in any spelling given), anything
 * that is written as a private key, and the fragment of any address are taken out. Undefined: it said nothing.
 */
export const refusalDetail = (outcome: unknown, error: unknown, secrets: readonly string[] = []): string | undefined => {
    const parts = [outcome, error].filter((part): part is string => typeof part === "string" && part.trim() !== "");
    if (!parts.length) return undefined;
    // eslint-disable-next-line no-control-regex
    let text = parts.join(": ").replace(/[\u0000-\u001f\u007f-\u009f\u200b-\u200f\u202a-\u202e\u2066-\u2069]+/g, " ");
    // (An address's fragment first, whole; then the secret wherever else it is written.)
    text = text.replace(/(https?:\/\/[^\s#"']+)#[^\s"']*/g, "$1");
    for (const secret of secrets) if (secret.length >= 4) text = text.split(secret).join("[not shown]");
    text = text
        .replace(/PVT_[A-Za-z0-9_]+/g, "[not shown]")
        .replace(/\s+/g, " ")
        .trim();
    return text.length > MAX_DETAIL ? `${text.slice(0, MAX_DETAIL - 1)}…` : text;
};

/** What a 2xx answer to the creating push says: applied, or why not, with the chain's words kept. */
export const pushAnswer = (said: { outcome?: unknown; error?: unknown } | null | undefined, secrets: readonly string[] = []): Sent => {
    if (said?.outcome === "ok") return { ok: true };
    const detail = refusalDetail(said?.outcome, said?.error, secrets);
    return { ok: false, why: typeof said?.error === "string" && said.error ? said.error : "refused", ...(detail === undefined ? {} : { detail }) };
};

/**
 * How the invite's page reads the 2xx answers to its pushes: each through `pushAnswer`, with the link's `secret`
 * named in both spellings a link carries it in (as it is, and percent-encoded), so that neither is ever written
 * out with the chain's words. THE FIRST answer that was not applied is told to `warn`, once, with the kept words
 * alone: for whoever is asked to help.
 */
export const pushReader = (warn: (...said: unknown[]) => void): ((said: { outcome?: unknown; error?: unknown } | null | undefined, secret: string) => Sent) => {
    let warned = false;
    return (said, secret) => {
        const answer = pushAnswer(said, [secret, encodeURIComponent(secret)]);
        if (!answer.ok && !warned) {
            warned = true;
            warn("The chain did not apply the transaction:", answer.detail ?? "(it said nothing)");
        }
        return answer;
    };
};

/** What the chain said, as one of the codes the vault's sign-up page has words for. */
export const codeOf = (why: string): string => {
    // (The list of the code that checks a key could not be had: each kind is its own code, with its own sentence.)
    if (why === NETWORK_CANNOT || why === NO_ANSWER) return why;
    // (The chain's limit does not cover one signature: this network cannot, and another press does not change it.)
    if (why === LIMIT_TOO_SMALL) return NETWORK_CANNOT;
    // (The chain twice refused the transaction's own time, not the invite: nothing was made; the person presses again.)
    if (why === NOT_IN_TIME) return "not-confirmed";
    if (why === OUT_OF_FUEL) return "refused";
    if (/already exists|name.*taken|account.*exists/i.test(why)) return "name-taken";
    if (/cannot be used to create more accounts|does not exist|credential|expired/i.test(why)) return "ticket-unknown";
    if (why === "closed") return "closed";
    if (why === "unreachable") return "not-confirmed";
    if (/invalid account name|name/i.test(why)) return "name-invalid";
    return "refused";
};

/**
 * What the vault's window is told of a creation that failed: the code, and THE CHAIN'S WORDS ONLY FOR A REFUSAL
 * THAT HAS NO CODE (one with a code has its own sentence, and the fuel's has its own too). The words for a list of
 * checkers that could not be had, and for a limit that does not cover one signature, go with their code too: they
 * are the library's and this file's own, for whoever is asked to help.
 */
export const failedReply = (sent: { why: string; detail?: string }): { created: false; code: string; detail?: string } => {
    const code = codeOf(sent.why);
    const withWords = (code === "refused" && sent.why !== OUT_OF_FUEL) || code === NETWORK_CANNOT || code === NO_ANSWER;
    return { created: false, code, ...(withWords && sent.detail ? { detail: sent.detail } : {}) };
};

/**
 * The words behind "Details" for a failure the vault's window tells back as `code`: those of THIS page's last
 * creation or early check (`last`: what `failedReply` or `earlyCheck` gave), and only where that ended in the same
 * code. A failure the vault's window found by itself has no words here.
 */
export const detailFor = (code: unknown, last: { code: string; detail?: string } | undefined): string | undefined => (last && last.code === code ? last.detail : undefined);

// ------------------------------------------------ before a passkey is made
//
// The vault's window makes the passkey, and a passkey made for a name takes the place of the one a passkey manager
// keeps for that name. So BEFORE it makes one it asks this page where the sign-up stands, and this page says, with
// the rest, whether THIS NETWORK CAN CHECK THE INVITE'S KEY AT ALL: a creating transaction that could never be
// signed must not cost the person a passkey.

/**
 * THE EARLY CHECK of this host's list of the code that checks a key, for the checker account `account`. Nothing
 * where the list has its entry; else what the vault's window is told, as for a creation that failed for the same
 * reason (`failedReply`: `network-cannot` or `no-answer`, with the words for "Details"). A CHECK ONLY: it answers
 * no hash and keeps none, and the creating transaction reads the list again when it is signed (`sendFresh`).
 */
export const earlyCheck = async (checkers: Node["checkers"], account: string): Promise<ReturnType<typeof failedReply> | undefined> => {
    const checkerAccount = accountOf(account);
    try {
        checkerOf(await checkers(), checkerAccount);
        return undefined;
    } catch (e) {
        return failedReply(notChecked(e));
    }
};

/**
 * Where the sign-up stands, as the vault's window is told before it makes a passkey: it goes on only for
 * `not-confirmed`. `state`: the invite's, as the chain has it now. `list`: what `earlyCheck` answered. `name`: what
 * the chain says of the name. An invite that is not open is said first; then a list that could not be had (another
 * name does not mend that); then the name.
 */
export const standingOf = (state: string, list: ReturnType<typeof failedReply> | undefined, name: { ok: boolean; taken: boolean }): ReturnType<typeof failedReply> => {
    if (state !== "open") return { created: false, code: state === "expired" ? "ticket-expired" : "ticket-unknown" };
    if (list) return list;
    return { created: false, code: name.ok ? "not-confirmed" : name.taken ? "name-taken" : "name-invalid" };
};

/**
 * THE THREE READINGS, made together, and what the vault's window is told of them (`standingOf`). `read.state`: the
 * invite's state now; `read.checkers`: this host's list, for `earlyCheck` of `account`; `read.name`: what the chain
 * says of the name. NO PASSKEY IS MADE WHERE NOTHING COULD BE READ: a reading that throws is `no-answer` (pressing
 * again may be answered), with what it said for "Details", and never `not-confirmed`, on which the window goes on.
 */
export const standingNow = async (
    read: { state: () => Promise<string>; checkers: Node["checkers"]; name: () => Promise<{ ok: boolean; taken: boolean }> },
    account: string,
): Promise<ReturnType<typeof failedReply>> => {
    try {
        const [state, list, name] = await Promise.all([read.state(), earlyCheck(read.checkers, account), read.name()]);
        return standingOf(state, list, name);
    } catch (e) {
        const detail = refusalDetail(e instanceof Error ? e.message : String(e), undefined);
        return failedReply({ why: NO_ANSWER, ...(detail === undefined ? {} : { detail }) });
    }
};
