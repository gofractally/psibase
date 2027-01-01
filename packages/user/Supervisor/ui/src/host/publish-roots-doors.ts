// The browser's side of ./publish-roots.ts, for the `/host.html` frame: the vault's frame, the node, this origin's
// storage. Loaded only for the dock's `key-rows` request (host-entry.ts).
import { type Refusal, readRefusal, refusalWords } from "../../../../CommonApi/common/packages/common-lib/src/refusal";
import { siblingUrl } from "@psibase/common-lib/rpc";
import { fetchHead } from "@psibase/common-lib/tapos";

import { AUTH_SERVICE, RECORD_PATH, RECORD_TYPE, type RecordKey, recordOf, recordRequest } from "../../../../Vault/ui/src/auth-record";
import { answeredBytes, sameBytes } from "./app-keys";
import { bytesOfCall } from "./call-bytes";
import { failure } from "./failure";
import { GRAPHQL, createPql } from "./pql";
import { ACCOUNT_MARK, MARKS_TABLE, ROOTS_MARK_KEY, appOfMarkKey, isOtherMark, isRemovedMark, markKey, removedMark, rootsQuery, rootsRowOf } from "./publications";
import { noteResponse, noteSending } from "./signed-log";
import { HOST_OWN_APP } from "./storage-keys";
import { MAX_PAGE, indexedDbBackend } from "./tables";
import { KEY_ROOTS, NO_DIRECTORY, type KeyRow, OutcomeUnknown, type RootsDoors } from "./publish-roots";

const text = new TextEncoder();
/**
 * THE HOST'S OWN TABLE OF MARKS for an account on a chain (./publications.ts `MARKS_TABLE`). Its rows are kept under
 * `HOST_OWN_APP` (./storage-keys.ts), a name no account can have, so no app's table call names them.
 * ONE BACKEND AN ACCOUNT AND CHAIN, for as long as this frame lives: one connection to the database, opened at the
 * first call and again after it was closed (./tables.ts). Not one a call, and not one a request of the dock's.
 */
const backends = new Map<string, ReturnType<typeof indexedDbBackend>>();
const marksOf = (chain: string, account: string) => {
    const name = `${chain}:${account}`;
    let backend = backends.get(name);
    if (!backend) backends.set(name, (backend = indexedDbBackend(chain, account)));
    return backend(HOST_OWN_APP, MARKS_TABLE);
};
/**
 * THE KEYS OF APPS' MARKS LIE STRICTLY BETWEEN THESE TWO: the key of the account's own mark (an app's key is that
 * one with the app's name after it), and the same bytes with the last one a step higher. The other keys of the table
 * (the older roots', the refusals') lie outside.
 */
const APPS_AFTER = markKey(ACCOUNT_MARK);
const APPS_BEFORE = APPS_AFTER.map((byte, at) => (at === APPS_AFTER.length - 1 ? byte + 1 : byte));
/**
 * THE MARKS OF APPS, FOR THE TWO LISTS (`held`, `others`): ONE PAGE of the table over the keys of apps' marks, in the
 * order of the keys. THE MOST IS THE STORE'S OWN MOST OF A PAGE (./tables.ts `MAX_PAGE`).
 * WHAT ONE READ TOUCHES, whatever else the table and the store hold: at most `MAX_PAGE` + 1 rows (the page, and the
 * one row after it that says there are more), and the table's first key (the page's own look at what precedes it).
 * MARKS PAST THE MOST (a device that holds marks for more apps than that): they are not in the lists. WHAT IS ABSENT
 * FOR SUCH AN APP, AND STAYS SO: the dock's panel does not show its row as holding another key, lists no row for it
 * once it is removed (so the panel itself offers no press that lifts its hold), and the dock's notice at its start
 * does not count it.
 * WHAT IS NOT LEFT TO THE LISTS: AN APP THAT IS NAMED IS READ BY ITS OWN KEY (`markFor` below: one row). So a Remove,
 * and the press that lifts a hold, do for such an app what they do for any other. And EACH MARK STILL HOLDS:
 * ./publications.ts reads an app's mark by its own key too, never from a list.
 */
const appMarks = async (chain: string, account: string) =>
    (await marksOf(chain, account).scan!({ first: MAX_PAGE, after: APPS_AFTER, last: null, before: APPS_BEFORE })).edges;
