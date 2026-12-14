// WHO IS GIVEN A TICKET FOR THE INTRODUCER (./intro-ticket.ts): the dock, for the account its host runs as, at this
// network's own node; and that the token goes to the introducer and to nobody else.
import { describe, expect, it } from "vitest";

import { askTicket, ticketWhose } from "./intro-ticket";

const sibling = (app: string, path: string) => `https://${app}.net.example:8443${path}`;
const dock = { app: "home" };

describe("whose ticket a request is for", () => {
    it("the dock's own channel, for the account its host runs as: this node's introducer", () => {
        expect(ticketWhose("home", dock, "alice", { as: "alice" }, sibling)).toEqual({ ok: true, account: "alice", ticket: "https://x-intro.net.example:8443/ticket", socket: "wss://x-intro.net.example:8443/socket" });
        expect(ticketWhose("home", dock, "alice", { as: "alice", provider: "https://net.example:8443" }, sibling)).toMatchObject({ ok: true });
        expect(ticketWhose("home", dock, "alice", { as: "alice" }, (app, path) => `http://${app}.psichat.localhost:8380${path}`)).toMatchObject({ socket: "ws://x-intro.psichat.localhost:8380/socket" });
    });

    it("NO APP'S PAGE: not at its own address, not through the dock as an app's view, not the terminal page", () => {
        expect(ticketWhose("chat", { app: "chat" }, "alice", { as: "alice" }, sibling)).toMatchObject({ ok: false, code: "refused" });
        expect(ticketWhose("home", { app: "chat", shell: "home" }, "alice", { as: "alice" }, sibling)).toMatchObject({ ok: false, code: "refused" });
        expect(ticketWhose("home", { app: "home", shell: "home", terminal: true }, "alice", { as: "alice" }, sibling)).toMatchObject({ ok: false, code: "refused" });
        expect(ticketWhose("cli", { app: "home", shell: "cli" }, "alice", { as: "alice" }, sibling)).toMatchObject({ ok: false, code: "refused" });
    });

    it("only for the account the host runs as", () => {
        expect(ticketWhose("home", dock, "alice", { as: "bob" }, sibling)).toMatchObject({ ok: false, code: "another-account" });
        expect(ticketWhose("home", dock, undefined, { as: "alice" }, sibling)).toMatchObject({ ok: false, code: "another-account" });
        expect(ticketWhose("home", dock, "", { as: "" }, sibling)).toMatchObject({ ok: false, code: "another-account" });
    });

    it("another provider's node is said to be not built, and nothing is asked of it", () => {
        expect(ticketWhose("home", dock, "alice", { as: "alice", provider: "https://other.example" }, sibling)).toMatchObject({ ok: false, code: "unavailable" });
        expect(ticketWhose("home", dock, "alice", { as: "alice", provider: "https://x-intro.net.example:8443" }, sibling)).toMatchObject({ ok: false, code: "unavailable" });
        expect(ticketWhose("home", dock, "alice", { as: "alice", provider: 7 }, sibling)).toMatchObject({ ok: false, code: "refused" });
    });
});

describe("asking for the ticket", () => {
    it("sends the token to the introducer as a bearer, with no cookie, and hands on only the ticket", async () => {
        const asked: { url: string; init: RequestInit }[] = [];
        const ask = (async (url: string, init: RequestInit) => {
            asked.push({ url, init });
            return new Response(JSON.stringify({ ticket: "0123456789abcdef0123456789abcdef" }), { status: 200 });
        }) as typeof fetch;
        expect(await askTicket("https://x-intro.net.example/ticket", "TOKEN", ask)).toBe("0123456789abcdef0123456789abcdef");
        expect(asked).toHaveLength(1);
        expect(asked[0].init).toMatchObject({ method: "POST", credentials: "omit", headers: { Authorization: "Bearer TOKEN" } });
    });

    it("gives nothing without a token, on a refusal, or for an answer that is not a ticket", async () => {
        const never = (async () => {
            throw new Error("asked");
        }) as typeof fetch;
        expect(await askTicket("https://x-intro.net.example/ticket", undefined, never)).toBeUndefined();
        expect(await askTicket("https://x-intro.net.example/ticket", "T", never)).toBeUndefined();
        expect(await askTicket("https://x-intro.net.example/ticket", "T", (async () => new Response("no", { status: 401 })) as typeof fetch)).toBeUndefined();
        expect(await askTicket("https://x-intro.net.example/ticket", "T", (async () => new Response(JSON.stringify({ ticket: "TOKEN-LIKE" }))) as typeof fetch)).toBeUndefined();
    });
});
