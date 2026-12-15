// What the admin pages attach to their requests to other hosts
// (src/lib/admin-requests.ts), against a `fetch` and a clock made here.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import test from "node:test";

import { adminRequests } from "../src/lib/admin-requests.ts";

const ADMIN = "https://x-admin.node.example:8080";
const PEERS = "https://x-peers.node.example:8080";
const TRANSACT = "https://transact.node.example:8080";
const START = 1_700_000_000_000;

/**
 * A node: gives admin tokens (`padm-1`, `padm-2`, …; ten minutes) and chain
 * tokens (`chain-1`, …; ten minutes with `expires` for a passkey session,
 * none for an admin by other means), and answers every other request 200,
 * or 401 to a token named in `refused`.
 */
const node = ({ session = true, chain = true } = {}) => {
    const n = { sent: [], now: START, padm: 0, chainTokens: 0, refused: new Set(), session, signedIn: session };
    const json = (body, status = 200) => new Response(JSON.stringify(body), { status, headers: { "Content-Type": "application/json" } });
    n.ask = async (address, init = {}) => {
        const url = new URL(address, `${ADMIN}/`);
        n.sent.push({ address, host: url.host, path: url.pathname, method: init.method ?? "GET", headers: init.headers ?? {}, init });
        if (url.origin === ADMIN && url.pathname === "/admin-login/token") {
            if (n.tokenStatus) return new Response("Not authorized", { status: n.tokenStatus });
            return json({ token: `${++n.padm}`, expires: n.now / 1000 + 600 });
        }
        if (url.origin === ADMIN && url.pathname === "/admin_login") {
            if (!chain) return new Response("Node is not connected to any psibase network.", { status: 503 });
            const token = { access_token: `chain-${++n.chainTokens}`, token_type: "bearer" };
            return json(n.session ? { ...token, expires: n.now / 1000 + 600 } : token);
        }
        const presented = (init.headers?.Authorization ?? "").replace("Bearer ", "");
        if (n.refused.has(presented)) return new Response("Not authorized", { status: 401 });
        return json({ ok: true });
    };
    n.requests = adminRequests({ ask: n.ask, adminOrigin: ADMIN, signedIn: () => n.signedIn, now: () => n.now });
    /** The requests that were not for a token. */
    n.calls = () => n.sent.filter((s) => s.path !== "/admin-login/token" && s.path !== "/admin_login");
    n.asked = (path) => n.sent.filter((s) => s.path === path).length;
    return n;
};
const auth = (sent) => sent.headers.Authorization;

test("a passkey admin: the admin token to a node service, asked for once and kept", async () => {
    const n = node();
    const reply = await n.requests.fetch(`${PEERS}/graphql`, { method: "POST", credentials: "include", headers: { "Content-Type": "application/graphql" }, body: "query" });
    assert.equal(reply.status, 200);
    // The token is asked of the admin host, as the page's own request, and before the request that needs it.
    assert.deepEqual(n.sent.map((s) => `${s.method} ${s.path}`), ["POST /admin-login/token", "POST /graphql"]);
    assert.deepEqual([n.sent[0].address, n.sent[0].init.credentials, n.sent[0].init.cache, n.sent[0].init.body], ["/admin-login/token", "same-origin", "no-store", "{}"]);
    assert.equal(auth(n.sent[0]), undefined);
    // The request is what was given, with the token added.
    assert.deepEqual(n.sent[1].headers, { "Content-Type": "application/graphql", Authorization: "Bearer padm.1" });
    assert.deepEqual([n.sent[1].init.credentials, n.sent[1].init.body], ["include", "query"]);
    await n.requests.fetch(`${PEERS}/connect`, { method: "POST" });
    await n.requests.fetch("https://x-usage.node.example:8080/quotas");
    assert.equal(n.asked("/admin-login/token"), 1);
    assert.deepEqual(n.calls().map(auth), ["Bearer padm.1", "Bearer padm.1", "Bearer padm.1"]);
    assert.equal(n.asked("/admin_login"), 0);
});

test("requests made at the same moment share one token", async () => {
    const n = node();
    await Promise.all([1, 2, 3, 4].map((i) => n.requests.fetch(`${PEERS}/${i}`)));
    assert.equal(n.asked("/admin-login/token"), 1);
    assert.deepEqual(n.calls().map(auth), Array(4).fill("Bearer padm.1"));
});

