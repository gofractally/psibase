import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { afterEach, describe, expect, it, vi } from "vitest";

import { Markdown } from "../markdown";
import { commitment, home, samePass, syncPass } from "./home";
import { type EventInfo, type Ticket, amount, format } from "./plugin";

describe("token prices", () => {
    it("keeps all digits of a quote past the JS integer range", () => {
        const text = "1844674407370955.1615";
        const units = amount(text, 4);
        expect(units).toBe("18446744073709551615");
        expect(
            format({
                token: 2,
                amount: BigInt(units),
                label: "psi",
                precision: 4,
            }),
        ).toBe(text + " psi");
        expect(format({ token: 9, amount: 5n, label: "", precision: 0 })).toBe(
            "5 #9",
        );
        expect(amount("0.001", 3)).toBe("1");
    });
    it.each([
        "0",
        "-0.01",
        "1e3",
        "0.00011",
        "3.",
        " 1",
        "1844674407370955.1616",
    ])("rejects rather than rounding %s", (value) => {
        expect(() => amount(value, 4)).toThrow();
    });
});

it("renders brochure structure without accepting attributed HTML, remote images or script URLs", () => {
    const html = renderToStaticMarkup(
        createElement(Markdown, {
            text: "## Doors\n\n- **Six**\n- [Map](https://example.org/map)\n\n<script>alert(1)</script> <img src=x> [X](javascript:foo)",
        }),
    );
    expect(html).toContain("<h3>Doors</h3>");
    expect(html).toContain("<strong>Six</strong>");
    expect(html).toContain('href="https://example.org/map"');
    expect(html).not.toMatch(/<script|<img|href="javascript:/);
});

const origin = "https://home.test.localhost:7111";
const pub = "02" + "ee".repeat(32);
const setup = (offline = true) => {
    const target = new EventTarget();
    const calls: string[] = [];
    const source = {
        postMessage: (msg: { op: string; id: string }, to: string) => {
            expect(to).toBe(origin);
            calls.push(msg.op);
            const send = (from: unknown, url: string, key: string) => {
                const event = Object.assign(new Event("message"), {
                    source: from,
                    origin: url,
                    data: {
                        type: "psibase-pass-result",
                        id: msg.id,
                        ok: true,
                        publicKey: key,
                        ready: true,
                        offline,
                    },
                });
                target.dispatchEvent(event);
            };
            send(source, "https://different.test.localhost:7111", "forged");
            send({}, "https://home.test.localhost:7111", "forged");
            send(source, origin, pub);
        },
    };
    vi.stubGlobal("window", {});
    vi.stubGlobal("location", new URL("https://tickets.test.localhost:7111/"));
    vi.stubGlobal("parent", source);
    vi.stubGlobal("addEventListener", target.addEventListener.bind(target));
    vi.stubGlobal(
        "removeEventListener",
        target.removeEventListener.bind(target),
    );
    return calls;
};
afterEach(() => vi.unstubAllGlobals());
const event = {
    title: "Illustration",
    venue: "Pier 9",
    zone: "UTC",
    starts: 1812000000,
} as EventInfo;
const ticket = { id: 54, revision: 2n, context: new Uint8Array(32) } as Ticket;
describe("Home handshake", () => {
    it("skips unrelated issuance but resynchronizes a changed pass or rollback", () => {
        const original = {
            ticket: { ...ticket, key: new Uint8Array(32) },
            event,
            block: 12,
        };
        const next = {
            ticket: { ...original.ticket },
            event: { ...event, issued: 42 },
            block: 20,
        };
        expect(samePass(original, next)).toBe(true);
        expect(samePass(original, { ...next, block: 11 })).toBe(false);
        expect(
            samePass(original, {
                ...next,
                event: { ...event, venue: "Pier 6" },
            }),
        ).toBe(false);
        for (const change of [
            { revision: 3n },
            { used: 121 },
            { offered: "bob" },
            { context: new Uint8Array(32).fill(1) },
            { key: new Uint8Array(32).fill(1) },
        ]) {
            expect(
                samePass(original, {
                    ...next,
                    ticket: { ...next.ticket, ...change },
                }),
            ).toBe(false);
        }
    });
    it("accepts only the owning Home window on this network", async () => {
        setup();
        expect((await home("status", { nftId: 54 })).publicKey).toBe(pub);
        await expect(commitment("04" + "aa".repeat(64))).rejects.toThrow();
    });
    it("suspends a pass when the current key no longer matches", async () => {
        const calls = setup();
        expect(
            await syncPass({ ...ticket, key: new Uint8Array(32) }, event, 12),
        ).toBe("other");
        expect(calls).toEqual(["status", "suspend"]);
    });
    it.each([true, false])(
        "requires a working shell to advertise offline readiness (%s)",
        async (offline) => {
            const calls = setup(offline);
            const state = await syncPass(
                { ...ticket, key: await commitment(pub) },
                event,
                12,
            );
            expect(calls).toEqual(["status", "sync"]);
            expect(state).toBe(offline ? "ready" : "online");
        },
    );
});
