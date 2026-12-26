import { describe, expect, it } from "vitest";

import { isRoute } from "./desk";
import { WORD_BYTES, askPage, canonicalOf, goRuling, mayBeFolder, servedAs, withSlash, keysOpens, leftWords, pathAsRead, pathSaid, posts, slotAsked, slotHello, slotKeysNotHere, slotKeysReady, slotLoaded, slotMade, slotWaited, wordOf, type Slot } from "./slot";

const OWN = "https://notes.net.example";
const OTHER = "https://supervisor.net.example";
const PATH = "/list?x=1#top";

/**
 * A run of what the dock sees of one frame, made with the word "w" at PATH. `load`; `waited`; `hello:<word>` (at
 * PATH), `hello:<word>:<path>`, `hello` (no word); `other:<word>` (the same from another origin).
 */
const made = (keys?: string) => slotMade("w", PATH, keys);
const step = (slot: Slot, said: string): Slot => {
    const [what, word, path] = said.split(":");
    if (what === "load") return slotLoaded(slot);
    if (what === "waited") return slotWaited(slot);
    if (what === "ready") return slotKeysReady(slot, OWN, OWN, word);
    return slotHello(slot, what === "hello" ? OWN : OTHER, OWN, word, path ?? PATH);
};
const run = (...steps: string[]): Slot => steps.reduce(step, made());

