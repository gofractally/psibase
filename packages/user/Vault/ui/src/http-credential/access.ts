// A grant for one HTTP destination. The requesting app cannot supply a
// secret, pick an account, pass in ciphertext or obtain an unsealed value.
// Supervisor authenticates both the calling page and the plugin. Only its
// private transport sees the secret returned by 'use', after a durable debit.
import { bytesToHex, randomBytes, utf8ToBytes } from "@noble/hashes/utils";
import { VaultError } from "../core";
import { accountNumber } from "../derive";
import { chainId, openBytes, sealBytes } from "../session";
import { isAppName } from "../transit";
import { stored } from "./store";

export interface Policy {
    label: string;
    origin: string;
    auth: "bearer" | "x-api-key" | "none";
    delegated: boolean;
    routes: { method: "POST" | "GET" | "PATCH" | "PUT" | "DELETE"; path: string; prefix?: boolean }[];
    // Optional format for a prefixed token, supplied by the trusted transport.
    token?: { label: string; prefix: string };
    expires?: number;
    maxCalls?: number;
}
type Request =
    | { action: "setup"; name: string; ticket: string; policy: Policy; reuse?: boolean }
    | { action: "status"; name: string; ticket?: string }
    | { action: "use"; name: string; version: string }
    | { action: "forget"; name: string };
export interface HttpCredentialOp {
    op: "ks/http-credential";
    account: string;
    app: string;
    caller: string;
    request: Request;
}
interface Scope {
    account: string;
    app: string;
    name: string;
}
type State = "ready" | "expired" | "exhausted" | "declined" | "pending" | "missing";
interface Response {
    state: State;
    name: string;
    version?: string;
    policy?: Policy;
    remaining?: number;
    secret?: string;
}
// The cleartext only identifies a slot and a short-lived user prompt. The
// actual approved policy, version, remaining calls and secret are sealed
// together. 'ticket' is never authority to use the credential.
export interface RecordRow extends Scope {
    id: string;
    ticket?: string;
    prompt?: { nonce: string; policy: Policy; until: number; reuseVersion?: string };
    declined?: boolean;
    sealed?: Uint8Array;
}
interface Grant {
    addedRead?: boolean;
    version: string;
    policy: Policy;
    remaining?: number;
    secret: string;
}
type Key = (account: string, app: string) => Promise<Uint8Array>;
const ticketFormat = /^[0-9a-f]{32}$/;
const keyName = /^[a-z0-9][a-z0-9._-]{0,63}$/;
const token = () => bytesToHex(randomBytes(16));
const invalid = (why = "Invalid Vault credential request."): never => {
    throw new VaultError("invalid-input", why);
};
const idOf = async ({ account, app, name }: Scope) => [bytesToHex(await chainId()), account, app, name].join(":");

// The slash is outside the app name grammar. Even a copy of a stored
// ciphertext cannot be opened through an app's ordinary seal/unseal API.
const domain = (app: string) => app + "/http-credential/v1";