/** How the words of a refusal end that says the transaction is in the chain or queued already. */
const DUPLICATE = "duplicate transaction";
/**
 * WHAT THE NODE'S ANSWER TO A PUSH THAT WAITS FOR ITS BLOCK SAYS OF THE TRANSACTION
 * (packages/system/Transact/PUSH-LEVELS.md), and THE ANSWER'S OWN WORDS where it has any. `status`: the answer's;
 * `reply`: its body read as JSON (undefined: none that could be read).
 * `applied`: status 200, no other, and the outcome `ok` at the level `block` or `final`: it is in a block.
 * `refused`: THE NODE ANSWERED THAT THIS TRANSACTION DID NOT APPLY AND WILL NOT. Two answers say so:
 * - status 200 and the outcome `trial_failed` (the trial failed, and nothing is queued), `failed` (it failed where
 *   the node applied it, and is in no block) or `expired` (it is in no block, and its time has passed);
 * - STATUS 500 WITH THE NODE'S REFUSAL OBJECT AS THE WHOLE BODY, A SERVICE ITS CAUSE: the push is refused in its
 *   first look, before anything of it is kept or handed on (its time has passed or lies too far ahead, its sender's
 *   authorization, a sender that is not there). THE OBJECT IS READ IN THE ONE PLACE IT IS READ (common-lib
 *   `readRefusal`), and the words are made there too (`refusalWords`: the object's `text`).
 * Neither where the words end in `duplicate transaction`: that refusal says the transaction is in the chain or
 * queued already.
 * THE SECOND ANSWER SPEAKS FOR THE REQUEST IT ANSWERS. It says "did not apply and will not" of the transaction
 * only where these bytes reach the node ONCE, and only for a transaction that is not sequenced (this door's is
 * not: `flags: 0`, ./publish-roots.ts). The node's first look comes before any look at its record of what was
 * applied, so the same bytes arriving a second time after the transaction's time has passed are answered
 * "transaction has expired" also where the first arrival applied; and a sequenced transaction whose sequence is
 * used is refused in words that say that it or a later one of its account was applied. `push` below makes one
 * `fetch` for the bytes and no second. WHAT IS DONE AFTER A REFUSAL DOES NOT REST ON THAT ALONE: the press reads
 * the row before it takes a hold back or says that the Remove failed (./publish-roots.ts `thereAfter`).
 * `not-known`: EVERYTHING ELSE.
 * - STATUS 500 AND WORDS (a body that is no JSON). The node answers 500 with words where it says nothing of what
 *   became of the transaction (a reply whose trace has no JSON text, whatever its outcome; a request that closes
 *   with no answer of a service's), and so does whatever stands on the way. TAKEN FOR A REFUSAL, SUCH AN ANSWER
 *   LIFTS THE HOLD OVER A REMOVE THAT APPLIED, and the app publishes the key again: of the two errors that is the
 *   worse one.
 * - STATUS 500 AND THE REFUSAL OBJECT WITH THE NODE ITS CAUSE (the run was stopped: its time, its memory, a fault).
 *   FROM THE RUST NODE that object does not say that nothing was kept. It stores the object on the request for
 *   every run of `serve` that fails, also one that fails after the service has kept the request (the transaction
 *   is queued by then), and sends it where that request is later closed with a message and no reply of a
 *   service's. That takes two things going wrong, and then the object answers for a transaction that may still
 *   apply. (The C++ node sends the object only for a request whose own failed run of `serve` still owned it.)
 *   THE PRICE OF THIS SIDE: a run the node stopped before anything was kept is not known here too, and the hold
 *   of that press stays beside a row that is listed as before.
 * - status 500 and JSON that is not the refusal object.
 * - Any other status (4xx, 503, a 2xx that is not 200: what answered may be something on the way, and after the
 *   node's own 503 the transaction may still be applied), no body that could be read, `ok` at another level, an
 *   outcome that is none of these.
 */
const pushSaid = (status: number, reply: unknown): [said: "applied" | "refused" | "not-known", words: string | undefined] => {
    if (typeof reply !== "object" || reply === null) return ["not-known", undefined];
    const { outcome, level, error } = reply as { outcome?: unknown; level?: unknown; error?: unknown };
    // (A reply's `error` is words. In the refusal object that member is an object: it is not made into words.)
    const words = typeof error === "string" ? error : undefined;
    if (status === 500) {
        let refusal: Refusal;
        try {
            refusal = readRefusal(reply);
        } catch {
            return ["not-known", words];
        }
        const refused = refusalWords(refusal);
        return [refusal.cause === "service" && !refused.endsWith(DUPLICATE) ? "refused" : "not-known", refused];
    }
    if (status !== 200) return ["not-known", words];
    if (outcome === "ok") return [level === "block" || level === "final" ? "applied" : "not-known", words];
    if (outcome === "trial_failed") return [words?.endsWith(DUPLICATE) ? "not-known" : "refused", words];
    return [outcome === "failed" || outcome === "expired" ? "refused" : "not-known", words];
};
/** Whether the key the chain holds (its hex, of either case, made bytes here) is `own`, the vault's bytes. */
const sameAsChain = (own: Uint8Array, chain: string): boolean => {
    const held = bytesOfCall(chain);
    return held !== undefined && sameBytes(own, held);
};

