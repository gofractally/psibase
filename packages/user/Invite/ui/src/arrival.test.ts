import { describe, expect, it } from "vitest";

import { arrivalPath, askNext, vaultWindow, wayWords, writtenNext } from "./arrival";

describe("the arrival's address", () => {
    it("is the welcome and the invite, and the destination only when the sign-up service gave one", () => {
        expect(arrivalPath("signupsvc", "8f3k2a")).toBe("/?welcome=signupsvc&invite=8f3k2a");
        expect(arrivalPath("signupsvc", "8f3k2a", "chat/room%205%3Fa%3D1%26b")).toBe("/?welcome=signupsvc&invite=8f3k2a&next=chat/room%205%3Fa%3D1%26b");
        // Read out of the address once, it is the destination's text.
        expect(new URL(`https://home.example${arrivalPath("a", "b", "chat/room%205%3Fa%3D1%26b%25")}`).searchParams.get("next")).toBe("chat/room 5?a=1&b%");
    });

    it("takes from the service's answer only what is one query value after an app's name", () => {
        expect(writtenNext({ next: "chat/" })).toBe("chat/");
        expect(writtenNext({ next: "chat/a/b%20c%3Fd%3De" })).toBe("chat/a/b%20c%3Fd%3De");
        for (const said of [
            null,
            undefined,
            "chat/",
            {},
            { next: null },
            { next: 5 },
            { next: "" },
            { next: "chat" },
            { next: "/chat" },
            { next: "Chat/x" },
            { next: "chat/x&welcome=mallory" },
            { next: "chat/x#y" },
            { next: "chat/x?y" },
            { next: "chat/x=y" },
            { next: "chat/x y" },
            { next: "https://evil.example/" },
            { next: "evil.example/x" },
            { next: `chat/${"a".repeat(1536)}` },
        ])
            expect(writtenNext(said), JSON.stringify(said)).toBeUndefined();
    });

    it("asks the sign-up service by the invite's id, with the browser's cookies, and is told nothing by a failure", async () => {
        const asked: [string, RequestInit | undefined][] = [];
        const answer = (reply: () => Response | Promise<Response>) =>
            (async (input: RequestInfo | URL, init?: RequestInit) => {
                asked.push([String(input), init]);
                return reply();
            }) as typeof fetch;
        expect(await askNext("https://x-signup.example", "8f3k2a", answer(() => Response.json({ next: "chat/room" })))).toBe("chat/room");
        expect(asked[0][0]).toBe("https://x-signup.example/arrival?invite=8f3k2a");
        expect(asked[0][1]?.credentials).toBe("include");
        expect(await askNext("https://x-signup.example", "8f3k2a", answer(() => Response.json({ next: null })))).toBeUndefined();
        expect(await askNext("https://x-signup.example", "8f3k2a", answer(() => new Response("no", { status: 403 })))).toBeUndefined();
        expect(await askNext("https://x-signup.example", "8f3k2a", answer(() => new Response("<html>")))).toBeUndefined();
        expect(await askNext("https://x-signup.example", "8f3k2a", answer(() => Promise.reject(new Error("offline"))))).toBeUndefined();
        // An id that is not an invite's is not asked about.
        const before = asked.length;
        expect(await askNext("https://x-signup.example", "8f3k2a&x=1", answer(() => Response.json({ next: "chat/room" })))).toBeUndefined();
        expect(asked.length).toBe(before);
    });
});

describe("the vault's window a sign-up opens", () => {
    const VAULT = "https://vault.net.test:8443";
    const BACK = "https://invite.net.test:8443/i/8f3k2a";
    it("is the address it always was for a passkey: the name, Home, the arrival, the way back, and nothing more", () => {
        const to = new URL(vaultWindow(VAULT, "alice1", arrivalPath("bob", "8f3k2a"), BACK));
        expect(to.origin + to.pathname).toBe(`${VAULT}/passkey.html`);
        expect(Object.fromEntries(to.searchParams)).toEqual({ do: "invite", account: "alice1", app: "home", path: "/?welcome=bob&invite=8f3k2a", return: BACK });
    });
    it("says the person chose another way only when they pressed for it", () => {
        const to = new URL(vaultWindow(VAULT, "alice1", "/", BACK, true));
        expect(Object.fromEntries(to.searchParams)).toEqual({ do: "invite", account: "alice1", app: "home", path: "/", return: BACK, other: "1" });
    });
});

describe("what the page says of the way the person chose", () => {
    it("speaks of the passkey to a person who pressed the passkey's button, in the words it always had", () => {
        expect(wayWords(false)).toEqual({
            noWindow: "Your browser did not open the window where the passkey is made. Allow pop-ups for this page and press again.",
            cancelled: "The passkey was not made. Press again when you are ready.",
            unsupported: "This browser could not make a passkey. Try a current Safari, Chrome, Edge or Firefox, on a device with a screen lock.",
            signIn: "Your account is made. Sign in with the passkey you just made.",
        });
    });
    it('says nothing of a passkey to a person who pressed "Other options": every line speaks of the secret key', () => {
        for (const [, line] of Object.entries(wayWords(true))) {
            expect(line).not.toMatch(/passkey/i);
            expect(line).toMatch(/secret key/);
        }
    });
});