describe("what a slot may show", () => {
    it("shows nothing of a frame before its hello, and says nothing yet", () => {
        expect(run().cover).toBe("wait");
        expect(run("load").cover).toBe("wait");
    });

    it("posts the word at the frame's FIRST load only, and nothing at any later one", () => {
        expect(posts(run())).toBeUndefined();
        expect(posts(run("load"))).toBe("w");
        expect(posts(run("load", "load"))).toBeUndefined();
        expect(posts(run("load", "hello:w", "load"))).toBeUndefined();
        expect(posts(run("load", "load", "load"))).toBeUndefined();
    });

    it("answers a page that asks for the word only at its origin, while the frame has loaded no more than once", () => {
        expect(slotAsked(run(), OWN, OWN)).toBe("w");
        expect(slotAsked(run("load"), OWN, OWN)).toBe("w");
        // (Not once the page has greeted: who asks then is not a page that needs it.)
        expect(slotAsked(run("load", "hello:w"), OWN, OWN)).toBeUndefined();
        expect(slotAsked(run("hello:w"), OWN, OWN)).toBeUndefined();
        expect(slotAsked(run("load", "hello:v"), OWN, OWN)).toBe("w");
        expect(slotAsked(run("load", "waited"), OWN, OWN)).toBe("w");
        expect(slotAsked(run(), OTHER, OWN)).toBeUndefined();
        expect(slotAsked(run("load"), OTHER, OWN)).toBeUndefined();
        expect(slotAsked(run("load", "load"), OWN, OWN)).toBeUndefined();
        expect(slotAsked(run("load", "hello:w", "load"), OWN, OWN)).toBeUndefined();
        expect(slotAsked(run("load", "hello:w:/elsewhere"), OWN, OWN)).toBeUndefined();
    });

    it("shows the frame for the word and the path the dock started, before the load (the page asked) or after", () => {
        expect(run("hello:w").cover).toBeUndefined();
        expect(run("hello:w", "load").cover).toBeUndefined();
        expect(run("load", "hello:w").cover).toBeUndefined();
        // (Said again, as a library that both asked and was posted to might: nothing changes.)
        expect(run("hello:w", "load", "hello:w").cover).toBeUndefined();
    });

    it("is not lifted by a hello with no word or another word, and such a hello changes nothing", () => {
        expect(run("load", "hello")).toEqual(run("load"));
        expect(run("load", "hello:v")).toEqual(run("load"));
        expect(run("load", "hello:")).toEqual(run("load"));
        expect(slotHello(run("load"), OWN, OWN, undefined, PATH)).toEqual(run("load"));
        expect(slotHello(run("load"), OWN, OWN, ["w"], PATH)).toEqual(run("load"));
        expect(run("load", "hello:w", "hello:v").cover).toBeUndefined();
    });

    it("is not lifted by the word from another origin", () => {
        expect(run("load", "other:w")).toEqual(run("load"));
        expect(run("load", "waited", "other:w").cover).toBe("silent");
    });

    it("REFUSES the right word with another path, or with none: the word is dead and the slot covered", () => {
        for (const path of ["/list?x=1", "/list?x=1#bottom", "/list", "/", "/list?x=2#top", `${PATH}/`, ""]) {
            const refused = step(run("load"), `hello:w:${path}`);
            expect(refused.cover, path).toBe("left");
            expect(refused.word, path).toBeUndefined();
        }
        for (const path of [undefined, 7, null, [PATH]]) expect(slotHello(run("load"), OWN, OWN, "w", path).cover, String(path)).toBe("left");
        // (And after it, the right path lifts nothing, nor is the word given again.)
        expect(run("load", "hello:w:/other", "hello:w").cover).toBe("left");
        expect(slotAsked(run("hello:w:/other"), OWN, OWN)).toBeUndefined();
        // (A page that was shown and then says another path: covered.)
        expect(run("load", "hello:w", "hello:w:/other").cover).toBe("left");
    });

    it("takes the path as the browser reads it at the app's origin, on both sides: a path that needs encoding is greeted either way it is written", () => {
        const spaced = slotLoaded(slotMade("w", pathAsRead(OWN, "/a b/ü?q=c d#é f")));
        expect(spaced.path).toBe("/a%20b/%C3%BC?q=c%20d#%C3%A9%20f");
        // (As the document reads its own address, as the dock was asked for it, and a mix of the two.)
        for (const path of ["/a%20b/%C3%BC?q=c%20d#%C3%A9%20f", "/a b/ü?q=c d#é f", "/a%20b/ü?q=c d#%C3%A9 f", "/a b/x/../ü?q=c d#é f", `${OWN}/a b/ü?q=c d#é f`]) expect(slotHello(spaced, OWN, OWN, "w", path).cover, path).toBeUndefined();
        // (Still another path: refused.)
        for (const path of ["/a%20b/%C3%BC?q=c%20d", "/a%2520b/%C3%BC?q=c%20d#%C3%A9%20f", "/a b/u?q=c d#é f", "/A b/ü?q=c d#é f", "a b/ü?q=c d#é f/"]) expect(slotHello(spaced, OWN, OWN, "w", path).cover, path).toBe("left");
        // (What reads as an address of ANOTHER origin is no path of this app, whatever its path part.)
        for (const path of [`${OTHER}${PATH}`, `//supervisor.net.example${PATH}`, `/\\supervisor.net.example${PATH}`, `http://notes.net.example${PATH}`, "https://"]) expect(slotHello(run("load"), OWN, OWN, "w", path).cover, path).toBe("left");
        expect(pathSaid(OWN, PATH)).toBe(PATH);
        expect(pathSaid(OWN, `${OTHER}${PATH}`)).toBeUndefined();
        expect(pathSaid(OWN, 7)).toBeUndefined();
        // (A relative path is read at the origin's root, as the dock has no page of the app to read it against.)
        expect(pathSaid(OWN, "list?x=1#top")).toBe(PATH);
    });

    it("says the page did not come up when the wait after the load runs out with no hello", () => {
        expect(run("load", "waited").cover).toBe("silent");
        expect(run("load", "hello:w", "waited").cover).toBeUndefined();
        expect(run("waited").cover).toBe("wait");
        // (A page that came up late, after the note: there after all.)
        expect(run("load", "waited", "hello:w").cover).toBeUndefined();
    });

    it("covers the slot AT a second load, kills the word, and nothing lifts it", () => {
        const gone = run("load", "hello:w", "load");
        expect(gone.cover).toBe("left");
        expect(gone.word).toBeUndefined();
        expect(run("load", "hello:w", "load", "hello:w").cover).toBe("left");
        expect(run("load", "hello:w", "load", "hello").cover).toBe("left");
        expect(run("load", "hello:w", "load", "waited").cover).toBe("left");
        expect(run("load", "hello:w", "load", "load", "hello:w").cover).toBe("left");
        // (Before the hello too: the document was replaced before it answered.)
        expect(run("load", "load", "hello:w").cover).toBe("left");
        // (And one that got its hello in before its own load, then moved: covered at the second load.)
        expect(run("hello:w", "load", "load").cover).toBe("left");
    });

    describe("Account & keys: the load's word AND the keys-open word", () => {
        const opened = slotLoaded(made("k"));

        it("posts only the load's word at the load; keys-open is posted when the hello is TAKEN, once, and to no slot that is not the keys view", () => {
            expect(posts(opened)).toBe("w");
            expect(keysOpens(made("k"), opened)).toBeUndefined();
            expect(keysOpens(opened, step(opened, "hello:w"))).toBe("k");
            // (Before the load too, for a page that asked for its word.)
            expect(keysOpens(made("k"), step(made("k"), "hello:w"))).toBe("k");
            // (Not for a hello that is not taken: no word, another word, the keys word, another origin, another path.)
            for (const said of ["hello", "hello:v", "hello:k", "other:w", "hello:w:/sign-in.html?step=account"]) expect(keysOpens(opened, step(opened, said)), said).toBeUndefined();
            // (Not again for the hello said again, nor after a later load.)
            const greeted = step(opened, "hello:w");
            expect(keysOpens(greeted, step(greeted, "hello:w"))).toBeUndefined();
            expect(keysOpens(greeted, slotLoaded(greeted))).toBeUndefined();
            // (A slot that is not the keys view: never.)
            expect(keysOpens(run("load"), run("load", "hello:w"))).toBeUndefined();
        });

        it("is shown only when both have come back", () => {
            expect(opened.cover).toBe("wait");
            expect(step(opened, "hello:w").cover).toBe("wait");
            expect(step(opened, "ready:k").cover).toBe("wait");
            expect(step(step(opened, "hello:w"), "ready:k").cover).toBeUndefined();
            expect(step(step(opened, "ready:k"), "hello:w").cover).toBeUndefined();
        });

        it("takes neither word for the other, nor either from another origin", () => {
            expect(step(step(opened, "hello:w"), "ready:w").cover).toBe("wait");
            expect(step(step(opened, "ready:k"), "hello:k").cover).toBe("wait");
            expect(slotKeysReady(step(opened, "hello:w"), OTHER, OWN, "k").cover).toBe("wait");
            expect(step(step(opened, "other:w"), "ready:k").cover).toBe("wait");
            expect(slotKeysReady(step(opened, "hello:w"), OWN, OWN, undefined).cover).toBe("wait");
        });

        it("a slot that was sent no keys-open is not moved by keys-ready, and needs only its hello", () => {
            expect(run("load", "ready:w")).toEqual(run("load"));
            expect(run("load", "ready:k")).toEqual(run("load"));
            expect(run("load", "ready:k", "hello:w").cover).toBeUndefined();
        });

        it("a second load of that frame kills both words", () => {
            const gone = slotLoaded(step(step(opened, "hello:w"), "ready:k"));
            expect(gone.cover).toBe("left");
            expect(step(step(gone, "hello:w"), "ready:k").cover).toBe("left");
            expect(step(step(slotLoaded(opened), "ready:k"), "hello:w").cover).toBe("left");
            expect(posts(gone)).toBeUndefined();
        });

        it("the hello with another path refuses the keys view too, whatever keys-ready says after", () => {
            expect(step(step(opened, "hello:w:/sign-in.html?step=account"), "ready:k").cover).toBe("left");
        });

        it("says the page did not come up when the wait runs out with either still out, and takes them late", () => {
            expect(slotWaited(opened).cover).toBe("silent");
            expect(slotWaited(step(opened, "hello:w")).cover).toBe("silent");
            expect(slotWaited(step(opened, "ready:k")).cover).toBe("silent");
            expect(slotWaited(step(step(opened, "hello:w"), "ready:k")).cover).toBeUndefined();
            expect(step(step(slotWaited(opened), "hello:w"), "ready:k").cover).toBeUndefined();
        });

        // THE PAGE SAYS ITS KEYS ARE NOT IN THE FRAME (`keys-not-here`, gofractally/psibase#3338): whether the dock
        // takes that word. What it then does is desk.ts `keysElsewhere`.
        describe("keys-not-here", () => {
            /** The keys slot with its hello taken: the dock has posted keys-open with "k". */
            const told = step(opened, "hello:w");

            it("is taken from the keys slot, at the app's origin, with the word of the dock's keys-open", () => {
                // FAULT: the page's word is never taken, and the stage waits over a frame that draws nothing.
                expect(slotKeysNotHere(told, OWN, OWN, "k")).toBe(true);
            });

            it("and after keys-ready with that word too: the page found later that it has nothing of the keys to draw", () => {
                // FAULT: the cover stays lifted over a document that hid itself again, and nothing takes the tab.
                expect(slotKeysNotHere(step(told, "ready:k"), OWN, OWN, "k")).toBe(true);
            });

            it("is nothing from another origin", () => {
                // FAULT: a document of another origin in that frame sends the tab to the sign-in page.
                expect(slotKeysNotHere(told, OTHER, OWN, "k")).toBe(false);
            });

            it("is nothing with the load's word, or any word that is not the keys-open's", () => {
                // FAULT: whoever is in the keys slot sends the tab away without the dock's word.
                expect(["w", "x"].map((word) => slotKeysNotHere(told, OWN, OWN, word))).toEqual([false, false]);
            });

            it("is nothing in a slot that was sent no keys-open (every app's), with no word or with its own", () => {
                // FAULT: an app's page sends the tab to the sign-in page by saying keys-not-here.
                expect([undefined, "w"].map((word) => slotKeysNotHere(run("load", "hello:w"), OWN, OWN, word))).toEqual([false, false]);
            });

            it("is nothing once that frame has loaded again: the word is dead, answered or not", () => {
                // FAULT: a document that replaced the keys page in its frame still speaks with the word it answered.
                expect(slotKeysNotHere(slotLoaded(step(told, "ready:k")), OWN, OWN, "k")).toBe(false);
                // FAULT: or with the word that was never answered.
                expect(slotKeysNotHere(slotLoaded(told), OWN, OWN, "k")).toBe(false);
            });
        });
    });

    it("says whose page left and offers the one press", () => {
        expect(leftWords("Notes")).toEqual({ said: "Notes's page left for another page.", press: "Reload Notes" });
    });

    it("makes a word of 192 random bits as text, each byte in it", () => {
        expect(WORD_BYTES).toBeGreaterThanOrEqual(16);
        expect(wordOf(new Uint8Array([0, 1, 255, 16]))).toBe("0001ff10");
        expect(wordOf(new Uint8Array(WORD_BYTES).fill(7))).toHaveLength(WORD_BYTES * 2);
    });

    it("reads a path it starts as the document at it reads its own", () => {
        expect(pathAsRead(OWN, "/list?x=1#top")).toBe("/list?x=1#top");
        expect(pathAsRead(OWN, "/")).toBe("/");
        expect(pathAsRead(OWN, "/a/../b")).toBe("/b");
        expect(pathAsRead(OWN, "/a b?q=c d")).toBe("/a%20b?q=c%20d");
        expect(pathAsRead(OWN, "/x#")).toBe("/x");
    });
});