export const rootsDoors = (chain: string, token: () => Promise<string | undefined>, vault: RootsDoors["vault"], sign: RootsDoors["sign"]): RootsDoors => {
    const who = async (): Promise<Record<string, string>> => {
        const t = await token().catch(() => undefined);
        return t ? { Authorization: `Bearer ${t}` } : {};
    };
    // The directory takes pql: the text is compiled here against the service's own schema, as the host's is (./pql.ts).
    const pql = createPql({
        post: async (app, contentType, body) => {
            const pqlDoor = contentType !== GRAPHQL;
            const res = await fetch(siblingUrl(null, app, pqlDoor ? "/pql" : "/graphql"), { method: "POST", cache: "no-store", headers: { "Content-Type": contentType, ...(await who()) }, body: body as BodyInit });
            if (!res.ok) throw new Error(failure("refused", `the node refused the query (${res.status})`));
            return { body: new Uint8Array(await res.arrayBuffer()), block: 0, id: "" };
        },
        schema: async (app) => {
            const res = await fetch(siblingUrl(null, app, "/pql-schema"), { headers: await who() });
            if (res.status === 401 || res.status === 403) return "unasked";
            return res.ok ? new Uint8Array(await res.arrayBuffer()) : undefined;
        },
    });
    return {
        chain,
        vault,
        sign,
        rows: async (): Promise<KeyRow[]> => {
            // (THE NODE HAS NO SUCH SERVICE: its 404 is said as that, and the dock does not ask again while its page lives.)
            // (No account is named: the directory answers for whoever's token asks.)
            const answer = await pql.post(KEY_ROOTS, GRAPHQL, text.encode("query { myAppKeys { app kind } }"), false).catch((e: unknown) => {
                if (!String((e as Error)?.message ?? e).startsWith(failure("refused", "the node refused the query (404)"))) throw e;
                throw new Error(failure(NO_DIRECTORY, "this network has no key directory"));
            });
            const said = JSON.parse(new TextDecoder().decode(answer.body)) as { data?: { myAppKeys?: unknown } };
            const rows = said.data?.myAppKeys;
            if (!Array.isArray(rows) || rows.some((row) => typeof row?.app !== "string" || (row.kind !== 1 && row.kind !== 2))) throw new Error(failure("host", "the key directory's answer was not understood"));
            return (rows as KeyRow[]).map((row) => ({ app: row.app, kind: row.kind }));
        },
        activeKey: async (account) => {
            // (The record's prepared query, answered in bytes: the Vault page's auth-record.ts. No record, and an answer that is none, are both "could not be read".)
            const res = await fetch(siblingUrl(null, AUTH_SERVICE, RECORD_PATH), {
                method: "POST",
                cache: "no-store",
                headers: { "Content-Type": RECORD_TYPE, ...(await who()) },
                body: recordRequest(account) as BodyInit,
            });
            let active: RecordKey | undefined;
            try {
                active = res.ok ? recordOf(new Uint8Array(await res.arrayBuffer()))?.active : undefined;
            } catch {
                active = undefined;
            }
            if (!active) throw new Error(failure("host", "the account's key could not be read"));
            // (What the record answered beside the key, as it came: its checker's hash. A claim's verifier is made of it in ../stored-checker.ts.)
            // (The key as the record holds it: its bytes, for the claim and for the vault's message alike.)
            return { checker: active.checker, der: active.key };
        },
        // (The node's packed head, asked now and never out of a cache; its three ways of giving none are the reader's own sentences.)
        head: () =>
            fetchHead().catch((e: unknown) => {
                throw new Error(failure("host", `${String((e as Error)?.message ?? e)}: nothing was signed`));
            }),
        push: async (signed) => {
            const sent = noteSending(signed, { path: "key-roots" }, siblingUrl(null, "transact", "/push_transaction"));
            let status: number;
            let reply: unknown;
            try {
                const res = await fetch(siblingUrl(null, "transact", "/push_transaction?wait_for=block"), {
                    method: "POST",
                    headers: { "Content-Type": "application/octet-stream", Accept: "application/json" },
                    body: new Blob([signed as BlobPart]),
                });
                noteResponse(sent, res);
                status = res.status;
                // (A body that cannot be read as JSON is no answer about the transaction: none, for `pushSaid`.)
                reply = await res.json().catch(() => undefined);
            } catch (e) {
                // THE REQUEST FAILED AS A REQUEST: the bytes may have reached the node all the same.
                throw new OutcomeUnknown(failure("chain", `no answer came from the node: ${String((e as Error)?.message ?? e)}`.slice(0, 300)));
            }
            const [said, answered] = pushSaid(status, reply);
            if (said === "applied") return;
            const words = failure("chain", (answered ?? `the node answered ${status}`).slice(0, 300));
            throw said === "refused" ? new Error(words) : new OutcomeUnknown(words);
        },
        // (The host's own table for the user and network, where it keeps the mark: `marksOf` above, ./publications.ts.)
        hold: (account, app) => marksOf(chain, account).put([[markKey(app), removedMark(Date.now())]]),
        release: (account, app) => marksOf(chain, account).put([[markKey(app), null]]),
        held: async (account) =>
            (await appMarks(chain, account))
                .filter(({ node }) => isRemovedMark(node))
                .map(({ cursor }) => appOfMarkKey(cursor))
                .filter((app): app is string => app !== undefined),
        // (ONE ROW, by the app's own key: the store's point read. Not the page of the lists.)
        markFor: async (account, app) => {
            const kept = await marksOf(chain, account).get(markKey(app));
            return isRemovedMark(kept) ? "removed" : isOtherMark(kept) ? "other" : undefined;
        },
        accountRow: async (account) => {
            const answer = await pql.post(KEY_ROOTS, GRAPHQL, text.encode(`query { account(account: ${JSON.stringify(account)}) { account state } }`), false);
            const entry = (JSON.parse(new TextDecoder().decode(answer.body)) as { data?: { account?: { account?: unknown; state?: unknown } } }).data?.account;
            if (entry?.account !== account || typeof entry.state !== "string") throw new Error(failure("host", "the key directory's answer was not understood"));
            return entry.state === "first-contact";
        },
        mine: async (account, app) => {
            const said = async (query: string) => (JSON.parse(new TextDecoder().decode((await pql.post(KEY_ROOTS, GRAPHQL, text.encode(query), false)).body)) as { data?: Record<string, unknown> }).data;
            // (The vault's key as it answered it, bytes of any size: what is compared is the bytes.)
            const own = async (request: Parameters<RootsDoors["vault"]>[0], member: string) => {
                const answer = await vault(request);
                return answer.ok ? answeredBytes((answer.value as Record<string, unknown> | undefined)?.[member]) : undefined;
            };
            if (app === ACCOUNT_MARK) {
                const row = (await said(`query { account(account: ${JSON.stringify(account)}) { account state firstContact } }`))?.account as { account?: unknown; state?: unknown; firstContact?: unknown } | undefined;
                if (row?.account !== account || row.state !== "first-contact" || typeof row.firstContact !== "string") return undefined;
                const key = await own({ op: "ks/account-keys", account }, "firstContact");
                return key === undefined ? undefined : sameAsChain(key, row.firstContact);
            }
            const rows = (await said("query { myAppKeys { app kind key } }"))?.myAppKeys;
            const row = Array.isArray(rows) ? (rows as { app?: unknown; kind?: unknown; key?: unknown }[]).find((r) => r?.app === app) : undefined;
            if (!row || typeof row.key !== "string" || (row.kind !== 1 && row.kind !== 2)) return undefined;
            const key = await own({ op: row.kind === 1 ? "ks/app-pub" : "ks/app-xpub", account, app, label: "enc" }, "key");
            return key === undefined ? undefined : sameAsChain(key, row.key);
        },
        others: async (account) => {
            // (The account's own mark by its key, beside the page of apps' marks: asked in one turn, so the store
            // answers both from one read-only transaction, ./tables.ts. One row more than `appMarks` says.)
            const [own, apps] = await Promise.all([marksOf(chain, account).get(markKey(ACCOUNT_MARK)), appMarks(chain, account)]);
            const marked = apps
                .filter(({ node }) => isOtherMark(node))
                .map(({ cursor }) => appOfMarkKey(cursor))
                .filter((app): app is string => app !== undefined);
            return isOtherMark(own) ? [ACCOUNT_MARK, ...marked] : marked;
        },
        rootsMarked: async (account) => isOtherMark(await marksOf(chain, account).get(ROOTS_MARK_KEY)),
        rootsMine: async (account) => {
            const row = rootsRowOf(new TextDecoder().decode((await pql.post(KEY_ROOTS, GRAPHQL, text.encode(rootsQuery(account)), false)).body), account);
            if (!row) return undefined;
            const answer = await vault({ op: "ks/roots", account });
            const own = answer.ok ? (answer.value as { enc?: unknown; sig?: unknown } | undefined) : undefined;
            const [enc, sig] = [answeredBytes(own?.enc), answeredBytes(own?.sig)];
            if (!enc || !sig) return undefined;
            return sameAsChain(enc, row.enc) && sameAsChain(sig, row.sig);
        },
        now: () => Date.now(),
    };
};
