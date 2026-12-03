// @vitest-environment node
// WHAT CROSSES FROM A FRAME TO THE HOST IN ITS WORKER when the frame has read
// the key store (token-reader.ts; on WebKit with the client key from its
// cookie): the answer and nothing else. The user's name in `hello`, the
// token in `token`; never the cookie's text, the client key's bytes in any
// spelling, or a key derived from them.
import { describe, expect, it } from "vitest";

import type { Channel, Payload } from "./host";
import { SAFARI, stores, text, writer } from "./reader-test-stores";
import { type FromHost, type Port, type ToHost, remoteHost } from "./remote";
import { readIdentity } from "./token-reader";

const CHAIN = "00000002FB957AC2042A1865BF8B492EBECBBEF8CF4927442928319D4203B57E";
const KEY_BYTES = Buffer.from(Array.from({ length: 32 }, (_, i) => 0xa0 + i));
const KEY = KEY_BYTES.toString("base64url");
const TOKEN = `${Buffer.from('{"typ":"JWT"}').toString("base64url")}.${Buffer.from(JSON.stringify({ sub: "alice" })).toString("base64url")}.c2ln`;

/** The fields each message from a frame may have (remote.ts `ToHost`): a new one must be added here, by hand. */
const FIELDS: Record<ToHost["t"], string[]> = {
    hello: ["t", "user", "token", "chain", "siblingTemplate", "lock", "floor"],
    attach: ["t", "ch", "app"],
    detach: ["t", "ch"],
    call: ["t", "ch", "id", "method", "args"],
    "network-name": ["t", "ch", "id"],
    submitted: ["t", "n", "ok", "id", "block", "floor", "error"],
    token: ["t", "token"],
};

describe("what a frame that read the key store says to the host in its worker", () => {
    it("is the answer (the user's name, then the token) and nothing of the client key: not the cookie's text, not its 32 bytes, not a derived key", async () => {
        const w = await writer(KEY);
        const local = Object.fromEntries([
            await w.seal(`${CHAIN}:non-trx:host:logged_in_user:tokens2`, text.encode("alice")),
            await w.seal(`${CHAIN}:non-trx:host:query_tokens-alice:tokens2`, text.encode(TOKEN)),
        ]);
        const { env } = stores({ local, noDatabase: true, userAgent: SAFARI, cookies: `__Host-HOSTDB-KEY=${KEY}` });
        // As host-entry.ts's `identity` and frame.ts's `tokenOf` do it: the reader's answer, of which the token is stated.
        const tokenOf = async () => {
            const read = await readIdentity("tokens2", "alice", CHAIN, env);
            return read.ok && read.identity.user === "alice" ? read.identity.token : undefined;
        };

        const posted: ToHost[] = [];
        let toFrame: ((m: FromHost) => void) | undefined;
        const port: Port<FromHost, ToHost> = { post: (m) => void posted.push(m), onMessage: (h) => (toFrame = h) };
        const host = remoteHost(
            port,
            { t: "hello", user: "alice", token: undefined, chain: CHAIN, siblingTemplate: "https://x-app-placeholder.example/", lock: "lock-a", floor: undefined },
            async () => ({ id: "", block: 5, floor: 5 }),
            tokenOf,
            () => undefined,
        );
        const channel = { app: "tokens2", send: (_: Payload) => undefined } as Channel;
        host.attach(channel);
        // The host has no token for its user, and later the node refuses it: the frame reads the key store each time.
        toFrame!({ t: "welcome", needToken: true });
        toFrame!({ t: "renew" });
        host.call(channel, 1, "balances", "{}");
        host.networkName(channel, 2);
        toFrame!({ t: "submit", n: 1, ch: "1", request: { actions: [], confirm: false, app: "tokens2", origin: "tokens2", under: undefined, fuel: 0 } });
        await new Promise((r) => setTimeout(r, 50));
        host.detach(channel);

        expect(posted.map((m) => m.t).sort()).toEqual(["attach", "call", "detach", "hello", "network-name", "submitted", "token", "token"]);
        // The token's message is exactly the token.
        expect(posted.filter((m) => m.t === "token")).toEqual([
            { t: "token", token: TOKEN },
            { t: "token", token: TOKEN },
        ]);
        for (const message of posted) {
            // No field the protocol does not name, and every value plain data: a string, a number, a boolean or nothing (no CryptoKey, no bytes).
            for (const [field, value] of Object.entries(message)) {
                expect(FIELDS[message.t], `${message.t}.${field}`).toContain(field);
                expect(["string", "number", "boolean", "undefined"], `${message.t}.${field} is ${Object.prototype.toString.call(value)}`).toContain(typeof value);
            }
            // The client key in no spelling: the cookie's text, standard base64, hex, or its bytes as a list of numbers.
            const said = JSON.stringify(message);
            for (const spelling of [KEY, KEY_BYTES.toString("base64"), KEY_BYTES.toString("base64").replace(/=+$/, ""), KEY_BYTES.toString("hex"), KEY_BYTES.toString("hex").toUpperCase(), Array.from(KEY_BYTES).join(","), "HOSTDB-KEY"])
                expect(said.includes(spelling), `${message.t} carries the client key (${spelling.slice(0, 6)}…)`).toBe(false);
        }
    });
    it("a frame whose reader has no answer states no token; it does not state why, nor anything it read", async () => {
        const { env } = stores({ local: {}, noDatabase: true, userAgent: SAFARI, cookies: `__Host-HOSTDB-KEY=${KEY}` });
        const posted: ToHost[] = [];
        let toFrame: ((m: FromHost) => void) | undefined;
        remoteHost(
            { post: (m) => void posted.push(m), onMessage: (h) => (toFrame = h) },
            { t: "hello", user: "alice", token: undefined, chain: CHAIN, siblingTemplate: "https://x-app-placeholder.example/", lock: "lock-a" },
            async () => ({ id: "" }),
            async () => {
                const read = await readIdentity("tokens2", "alice", CHAIN, env);
                return read.ok ? read.identity.token : undefined;
            },
            () => undefined,
        );
        toFrame!({ t: "welcome", needToken: true });
        await new Promise((r) => setTimeout(r, 30));
        expect(posted.at(-1)).toEqual({ t: "token", token: undefined });
        expect(JSON.stringify(posted).includes(KEY)).toBe(false);
    });
});