describe("the path the node serves", () => {
    it("asks the node only for a path that may be a folder", () => {
        for (const path of ["/account", "/a/b", "/account?x=1#y", "/app/favor", "/a.b/c", "/x#y.z", "/x?f=a.b"]) expect(mayBeFolder(path), path).toBe(true);
        for (const path of ["/", "/account/", "/account/?x=1", "/sign-in.html?step=manage", "/a/b.css", "/.well-known", "/a/#x"]) expect(mayBeFolder(path), path).toBe(false);
    });

    it("starts the path with the slash only when the path is redirected and the one with the slash is served", () => {
        expect(canonicalOf("/account", "redirect", "served")).toBe("/account/");
        expect(canonicalOf("/account?funds=back#top", "redirect", "served")).toBe("/account/?funds=back#top");
        expect(canonicalOf("/a/b#x", "redirect", "served")).toBe("/a/b/#x");
        // (Served where it is: a file, or a route the app's page reads.)
        expect(canonicalOf("/app/favor", "served", "served")).toBe("/app/favor");
        expect(canonicalOf("/app/favor", "served", "none")).toBe("/app/favor");
        // (A redirect that is not to the folder: the gate's, to the sign-in page. Started as it is, and covered.)
        expect(canonicalOf("/account", "redirect", "redirect")).toBe("/account");
        expect(canonicalOf("/account", "redirect", "none")).toBe("/account");
        // (No answer, or not there.)
        expect(canonicalOf("/account", "none", "served")).toBe("/account");
        expect(canonicalOf("/account", "none", "none")).toBe("/account");
        // (Never for a path that is not asked about.)
        expect(canonicalOf("/account/", "redirect", "served")).toBe("/account/");
        expect(canonicalOf("/x.html", "redirect", "served")).toBe("/x.html");
        expect(withSlash("/a?b#c")).toBe("/a/?b#c");
    });

    it("reads the node's answer through /proxy/: a redirect is its refusal that says so", () => {
        expect(servedAs(502, "the service answered with a redirect, which a proxied request does not follow")).toBe("redirect");
        expect(servedAs(502, "something else")).toBe("none");
        expect(servedAs(502, undefined)).toBe("none");
        // (A page is not delivered through /proxy/, and that it is there is said by the refusal.)
        expect(servedAs(403, undefined)).toBe("served");
        expect(servedAs(200, undefined)).toBe("served");
        for (const status of [404, 500, 301, 302, 0]) expect(servedAs(status, "redirect"), String(status)).toBe("none");
    });
});

