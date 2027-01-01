// OPENING SIGN-UP ON THE CHAIN from the admin page: the sign-up account is
// made on the key the node signs as it with, given fuel, accepts the
// network's token (its own act, which the node signs), and is given a
// balance to hand out. What is the PRODUCER'S ACCOUNT's to do (making the
// account, paying it) is two transactions sent as that account. For each,
// the admin's passkey is touched ONCE; then the chain's head is read, and
// which code checks the key now (the node's list of key checkers: the
// claim names that code by its hash), and the transaction is built here for
// them (the page's wasm); what a key signs for it is signed by the key of
// the node's vault that signs for the producer's account
// (`node.account.producer`), and it is pushed and waited for until it is
// in a block (src/lib/producer-send.ts: the order). No key is in the page,
// and no id of a checker is kept from one transaction to the next.
//
// WHO BILLS IS THE CHAIN'S TO SAY (src/lib/billing.ts): the fuel is paid
// into what the account Transact names holds for the sign-up account. On a
// network with no billing service the account is made with no fuel payment,
// and that is all: there is no token to accept or to hand out. The caller
// hands in what the chain said, asked at the click; the chain is not asked
// about it here.
//
// Nothing here needs the producers' own authority (`root`): an account may
// make another of eight characters or more.
//
// The transactions are SEQUENCED (gofractally/psibase#2512).
import { fetchCheckers, siblingUrl } from "@psibase/common-lib";
import { readSigningHead } from "@psibase/common-lib/tapos";
import { transactions } from "wasm-transpiled";

import { adminFetch } from "./admin-fetch";
import { type Passkeys, fromBase64Url, toBase64Url } from "./admin-login";
import { signupPayments } from "./billing";
import { type BuilderHead, sendAsProducer, signingHead } from "./producer-send";
import { pushToBlock } from "./push-to-block";
import { type InviterInfo, signupAdmin } from "./signup-admin";
import { vaultAdmin } from "./vault-admin";
import { accountKeyPem } from "./vault-key";

/** The vault's key for the producer's account (rust/node/psinode/VAULT.md, section 4). */
export const PRODUCER_ACCOUNT_KEY = "node.account.producer";

export interface OpenSignup {
    /** The producer's account: the node's configured producer name. */
    producer: string;
    /** What the sign-up account is given as fuel, and to hand out, as decimals of the network's token (not used where the network has no billing service). */
    fuel: string;
    balance: string;
    passkeys: Passkeys;
    /** A test node (the vault's view says `development`): no passkey is asked for. */
    development: boolean;
    /** What is being done now, for the page to say. */
    progress: (words: string) => void;
}

const post = async (path: string, body: unknown): Promise<Response> => {
    const reply = await fetch(path, {
        method: "POST",
        credentials: "same-origin",
        cache: "no-store",
        headers: { "Content-Type": "application/json" },
        body: JSON.stringify(body),
    });
    if (!reply.ok) {
        const said = await reply.json().catch(() => undefined);
        throw new Error(typeof said?.error === "string" ? said.error : `The node refused the request (${reply.status}).`);
    }
    return reply;
};

/** Who signs as the producer's account, and how the page is told what is being done. */
export interface AsProducer {
    /** The producer's account: the node's configured producer name. */
    producer: string;
    passkeys: Passkeys;
    /** A test node (the vault's view says `development`): no passkey is asked for. */
    development: boolean;
    /** What is being done now, for the page to say. */
    progress: (words: string) => void;
}

/**
 * TRANSACTIONS AS THE PRODUCER'S ACCOUNT: `send` asks for ONE TOUCH of the
 * admin's passkey, THEN reads the chain's signing head and the node's list
 * of key checkers, builds the transaction for them (the page's wasm), has
 * what a key signs for it signed by the vault's key for the producer's
 * account, pushes it and waits until it is in a block
 * (src/lib/producer-send.ts). `producerKey`: that key's public half, the
 * key of the transaction's claim. `build` is handed the head and
 * `checker`, the hash of the code that checks that key AT THIS SENDING (32
 * bytes), which the claim names: it gives both to the builder as they are.
 *
 * The list is asked of the chain's own host, where the head is asked, by
 * the shared library's one request for it (`fetchCheckers`: never of a
 * cache). It is answered to anybody, so nothing of the admin goes with it.
 */
export const asProducer = async (how: AsProducer) => {
    const vault = vaultAdmin();
    const producerKey = await accountKeyPem(post, PRODUCER_ACCOUNT_KEY);
    const send = (what: string, build: (at: BuilderHead, checker: Uint8Array) => Uint8Array) =>
        sendAsProducer({
            what,
            producer: how.producer,
            key: producerKey,
            ...(how.development ? {} : { touch: () => vault.touch(how.passkeys) }),
            head: () => signingHead((address, init) => adminFetch(address, init), siblingUrl(null, "transact", "/common/tapos/head"), readSigningHead),
            checkers: () => fetchCheckers(siblingUrl(null, "transact")),
            build,
            sign: async (signedHash, touch) => {
                const body = { label: PRODUCER_ACCOUNT_KEY, value: toBase64Url(signedHash), ...(touch ? { touch } : {}) };
                const answer = await (await post("/vault/sign-as-accounts", body)).json();
                return (Array.isArray(answer?.signatures) ? answer.signatures : []).map((s: string) => fromBase64Url(s));
            },
            push: (transaction, proofs) =>
                pushToBlock(
                    (address, init) => adminFetch(address, init as never),
                    siblingUrl(null, "transact", "/push_transaction?wait_for=block"),
                    transactions.signed(transaction, proofs),
                ),
            progress: how.progress,
        });
    return { send, producerKey };
};

/**
 * `billing`: who bills, as the chain said at this click: the account, or
 * `null` where it names none (src/lib/billing.ts, the caller's ask).
 */
export const openSignup = async (billing: string | null, how: OpenSignup): Promise<void> => {
    const signup = signupAdmin();
    const info: InviterInfo = await signup.inviter();
    if (!info.key) throw new Error(info.unavailable ?? "The node's vault gave no key for the sign-up account.");
    const pays = signupPayments(billing, info, how);
    const { send, producerKey } = await asProducer(how);

    if (!info.ready) {
        if (info.exists)
            throw new Error(`The account ${info.account} exists with another key: this node cannot sign as it. Choose another name for the sign-up account.`);
        await send(`Making the account ${info.account}`, (at, checker) =>
            transactions.makeSignupAccount(how.producer, producerKey, checker, info.account, info.key, pays?.fuel, at),
        );
    }
    if (!pays) {
        how.progress("Done.");
        return;
    }
    const { token, balance } = pays;
    how.progress(`${info.account} accepts the network's token.`);
    for (let i = 0; ; i += 1) {
        try {
            await signup.accept();
            break;
        } catch (e) {
            // (The node's own view of the chain is a block behind for a moment.)
            if (i >= 20) throw e;
            await new Promise((done) => setTimeout(done, 500));
        }
    }
    await new Promise((done) => setTimeout(done, 4000));
    if (balance > 0n)
        await send(`Paying ${how.balance} to ${info.account}`, (at, checker) =>
            transactions.pay(how.producer, producerKey, checker, info.account, token, balance, "for the sign-up account to give", at),
        );
    how.progress("Done.");
};