function checkScope({ account, app, name }: Scope) {
    if (
        typeof account !== "string" ||
        !accountNumber(account) ||
        !isAppName(app) ||
        !accountNumber(app) ||
        typeof name !== "string" ||
        !keyName.test(name)
    )
        invalid();
}
function checkTicket(ticket: string) {
    if (typeof ticket !== "string" || !ticketFormat.test(ticket)) invalid();
}
function checkLimits(p: Pick<Policy, "expires" | "maxCalls">) {
    if (p.expires !== undefined && (!Number.isSafeInteger(p.expires) || p.expires <= 0 || p.expires > 8640000000000000)) invalid();
    if (p.maxCalls !== undefined && (!Number.isSafeInteger(p.maxCalls) || p.maxCalls < 1 || p.maxCalls > 1000000)) invalid();
}
function checkPolicy(p: Policy) {
    if (
        !p ||
        typeof p.label !== "string" ||
        !p.label.trim() ||
        p.label.length > 160 ||
        /[\p{Cc}\p{Cf}]/u.test(p.label) ||
        typeof p.origin !== "string" ||
        !["bearer", "x-api-key", "none"].includes(p.auth) ||
        typeof p.delegated !== "boolean" ||
        !Array.isArray(p.routes) ||
        !p.routes.length ||
        p.routes.length > 32
    )
        invalid();
    if (p.token !== undefined && (
        p.auth === "none" || !p.token || typeof p.token.prefix !== "string" || !/^[a-zA-Z0-9_]{1,32}$/.test(p.token.prefix) ||
        typeof p.token.label !== "string" || !p.token.label.trim() || p.token.label.length > 64 || /[\p{Cc}\p{Cf}]/u.test(p.token.label)
    )) invalid();
    let url: URL;
    try {
        url = new URL(p.origin);
    } catch {
        return invalid();
    }
    const loopback = ["127.0.0.1", "localhost"].includes(url.hostname) && !!url.port;
    if (!loopback && (!/^[a-z0-9-]+(?:\.[a-z0-9-]+)+$/.test(url.hostname) || /\.\d+$/.test(url.hostname))) invalid();
    if (url.origin !== p.origin || (url.protocol !== "https:" && !(loopback && url.protocol === "http:" && p.auth === "none"))) invalid();
    for (const route of p.routes) {
        if (
            !route ||
            !["GET", "POST", "PUT", "DELETE", "PATCH"].includes(route.method) ||
            typeof route.path !== "string" ||
            !/^\/[\x21-\x7e]*$/.test(route.path) ||
            route.path.length > 4096 ||
            /[\\?#%;]/.test(route.path) ||
            route.path.includes("//") ||
            new URL(p.origin + route.path).pathname !== route.path ||
            (route.prefix !== undefined && typeof route.prefix !== "boolean")
        )
            invalid();
    }
    checkLimits(p);
}

async function seal(key: Uint8Array, row: Scope, grant: Grant) {
    const plain = utf8ToBytes(JSON.stringify(grant));
    try {
        return await sealBytes(key, row.account, domain(row.app), row.name, plain);
    } finally {
        plain.fill(0);
    }
}
async function open(key: Uint8Array, row: Scope, sealed: Uint8Array) {
    try {
        const plain = await openBytes(key, row.account, domain(row.app), row.name, sealed);
        try {
            return JSON.parse(new TextDecoder().decode(plain)) as Grant;
        } finally {
            plain.fill(0);
        }
    } catch {
        return invalid("This credential is unavailable. Connect again in Vault.");
    }
}

// Only the trusted transport supplies a token format. A grant made
// before formats were recorded must still match the entire format.
function tokenMatches(token: NonNullable<Policy["token"]>, secret: string) {
    return secret.startsWith(token.prefix) && /^[a-zA-Z0-9_]{1,256}$/.test(secret.slice(token.prefix.length));
}

// The private sheet must approve one exact additional GET. Keep all
// other fields from the sealed grant, including any limits set by the user.
function checkDiscovery(app: string, saved: Grant, proposal: Policy) {
    const { policy: old, remaining } = saved;
    if (proposal.token) {
        const last = proposal.routes.at(-1);
        if (saved.addedRead || !tokenMatches(proposal.token, saved.secret) ||
            (old.token && (old.token.label !== proposal.token.label || old.token.prefix !== proposal.token.prefix)) ||
            old.origin !== proposal.origin || old.auth !== proposal.auth || old.delegated !== proposal.delegated ||
            proposal.expires !== undefined || proposal.maxCalls !== undefined ||
            proposal.routes.length !== old.routes.length + 1 ||
            !old.routes.every((route, i) => {
                const next = proposal.routes[i];
                return route.method === next.method && route.path === next.path && !!route.prefix === !!next.prefix;
            }) ||
            last?.method !== "GET" || last.prefix || !/^\/[a-zA-Z0-9._~-]+(?:\/[a-zA-Z0-9._~-]+)*$/.test(last.path) ||
            old.routes.some((r) => r.method === "GET" && (r.path === last.path || (r.prefix && last.path.startsWith(r.path.replace(/\/$/, "") + "/")))) ||
            (old.expires ?? Infinity) <= Date.now() || remaining === 0
        ) invalid("Cannot add this request to the saved connection. Check the destination, permissions and limits.");
        return;
    }
    const path = old.origin === "https://generativelanguage.googleapis.com" ? "/v1beta/openai/models" : "/v1/models";
    const route = proposal.routes.at(-1);
    if (
        app !== "ai" ||
        old.token ||
        old.origin !== proposal.origin ||
        old.auth !== proposal.auth ||
        old.delegated !== proposal.delegated ||
        proposal.expires !== undefined ||
        proposal.maxCalls !== undefined ||
        old.routes.length + 1 !== proposal.routes.length ||
        !old.routes.every(
            (r, i) =>
                r.method === "POST" &&
                r.method === proposal.routes[i].method &&
                r.path === proposal.routes[i].path &&
                !r.prefix &&
                !proposal.routes[i].prefix,
        ) ||
        route?.method !== "GET" ||
        route.path !== path ||
        route.prefix ||
        (old.expires ?? Infinity) <= Date.now() ||
        remaining === 0
    )
        invalid("Cannot add model discovery to this connection. Check the saved connection and limits in Vault.");
}

function pending(row: RecordRow): State | undefined {
    if (row.declined) return "declined";
    if (!row.prompt) return undefined;
    return row.prompt.until <= Date.now() ? "expired" : "pending";
}

export const credential = async (op: HttpCredentialOp, getKey: Key, store = stored): Promise<Response> => {
    const { account, app, caller, request } = op;
    const name = request?.name;
    checkScope({ account, app, name });
    if (!isAppName(caller) || !accountNumber(caller)) invalid();
    const owns = caller === app;
    if (!owns && !(request.action === "use" || (request.action === "status" && request.ticket === undefined))) invalid();
    const id = await idOf({ account, app, name });
    return store(async (db) => {
        const existing = await db.byName(id);
        if (request.action === "forget") {
            await db.remove(id);
            return { state: "missing", name };
        }
        if (request.action === "setup") {
            checkPolicy(request.policy);
            checkTicket(request.ticket);
            if (await db.byTicket(request.ticket)) invalid("This request was already registered.");
            if ((request.policy.expires ?? Infinity) <= Date.now()) invalid("The requested access has expired.");
            if (request.reuse !== undefined && typeof request.reuse !== "boolean") invalid();
            const key = await getKey(account, app);
            let reuseVersion: string | undefined;
            try {
                if (request.reuse) {
                    if (!existing?.sealed) return invalid("Connect this provider in Vault first.");
                    const grant = await open(key, { app, account, name }, existing.sealed);
                    checkDiscovery(app, grant, request.policy);
                    reuseVersion = grant.version;
                }
            } finally {
                key.fill(0);
            }
            // A cancelled replacement never destroys a working grant.
            await db.put({
                id,
                account,
                app,
                name,
                sealed: existing?.sealed,
                ticket: request.ticket,
                prompt: { nonce: token(), policy: request.policy, until: Date.now() + 300000, reuseVersion },
            });
            return { state: "pending", name };
        }
        if (request.action !== "use" && request.action !== "status") invalid();
        if (!existing) return { state: "missing", name };
        if (request.action === "status" && request.ticket !== undefined) {
            checkTicket(request.ticket);
            if (existing.ticket !== request.ticket) return { state: "missing", name };
            const status = pending(existing);
            if (status) return { state: status, name };
        }
        if (!existing.sealed) return { state: "missing", name };
        const key = await getKey(account, app);
        try {
            const grant = await open(key, { app, account, name }, existing.sealed);
            const { version, policy } = grant;
            if (!owns && !policy.delegated) return { state: "missing", name };
            if (request.action === "use" && version !== request.version) invalid("The Vault connection changed. Refresh and try again.");
            const state = (policy.expires ?? Infinity) <= Date.now() ? "expired" : grant.remaining === 0 ? "exhausted" : "ready";
            const result: Response = { state, name, version, policy, remaining: grant.remaining };
            if (request.action === "use" && state === "ready") {
                if (grant.remaining !== undefined) {
                    result.remaining = --grant.remaining;
                    await db.put({ ...existing, sealed: await seal(key, { app, account, name }, grant) });
                }
                result.secret = grant.secret;
            }
            return result;
        } finally {
            key.fill(0);
        }
    });
};

// These commands are private to the Vault confirmation document's own
// worker. They are never methods on the frame's incoming message channel.
export type Decision =
    | { action: "show"; ticket: string }
    | { action: "decline"; ticket: string; nonce: string }
    | { action: "extend"; ticket: string; nonce: string }
    | { action: "approve"; ticket: string; nonce: string; secret: string; expires?: number; maxCalls?: number };

export async function decide(request: Decision, getKey: Key, store = stored) {
    checkTicket(request.ticket);
    return store(async (db) => {
        const row = await db.byTicket(request.ticket);
        if (!row?.prompt || pending(row) !== "pending") return;
        checkScope(row);
        if (row.id !== (await idOf(row))) return;
        const {
            account,
            app,
            name,
            prompt: { nonce, policy, reuseVersion },
        } = row;
        if (request.action !== "show" && nonce !== request.nonce) return;
        if (request.action === "decline") {
            await db.put({ ...row, prompt: undefined, declined: true });
            return { done: true };
        }
        checkPolicy(policy);
        if (reuseVersion !== undefined) {
            if (!row.sealed || (request.action !== "show" && request.action !== "extend")) return invalid();
            const key = await getKey(account, app);
            try {
                // Reopen inside the storage lock. Calls made while the sheet
                // was open must stay charged against the original allowance.
                const grant = await open(key, row, row.sealed);
                if (grant.version !== reuseVersion) return invalid("The saved connection changed. Try again.");
                checkDiscovery(app, grant, policy);
                const added = policy.routes.at(-1)!;
                const next = { ...grant.policy, routes: [...grant.policy.routes, { method: added.method, path: added.path }] };
                if (request.action === "show") {
                    return { account, app, name, nonce, policy: next, replace: false, reuse: true, addedRead: !!policy.token, remaining: grant.remaining };
                }
                // The owner-only read preserves existing delegated access.
                // Model discovery retains its original version rotation.
                const nextGrant = policy.token ? { ...grant, addedRead: true } : { ...grant, version: token() };
                const sealed = await seal(key, row, { ...nextGrant, policy: next });
                await db.put({ ...row, prompt: undefined, sealed });
                return { done: true };
            } finally {
                key.fill(0);
            }
        }
        if (request.action === "show") return { account, app, name, nonce, policy, replace: !!row.sealed };
        if (request.action !== "approve") return invalid();
        const { secret, expires, maxCalls } = request;
        checkLimits(request);
        if ((expires ?? Infinity) > (policy.expires ?? Infinity) || (maxCalls ?? Infinity) > (policy.maxCalls ?? Infinity))
            invalid("You can only reduce the requested limits.");
        if ((expires ?? Infinity) <= Date.now()) invalid("The requested access has expired.");
        if (typeof secret !== "string" || (policy.auth === "none" ? secret !== "" : !/^[\x21-\x7e]{1,4096}$/.test(secret)))
            invalid("Enter a valid credential without spaces.");
        if (policy.token && !tokenMatches(policy.token, secret))
            invalid("Enter a valid " + policy.token.label + " beginning with " + policy.token.prefix + ".");
        const key = await getKey(account, app);
        try {
            const grant: Grant = { version: token(), policy: { ...policy, expires, maxCalls }, remaining: maxCalls, secret };
            const sealed = await seal(key, row, grant);
            await db.put({ ...row, prompt: undefined, sealed });
            return { done: true };
        } finally {
            key.fill(0);
        }
    });
}