describe("the approval window's page", () => {
    const APPROVE = "/approve.html?request=7&user=alice";
    const up = slotLoaded(slotMade("w", pathAsRead(OWN, APPROVE)));
    const hello = (slot: Slot, word: unknown, path: unknown = APPROVE, origin = OWN) => slotHello(slot, origin, OWN, word, path);

    it("is not shown before its hello, nor for a hello with no word, another word, or from another origin", () => {
        expect(askPage(slotMade("w", APPROVE))).toBe("wait");
        expect(askPage(up)).toBe("wait");
        for (const word of [undefined, "", "v", "0".repeat(48), 7, ["w"]]) expect(askPage(hello(up, word)), String(word)).toBe("wait");
        expect(askPage(hello(up, "w", APPROVE, OTHER))).toBe("wait");
        // (Nor when the wait ran out: the window then says its own words; the page is still not shown.)
        expect(askPage(slotWaited(up))).toBe("wait");
        expect(askPage(hello(slotWaited(up), undefined))).toBe("wait");
    });

    it("is shown for the word of its load with the path the dock started, also when it comes late", () => {
        expect(askPage(hello(up, "w"))).toBe("shown");
        expect(askPage(hello(slotWaited(up), "w"))).toBe("shown");
        expect(askPage(hello(hello(up, "v"), "w"))).toBe("shown");
    });

    it("is gone for the word with another path or none, and at a load of its own, and nothing brings it back", () => {
        for (const path of ["/approve.html", "/approve.html?request=8&user=alice", "/", null, 7]) expect(askPage(hello(up, "w", path)), String(path)).toBe("gone");
        expect(askPage(hello(hello(up, "w", "/"), "w"))).toBe("gone");
        expect(askPage(slotLoaded(up))).toBe("gone");
        expect(askPage(slotLoaded(hello(up, "w")))).toBe("gone");
        expect(askPage(hello(slotLoaded(hello(up, "w")), "w"))).toBe("gone");
    });
});