test("a token is replaced when half of its life is gone, not before", async () => {
    const n = node();
    await n.requests.fetch(`${PEERS}/a`);
    n.now = START + 299_000;
    await n.requests.fetch(`${PEERS}/b`);
    assert.equal(n.asked("/admin-login/token"), 1);
    n.now = START + 300_000;
    await n.requests.fetch(`${PEERS}/c`);
    assert.equal(n.asked("/admin-login/token"), 2);
    // The new one's life is counted from when it was given.
    n.now = START + 599_000;
    await n.requests.fetch(`${PEERS}/d`);
    n.now = START + 600_000;
    await n.requests.fetch(`${PEERS}/e`);
    assert.deepEqual(n.calls().map(auth), ["Bearer padm.1", "Bearer padm.1", "Bearer padm.2", "Bearer padm.2", "Bearer padm.3"]);
});

test("401 from another host: a new token, and the request once more; a second 401 is the answer", async () => {
    const n = node();
    await n.requests.fetch(`${PEERS}/a`);
    n.refused.add("padm.1");
    const again = await n.requests.fetch(`${PEERS}/b`, { method: "POST", headers: { "Content-Type": "application/json" }, body: "{\"id\":1}" });
    assert.equal(again.status, 200);
    assert.deepEqual(n.calls().slice(1).map((s) => [s.path, auth(s), s.init.body]), [["/b", "Bearer padm.1", "{\"id\":1}"], ["/b", "Bearer padm.2", "{\"id\":1}"]]);
    assert.equal(n.asked("/admin-login/token"), 2);
    // Refused whatever is presented: asked twice, no more, and the 401 is returned.
    n.refused.add("padm.2").add("padm.3");
    const before = n.sent.length;
    const refused = await n.requests.fetch(`${PEERS}/c`);
    assert.equal(refused.status, 401);
    assert.deepEqual(n.sent.slice(before).map((s) => `${s.path} ${auth(s) ?? ""}`.trim()), ["/c Bearer padm.2", "/admin-login/token", "/c Bearer padm.3"]);
});

test("several requests refused at once ask for one new token between them", async () => {
    const n = node();
    await n.requests.fetch(`${PEERS}/a`);
    n.refused.add("padm.1");
    const replies = await Promise.all([1, 2, 3].map((i) => n.requests.fetch(`${PEERS}/${i}`)));
    assert.deepEqual(replies.map((r) => r.status), [200, 200, 200]);
    assert.equal(n.asked("/admin-login/token"), 2);
});

test("nothing is ever attached to a request to the admin host", async () => {
    const n = node();
    await n.requests.fetch(`${PEERS}/a`);
    await n.requests.fetch("/native/admin/status");
    await n.requests.fetch(`${ADMIN}/services/x-thing`, { method: "PUT", headers: { "Content-Type": "application/wasm" }, body: "wasm" });
    await n.requests.fetch("/config", { method: "PUT", headers: { "Content-Type": "application/json" }, body: "{}" });
    for (const s of n.sent.filter((x) => x.host === new URL(ADMIN).host)) assert.equal(auth(s), undefined, `${s.method} ${s.path}`);
    assert.deepEqual(n.sent.at(-2).headers, { "Content-Type": "application/wasm" });
    // And a 401 from the admin host is the answer: its authority is the cookie, which no token betters.
    n.ask = async () => new Response("Not authorized", { status: 401 });
    const own = adminRequests({ ask: (a, i) => n.ask(a, i), adminOrigin: ADMIN, signedIn: () => true });
    assert.equal((await own.fetch("/native/admin/keys")).status, 401);
});

test("a passkey admin: the chain token to a chain service, renewed on the same clock", async () => {
    const n = node();
    await n.requests.fetch(`${TRANSACT}/stats`, { headers: { Accept: "application/json" } });
    assert.deepEqual(n.sent.map((s) => `${s.method} ${s.path}`), ["POST /admin_login", "GET /stats"]);
    assert.deepEqual(n.sent[0].headers, { Accept: "application/json" });
    assert.deepEqual(n.sent[1].headers, { Accept: "application/json", Authorization: "Bearer chain-1" });
    n.now = START + 299_000;
    await n.requests.fetch(`${TRANSACT}/stats`);
    n.now = START + 300_000;
    await n.requests.fetch("https://vserver.node.example:8080/graphql", { method: "POST" });
    assert.deepEqual(n.calls().map(auth), ["Bearer chain-1", "Bearer chain-1", "Bearer chain-2"]);
    // Refused: one new token, one more try.
    n.refused.add("chain-2");
    assert.equal((await n.requests.fetch(`${TRANSACT}/stats`)).status, 200);
    assert.equal(auth(n.sent.at(-1)), "Bearer chain-3");
    // The admin token is not asked for by any of this, and is not what a chain service is sent.
    assert.equal(n.asked("/admin-login/token"), 0);
    await n.requests.fetch(`${PEERS}/a`);
    assert.equal(auth(n.sent.at(-1)), "Bearer padm.1");
});

