// The browser's side of ./publish-roots.ts, for the `/host.html` frame: the vault's frame, the node, this origin's
// storage. Loaded only for the dock's `key-rows` request (host-entry.ts).
import { siblingUrl } from "@psibase/common-lib/rpc";

import { failure } from "./failure";
import { GRAPHQL, createPql } from "./pql";
import { ACCOUNT_MARK, MARKS_TABLE, ROOTS_MARK_KEY, appOfMarkKey, isOtherMark, isRemovedMark, markKey, removedMark, rootsQuery, rootsRowOf } from "./publications";
import { noteResponse, noteSending } from "./signed-log";
import { indexedDbBackend } from "./tables";
import { KEY_ROOTS, NO_DIRECTORY, type KeyRow, type RootsDoors } from "./publish-roots";

const AUTH_SERVICE = "auth-sig";
/** What verifies an account's key where the chain's record does not name it. */
const VERIFIER = "verify-sig";
const text = new TextEncoder();

/** A key as the node writes it (PEM, or hex DER), as lowercase hex DER. */
const derHex = (key: string): string =>
    key.includes("BEGIN") ? Array.from(atob(key.replace(/-----[A-Z ]+-----/g, "").replace(/\s+/g, "")), (c) => c.charCodeAt(0).toString(16).padStart(2, "0")).join("") : key.toLowerCase();