describe("a page asks to go on", () => {
    const shown = run("load", "hello:w");
    const ask = (over: Partial<Parameters<typeof goRuling>[0]>) => goRuling({ path: "/next?x=1#y", named: undefined, app: "notes", keys: false, slot: shown, asking: false, isRoute, ...over });

    it("goes to a path of its own app, the path as asked, also before its frame's load if it is shown", () => {
        expect(ask({})).toEqual({ go: "/next?x=1#y" });
        expect(ask({ named: "notes" })).toEqual({ go: "/next?x=1#y" });
        expect(ask({ path: "/" })).toEqual({ go: "/" });
        expect(ask({ slot: run("hello:w") })).toEqual({ go: "/next?x=1#y" });
    });

    it("is refused, with the reason, for anything that is not a path of this app", () => {
        for (const path of ["//evil.example/x", "https://evil.example/", "javascript:alert(1)", "/\\evil.example", "\\\\evil.example", "next", "", "/a\nb", undefined, 7, { path: "/" }, `/${"a".repeat(5000)}`]) expect(ask({ path }), String(path)).toEqual({ why: "bad-path" });
    });

    it("is refused for another app's slot", () => {
        expect(ask({ named: "tokens" })).toEqual({ why: "not-your-slot" });
        expect(ask({ named: 3 })).toEqual({ why: "not-your-slot" });
    });

    it("is refused from Account & keys, whatever it asks", () => {
        expect(ask({ keys: true })).toEqual({ why: "keys-slot" });
        expect(ask({ keys: true, app: "supervisor", named: "supervisor", path: "/" })).toEqual({ why: "keys-slot" });
    });

    it("is refused while a question is open over the app", () => {
        expect(ask({ asking: true })).toEqual({ why: "approval-open" });
    });

    it("is refused from a page that is not shown: busy before its frame's load, not its slot after, and not its slot at any time once it is dead", () => {
        expect(ask({ slot: made() })).toEqual({ why: "busy" });
        // (Refused for its path BEFORE its frame's load: dead, so not its slot, though the frame has not loaded.)
        expect(run("hello:w:/other").loads).toBe(0);
        expect(ask({ slot: run("hello:w:/other") })).toEqual({ why: "not-your-slot" });
        expect(ask({ slot: run("load") })).toEqual({ why: "not-your-slot" });
        expect(ask({ slot: run("load", "waited") })).toEqual({ why: "not-your-slot" });
        expect(ask({ slot: run("load", "hello:w", "load") })).toEqual({ why: "not-your-slot" });
        expect(ask({ slot: run("load", "hello:w:/other") })).toEqual({ why: "not-your-slot" });
        // (The reasons, in the order they are given: the keys view before anything, a bad path before the slot's state.)
        expect(ask({ keys: true, path: "//x", asking: true })).toEqual({ why: "keys-slot" });
        expect(ask({ path: "//x", asking: true, slot: run("load") })).toEqual({ why: "bad-path" });
    });
});
