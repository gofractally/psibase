// OPENING SIGN-UP ON THE CHAIN from the admin page: the sign-up account is
// made on the key the node signs as it with, given fuel, accepts the
// network's token (its own act, which the node signs), and is given a
// balance to hand out. What is the PRODUCER'S ACCOUNT's to do (making the
// account, paying it) is two transactions sent as that account. Each is
// built here (the page's wasm), its digest is signed by the key of the
// node's vault that signs for the producer's account
// (`node.account.producer`) after ONE TOUCH of the admin's (their passkey;
// on a node whose admin is a secret key, the key, asked for in its box:
// producer-touch.ts), and it is pushed and waited for until it is in a
// block. No key is in the page.
//
// Nothing here needs the producers' own authority (`root`): an account may
// make another of eight characters or more.
//
// The transactions are SEQUENCED (gofractally/psibase#2512): a person's
// touch may take longer than the few seconds a hash-mode one lives.
import { siblingUrl } from "@psibase/common-lib";
import { transactions } from "wasm-transpiled";

import { adminFetch } from "./admin-fetch";
import { fromBase64Url, toBase64Url } from "./admin-login";
import { type AdminTouch, refusedError, signingTouch, signingWords } from "./producer-touch";
import { pushToBlock } from "./push-to-block";
import { type InviterInfo, signupAdmin } from "./signup-admin";
import { amountUnits } from "./signup-amounts";
import { vaultAdmin } from "./vault-admin";
import { accountKeyPem } from "./vault-key";

/** The vault's key for the producer's account (rust/node/psinode/VAULT.md, section 4). */
export const PRODUCER_ACCOUNT_KEY = "node.account.producer";

export interface OpenSignup {
    /** The producer's account: the node's configured producer name. */
    producer: string;
    /** What the sign-up account is given as fuel, and to hand out, as decimals of the network's token. */
    fuel: string;
    balance: string;
    /** This node's touch (the page's `useVaultTouch()`): the admin's passkey, or the box that asks for the admin's secret key. */
    admin: AdminTouch;
    /** A test node (the vault's view says `development`): neither a passkey nor a secret key is asked for. */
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

/** The chain's head, for a transaction signed now. */
const head = async () => {
    const reply = await adminFetch(siblingUrl(null, "transact", "/common/tapos/head"), {
        method: "GET",
        headers: { Accept: "application/json" },
    });
    if (!reply.ok) throw new Error(`The chain did not say where its head is (${reply.status}).`);
    const h = await reply.json();
    const seconds = Math.floor(Date.parse(h.time) / 1000);
    if (!Number.isInteger(h.refBlockIndex) || !Number.isInteger(h.refBlockSuffix) || !Number.isFinite(seconds))
        throw new Error("The chain's answer about its head is not one.");
    return { refBlockIndex: h.refBlockIndex as number, refBlockSuffix: h.refBlockSuffix as number, timeSeconds: seconds };
};

/** Who signs as the producer's account, and how the page is told what is being done. */
export interface AsProducer {
    /** The producer's account: the node's configured producer name. */
    producer: string;
    /** This node's touch (the page's `useVaultTouch()`): the admin's passkey, or the box that asks for the admin's secret key. */
    admin: AdminTouch;
    /** A test node (the vault's view says `development`): neither a passkey nor a secret key is asked for. */
    development: boolean;
    /** What is being done now, for the page to say. */
    progress: (words: string) => void;
}

/**
 * TRANSACTIONS AS THE PRODUCER'S ACCOUNT: `send` builds one (the page's
 * wasm, given the chain's head), has its digest signed by the vault's key
 * for the producer's account after ONE TOUCH of the admin's (`how.admin`:
 * the passkey, or the secret key asked for; taken again for each
 * transaction), pushes it and waits until it is in a block. `producerKey`:
 * that key's public half, which a builder names as the transaction's claim.
 */
export const asProducer = async (how: AsProducer) => {
    const vault = vaultAdmin();
    const producerKey = await accountKeyPem(post, PRODUCER_ACCOUNT_KEY);
    const send = async (what: string, build: (at: Awaited<ReturnType<typeof head>>) => Uint8Array) => {
        how.progress(signingWords(what, how));
        const transaction = build(await head());
        const digest = new Uint8Array(await crypto.subtle.digest("SHA-256", transaction as BufferSource));
        const body = {
            label: PRODUCER_ACCOUNT_KEY,
            value: toBase64Url(digest),
            ...(await signingTouch(how, vault)),
        };
        // (What the vault refuses names a passkey: on a node whose admin is a secret key it is said of the key.)
        const signed = await post("/vault/sign-as-accounts", body).catch((e: unknown) => {
            throw refusedError(how.admin, e);
        });
        const answer = await signed.json();
        const proofs = (Array.isArray(answer?.signatures) ? answer.signatures : []).map((s: string) => fromBase64Url(s));
        if (proofs.length !== 1 || proofs[0].length !== 64) throw new Error("The node's vault gave no signature.");
        how.progress(`${what}: sent, waiting for a block.`);
        const trace = await pushToBlock(
            (address, init) => adminFetch(address, init as never),
            siblingUrl(null, "transact", "/push_transaction?wait_for=block"),
            transactions.signed(transaction, proofs),
        );
        if (trace.error) throw new Error(`${what}: ${trace.error}`);
    };
    return { send, producerKey };
};

export const openSignup = async (how: OpenSignup): Promise<void> => {
    const signup = signupAdmin();
    const info: InviterInfo = await signup.inviter();
    if (!info.key) throw new Error(info.unavailable ?? "The node's vault gave no key for the sign-up account.");
    if (info.token == null || info.precision == null)
        throw new Error("This network bills in no token yet: there is nothing to give the sign-up account.");
    const token = info.token;
    const fuel = amountUnits(how.fuel, info.precision);
    const balance = amountUnits(how.balance, info.precision);
    const { send, producerKey } = await asProducer(how);

    if (!info.ready) {
        if (info.exists)
            throw new Error(`The account ${info.account} exists with another key: this node cannot sign as it. Choose another name for the sign-up account.`);
        await send(`Making the account ${info.account}`, (at) =>
            transactions.makeSignupAccount(how.producer, producerKey, info.account, info.key, token, fuel, at),
        );
    }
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
        await send(`Paying ${how.balance} to ${info.account}`, (at) =>
            transactions.pay(how.producer, producerKey, info.account, token, balance, "for the sign-up account to give", at),
        );
    how.progress("Done.");
};