test("an admin by other means: the chain token to every other host, never renewed, no admin token asked", async () => {
    const n = node({ session: false });
    await n.requests.fetch(`${PEERS}/graphql`, { method: "POST", credentials: "include", headers: { "Content-Type": "application/graphql" }, body: "query" });
    assert.deepEqual(n.sent.map((s) => `${s.method} ${s.path}`), ["POST /admin_login", "POST /graphql"]);
    // (A POST: the node makes and records a token for it.)
    assert.deepEqual(n.sent[0].init, { method: "POST", credentials: "same-origin", cache: "no-store", headers: { Accept: "application/json" } });
    assert.deepEqual(n.sent[1].init, { method: "POST", credentials: "include", headers: { "Content-Type": "application/graphql", Authorization: "Bearer chain-1" }, body: "query" });
    n.now = START + 40 * 24 * 3600 * 1000;
    await n.requests.fetch(`${TRANSACT}/stats`);
    await n.requests.fetch("https://x-packages.node.example:8080/preinstall", { method: "POST" });
    // A 401 is the answer as it came: nothing is asked again.
    n.refused.add("chain-1");
    assert.equal((await n.requests.fetch(`${PEERS}/connect`, { method: "POST" })).status, 401);
    assert.deepEqual(n.calls().map(auth), Array(4).fill("Bearer chain-1"));
    assert.equal(n.asked("/admin_login"), 1);
    assert.equal(n.asked("/admin-login/token"), 0);
});

test("a node with no chain: no chain token, the request goes as it is, and the node is asked again next time", async () => {
    const n = node({ session: false, chain: false });
    await n.requests.fetch(`${PEERS}/graphql`, { method: "POST", headers: { "Content-Type": "application/graphql" } });
    assert.deepEqual(n.sent[1].init, { method: "POST", headers: { "Content-Type": "application/graphql" } });
    await n.requests.fetch(`${PEERS}/graphql`);
    assert.equal(n.asked("/admin_login"), 2);
    // A passkey admin on such a node still has the admin token for the node's services.
    const p = node({ chain: false });
    await p.requests.fetch(`${PEERS}/graphql`);
    assert.equal(auth(p.sent.at(-1)), "Bearer padm.1");
});

test("a token the node will not give is an error, in the node's words", async () => {
    const n = node();
    n.tokenStatus = 401;
    await assert.rejects(n.requests.fetch(`${PEERS}/a`), /Not authorized/);
    assert.equal(n.calls().length, 0);
    // Nothing of the failure is kept: the next request asks again.
    n.tokenStatus = undefined;
    assert.equal((await n.requests.fetch(`${PEERS}/a`)).status, 200);
});

test("sign-out: both tokens are dropped, and one asked for before it is not kept", async () => {
    const n = node();
    await n.requests.fetch(`${PEERS}/a`);
    await n.requests.fetch(`${TRANSACT}/stats`);
    n.requests.forget();
    await n.requests.fetch(`${PEERS}/b`);
    await n.requests.fetch(`${TRANSACT}/stats`);
    assert.deepEqual(n.calls().map(auth), ["Bearer padm.1", "Bearer chain-1", "Bearer padm.2", "Bearer chain-2"]);
    // A token on its way while the visitor signs out serves the request that asked, and no later one.
    const slow = node();
    let release;
    const held = new Promise((r) => (release = r));
    const ask = slow.ask;
    slow.ask = async (address, init) => {
        if (address === "/admin-login/token" && slow.padm === 0) await held;
        return ask(address, init);
    };
    const requests = adminRequests({ ask: (a, i) => slow.ask(a, i), adminOrigin: ADMIN, signedIn: () => true, now: () => slow.now });
    const pending = requests.fetch(`${PEERS}/a`);
    requests.forget();
    release();
    await pending;
    await requests.fetch(`${PEERS}/b`);
    assert.deepEqual(slow.calls().map(auth), ["Bearer padm.1", "Bearer padm.2"]);
});