export const rootsDoors = (chain: string, token: () => Promise<string | undefined>, vault: RootsDoors["vault"]): RootsDoors => {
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
        rows: async (): Promise<KeyRow[]> => {
            // (THE NODE HAS NO SUCH SERVICE: its 404 is said as that, and the dock does not ask again while its page lives.)
            // (No account is named: the directory answers for whoever's token asks.)
            const answer = await pql.post(KEY_ROOTS, GRAPHQL, text.encode("query { myAppKeys { app kind } }"), false).catch((e: unknown) => {
                if (!String((e as Error)?.message ?? e).startsWith(failure("refused", "the node refused the query (404)"))) throw e;
                throw new Error(failure(NO_DIRECTORY, "this network has no key directory"));
            });
            const said = JSON.parse(new TextDecoder().decode(answer.body)) as { data?: { myAppKeys?: unknown } };
            const rows = said.data?.myAppKeys;
            if (!Array.isArray(rows) || rows.some((row) => typeof row?.app !== "string" || (row.kind !== 1 && row.kind !== 2))) throw new Error(failure("host", "the key roots directory's answer was not understood"));
            return (rows as KeyRow[]).map((row) => ({ app: row.app, kind: row.kind }));
        },
        activeKey: async (account) => {
            const res = await fetch(siblingUrl(null, AUTH_SERVICE, "/graphql"), {
                method: "POST",
                cache: "no-store",
                headers: { "Content-Type": "application/graphql", ...(await who()) },
                body: `{ account(name: ${JSON.stringify(account)}) { active { key verifier } } }`,
            });
            const active = res.ok ? ((await res.json()) as { data?: { account?: { active?: { key?: unknown; verifier?: unknown } } | null } }).data?.account?.active : undefined;
            if (typeof active?.key !== "string") throw new Error(failure("host", "the account's key could not be read"));
            return { verifier: typeof active.verifier === "string" && active.verifier ? active.verifier : VERIFIER, der: derHex(active.key) };
        },
        head: async () => {
            const res = await fetch("/common/tapos/head", { cache: "no-store" });
            if (!res.ok) throw new Error(failure("host", "the chain's head could not be read"));
            return (await res.json()) as { refBlockIndex: number; refBlockSuffix: number; time: string };
        },
        push: async (signed) => {
            const sent = noteSending(signed, { path: "key-roots" }, siblingUrl(null, "transact", "/push_transaction"));
            const res = await fetch(siblingUrl(null, "transact", "/push_transaction?wait_for=block"), {
                method: "POST",
                headers: { "Content-Type": "application/octet-stream", Accept: "application/json" },
                body: new Blob([signed as BlobPart]),
            });
            noteResponse(sent, res);
            const reply = (await res.json().catch(() => undefined)) as { level?: string; outcome?: string; error?: string | null } | undefined;
            if (!res.ok || reply?.outcome !== "ok" || (reply.level !== "block" && reply.level !== "final")) throw new Error(failure("chain", String(reply?.error ?? `the node answered ${res.status}`).slice(0, 300)));
        },
        // (The host's own table for the user and network, where it keeps the mark: ./publications.ts.)
        hold: (account, app) => indexedDbBackend(chain, account)(KEY_ROOTS, MARKS_TABLE).put([[markKey(app), removedMark(Date.now())]]),
        release: (account, app) => indexedDbBackend(chain, account)(KEY_ROOTS, MARKS_TABLE).put([[markKey(app), null]]),
        held: async (account) =>
            (await indexedDbBackend(chain, account)(KEY_ROOTS, MARKS_TABLE).rows())
                .filter(([, mark]) => isRemovedMark(mark))
                .map(([key]) => appOfMarkKey(key))
                .filter((app): app is string => app !== undefined),
        accountRow: async (account) => {
            const answer = await pql.post(KEY_ROOTS, GRAPHQL, text.encode(`query { account(account: ${JSON.stringify(account)}) { account state } }`), false);
            const entry = (JSON.parse(new TextDecoder().decode(answer.body)) as { data?: { account?: { account?: unknown; state?: unknown } } }).data?.account;
            if (entry?.account !== account || typeof entry.state !== "string") throw new Error(failure("host", "the key roots directory's answer was not understood"));
            return entry.state === "first-contact";
        },
        mine: async (account, app) => {
            const said = async (query: string) => (JSON.parse(new TextDecoder().decode((await pql.post(KEY_ROOTS, GRAPHQL, text.encode(query), false)).body)) as { data?: Record<string, unknown> }).data;
            const own = async (request: Parameters<RootsDoors["vault"]>[0], member: string) => {
                const answer = await vault(request);
                const key = answer.ok ? (answer.value as Record<string, unknown> | undefined)?.[member] : undefined;
                return typeof key === "string" ? key.toLowerCase() : undefined;
            };
            if (app === ACCOUNT_MARK) {
                const row = (await said(`query { account(account: ${JSON.stringify(account)}) { account state firstContact } }`))?.account as { account?: unknown; state?: unknown; firstContact?: unknown } | undefined;
                if (row?.account !== account || row.state !== "first-contact" || typeof row.firstContact !== "string") return undefined;
                const key = await own({ op: "ks/account-keys", account }, "firstContact");
                return key === undefined ? undefined : key === row.firstContact.toLowerCase();
            }
            const rows = (await said("query { myAppKeys { app kind key } }"))?.myAppKeys;
            const row = Array.isArray(rows) ? (rows as { app?: unknown; kind?: unknown; key?: unknown }[]).find((r) => r?.app === app) : undefined;
            if (!row || typeof row.key !== "string" || (row.kind !== 1 && row.kind !== 2)) return undefined;
            const key = await own({ op: row.kind === 1 ? "ks/app-pub" : "ks/app-xpub", account, app, label: "enc" }, "key");
            return key === undefined ? undefined : key === row.key.toLowerCase();
        },
        others: async (account) =>
            (await indexedDbBackend(chain, account)(KEY_ROOTS, MARKS_TABLE).rows())
                .filter(([, mark]) => isOtherMark(mark))
                .map(([key]) => (key === markKey(ACCOUNT_MARK) ? ACCOUNT_MARK : appOfMarkKey(key)))
                .filter((app): app is string => app !== undefined),
        rootsMarked: async (account) => (await indexedDbBackend(chain, account)(KEY_ROOTS, MARKS_TABLE).rows()).some(([key, mark]) => key === ROOTS_MARK_KEY && isOtherMark(mark)),
        rootsMine: async (account) => {
            const row = rootsRowOf(new TextDecoder().decode((await pql.post(KEY_ROOTS, GRAPHQL, text.encode(rootsQuery(account)), false)).body), account);
            if (!row) return undefined;
            const answer = await vault({ op: "ks/roots", account });
            const own = answer.ok ? (answer.value as { enc?: unknown; sig?: unknown } | undefined) : undefined;
            if (typeof own?.enc !== "string" || typeof own.sig !== "string") return undefined;
            return own.enc.toLowerCase() === row.enc && own.sig.toLowerCase() === row.sig;
        },
        sha256: async (bytes) => new Uint8Array(await crypto.subtle.digest("SHA-256", bytes as BufferSource)),
        now: () => Date.now(),
    };
};
