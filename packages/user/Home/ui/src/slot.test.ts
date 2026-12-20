import { describe, expect, it } from "vitest";

import { isRoute } from "./desk";
import { WORD_BYTES, askPage, asks, canonicalOf, goRuling, mayBeFolder, servedAs, withSlash, keysOpens, leftWords, pathAsRead, pathSaid, posts, slotAsked, slotHello, slotKeysReady, slotLoaded, slotMade, slotStill, slotUnanswered, slotWaited, wordOf, type Slot } from "./slot";

const OWN = "https://notes.net.example";
const OTHER = "https://supervisor.net.example";
const PATH = "/list?x=1#top";

/**
 * A run of what the dock sees of one frame, made with the word "w" at PATH. `load` (the dock's `ask` for the
 * frame's n-th load is "q<n>": "q2" at the second); `waited`; `hello:<word>` (at PATH), `hello:<word>:<path>`,
 * `hello` (no word); `other:<word>` (the same from another origin); `still:<ask>:<word>` (at PATH),
 * `still:<ask>:<word>:<path>`; `otherstill:…` (the same from another origin); `unanswered:<ask>` (that
 * question's wait ran out).
 */
const made = (keys?: string) => slotMade("w", PATH, keys);
const step = (slot: Slot, said: string): Slot => {
    const [what, word, path, more] = said.split(":");
    if (what === "load") return slotLoaded(slot, `q${slot.loads + 1}`);
    if (what === "waited") return slotWaited(slot);
    if (what === "ready") return slotKeysReady(slot, OWN, OWN, word);
    if (what === "unanswered") return slotUnanswered(slot, word);
    if (what === "still" || what === "otherstill") return slotStill(slot, what === "still" ? OWN : OTHER, OWN, word, path, more ?? PATH);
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
        const spaced = slotLoaded(slotMade("w", pathAsRead(OWN, "/a b/ü?q=c d#é f")), "q1");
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

    it("at a second load of a frame whose page had NOT greeted: the word is dead, the slot covered, nothing is asked and nothing lifts it", () => {
        for (const before of [["load"], ["load", "waited"], ["load", "hello:v"], ["load", "other:w"]]) {
            const gone = run(...before, "load");
            expect(gone.cover, before.join()).toBe("left");
            expect(gone.word, before.join()).toBeUndefined();
            expect(asks(gone), before.join()).toBeUndefined();
        }
        // (The document was replaced before it answered: its hello, and an answer to a question nobody asked, lift nothing.)
        expect(run("load", "load", "hello:w").cover).toBe("left");
        expect(run("load", "load", "still:q2:w").cover).toBe("left");
        expect(run("load", "load", "load", "still:q3:w").cover).toBe("left");
    });

    describe("a later load of a frame whose page HAD greeted: the dock asks whether it is still there", () => {
        const shown = run("load", "hello:w");
        const asked = run("load", "hello:w", "load");

        it("asks nothing at the load the dock started", () => {
            expect(asks(run())).toBeUndefined();
            expect(asks(run("load"))).toBeUndefined();
            expect(asks(shown)).toBeUndefined();
            expect(asks(run("hello:w", "load"))).toBeUndefined();
        });

        it("covers the slot AT that load with nothing said, keeps the word alive, and asks with the ask made for that load", () => {
            expect(asked.cover).toBe("wait");
            expect(asked.word).toBe("w");
            expect(asks(asked)).toBe("q2");
            // (The word of the load is not posted again, nor given to a document that asks for it.)
            expect(posts(asked)).toBeUndefined();
            expect(slotAsked(asked, OWN, OWN)).toBeUndefined();
            // (One that got its hello in before its own load, then is given a later load: asked as well.)
            expect(run("hello:w", "load", "load").cover).toBe("wait");
            expect(asks(run("hello:w", "load", "load"))).toBe("q2");
        });

        it("lifts the cover only for that ask with the living word, at the pathname and query the dock started; the fragment is not compared", () => {
            const back = step(asked, "still:q2:w");
            expect(back.cover).toBeUndefined();
            // (As it was before the load, but for the count of loads: the question is closed, the word lives.)
            expect(back).toEqual({ ...shown, loads: 2 });
            for (const path of ["/list?x=1", "/list?x=1#bottom", "/list?x=1#", "/list?x=1#a#b", `${OWN}/list?x=1#x`, "list?x=1#top", "/a/../list?x=1#top"]) expect(slotStill(asked, OWN, OWN, "q2", "w", path).cover, path).toBeUndefined();
        });

        it("REFUSES that ask and word with another pathname or query, or with no path: the word is dead and the slot covered for good", () => {
            for (const path of ["/list", "/list?x=2#top", "/list?x=1&y=2#top", "/list/?x=1#top", "/", "/other?x=1#top", "/List?x=1#top", "", `${OTHER}${PATH}`, `//supervisor.net.example${PATH}`]) {
                const refused = slotStill(asked, OWN, OWN, "q2", "w", path);
                expect(refused.cover, path).toBe("left");
                expect(refused.word, path).toBeUndefined();
                expect(asks(refused), path).toBeUndefined();
            }
            for (const path of [undefined, 7, null, [PATH]]) expect(slotStill(asked, OWN, OWN, "q2", "w", path).cover, String(path)).toBe("left");
            // (And after it the right answer lifts nothing.)
            expect(run("load", "hello:w", "load", "still:q2:w:/other", "still:q2:w").cover).toBe("left");
        });

        it("takes the pathname and query as the browser reads them at the app's origin, on both sides", () => {
            const spaced = slotLoaded(slotHello(slotLoaded(slotMade("w", pathAsRead(OWN, "/a b/ü?q=c d#é f")), "q1"), OWN, OWN, "w", "/a b/ü?q=c d#é f"), "q2");
            expect(spaced.cover).toBe("wait");
            for (const path of ["/a%20b/%C3%BC?q=c%20d#%C3%A9%20f", "/a b/ü?q=c d", "/a%20b/ü?q=c d#other"]) expect(slotStill(spaced, OWN, OWN, "q2", "w", path).cover, path).toBeUndefined();
            for (const path of ["/a%2520b/%C3%BC?q=c%20d", "/a b/u?q=c d", "/a b/ü?q=c%20e"]) expect(slotStill(spaced, OWN, OWN, "q2", "w", path).cover, path).toBe("left");
        });

        it("is not moved by an answer with another ask, no ask, another word or no word, nor by the right answer from another origin", () => {
            for (const said of ["still:q1:w", "still:q3:w", "still:w:w", "still::w", "still:q2:v", "still:q2:", "still:q2:q2", "otherstill:q2:w"]) expect(step(asked, said), said).toEqual(asked);
            for (const ask of [undefined, null, 2, ["q2"]]) expect(slotStill(asked, OWN, OWN, ask, "w", PATH), String(ask)).toEqual(asked);
            for (const word of [undefined, null, 7, ["w"]]) expect(slotStill(asked, OWN, OWN, "q2", word, PATH), String(word)).toEqual(asked);
            // (And the right answer after them is still taken.)
            expect(run("load", "hello:w", "load", "still:q1:w", "still:q2:v", "otherstill:q2:w", "still:q2:w").cover).toBeUndefined();
        });

        it("an answer to a question nobody asked is nothing: it shows no slot that waits for its hello, and changes none that is shown", () => {
            // (A page that was given the word and has not greeted cannot get past the hello's path check with a `still`.)
            for (const ask of [undefined, "q1", "q2", ""]) {
                expect(slotStill(run("load"), OWN, OWN, ask, "w", PATH), String(ask)).toEqual(run("load"));
                expect(slotStill(run("load", "waited"), OWN, OWN, ask, "w", PATH), String(ask)).toEqual(run("load", "waited"));
                expect(slotStill(shown, OWN, OWN, ask, "w", "/other"), String(ask)).toEqual(shown);
            }
            // (The answer said again when the question is closed: nothing, whatever path it says.)
            expect(run("load", "hello:w", "load", "still:q2:w", "still:q2:w:/other").cover).toBeUndefined();
        });

        it("a hello does not answer the question; the word with another path in it is refused as ever", () => {
            expect(run("load", "hello:w", "load", "hello:w")).toEqual(asked);
            expect(run("load", "hello:w", "load", "hello")).toEqual(asked);
            expect(run("load", "hello:w", "load", "hello:w", "still:q2:w").cover).toBeUndefined();
            expect(run("load", "hello:w", "load", "hello:w:/other").cover).toBe("left");
        });

        it("with no answer when the question's wait runs out: the word is dead, the cover says the page left, and nothing lifts it", () => {
            const gone = run("load", "hello:w", "load", "unanswered:q2");
            expect(gone.cover).toBe("left");
            expect(gone.word).toBeUndefined();
            expect(asks(gone)).toBeUndefined();
            expect(step(gone, "still:q2:w").cover).toBe("left");
            expect(step(gone, "hello:w").cover).toBe("left");
            expect(slotAsked(gone, OWN, OWN)).toBeUndefined();
            // (And a load after it asks nothing.)
            expect(asks(step(gone, "load"))).toBeUndefined();
            expect(step(gone, "load").cover).toBe("left");
        });

        it("the wait of a question that was answered, or that another took the place of, changes nothing", () => {
            expect(run("load", "hello:w", "load", "still:q2:w", "unanswered:q2").cover).toBeUndefined();
            expect(run("load", "hello:w", "load", "load", "unanswered:q2")).toEqual(run("load", "hello:w", "load", "load"));
            expect(run("load", "hello:w", "unanswered:q2")).toEqual(shown);
            // (Nor does the wait for the hello, counted from the first load, when it runs out while a question is open.)
            expect(run("load", "hello:w", "load", "waited")).toEqual(asked);
        });

        it("another load while the question is open: the old ask is dead and a new one is asked", () => {
            const again = run("load", "hello:w", "load", "load");
            expect(again.cover).toBe("wait");
            expect(asks(again)).toBe("q3");
            expect(step(again, "still:q2:w")).toEqual(again);
            expect(step(again, "still:q3:w").cover).toBeUndefined();
            expect(step(again, "unanswered:q3").cover).toBe("left");
        });

        it("asks again at each later load of a page that answered", () => {
            const twice = run("load", "hello:w", "load", "still:q2:w", "load");
            expect(twice.cover).toBe("wait");
            expect(asks(twice)).toBe("q3");
            expect(step(twice, "still:q2:w")).toEqual(twice);
            expect(step(twice, "still:q3:w:/list?x=1#elsewhere").cover).toBeUndefined();
        });

        it("KNOWN LIMIT, BY NAME: a SECOND document of the app's own origin that was handed the word and answers with it IS uncovered (the answer proves the origin and an honest page's path, never the document)", () => {
            // The page that greeted put its word where its next document reads it (storage, the address) and loaded
            // that document in the frame. The dock is told of a load, and asks. The second document answers from the
            // same window, at the same origin, with the ask it was posted, the word it was handed, and the path the
            // dock started (which it says, wherever it is). To the rule that is the answer of the page that greeted:
            const second = slotStill(asked, OWN, OWN, "q2", "w", PATH);
            expect(second.cover).toBeUndefined();
            expect(second).toEqual(step(asked, "still:q2:w"));
            // WHAT IT COULD NOT DO: answer from another origin, or without the word of the load.
            expect(slotStill(asked, OTHER, OWN, "q2", "w", PATH).cover).toBe("wait");
            expect(slotStill(asked, OWN, OWN, "q2", "q2", PATH).cover).toBe("wait");
        });
    });

    describe("Account & keys: the load's word AND the keys-open word", () => {
        const opened = slotLoaded(made("k"), "q1");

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
            expect(keysOpens(greeted, slotLoaded(greeted, "q2"))).toBeUndefined();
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

        it("a second load of that frame BEFORE both words are back kills both, and asks nothing", () => {
            for (const before of [[], ["hello:w"], ["ready:k"], ["hello:w", "ready:w"], ["waited"], ["hello:w", "waited"]]) {
                const gone = step(before.reduce(step, opened), "load");
                expect(gone.cover, before.join()).toBe("left");
                expect(asks(gone), before.join()).toBeUndefined();
                expect(posts(gone), before.join()).toBeUndefined();
                expect(step(step(step(gone, "hello:w"), "ready:k"), "still:q2:w").cover, before.join()).toBe("left");
            }
        });

        it("once it is shown, a later load asks it as any slot; its hello and keys-ready said again do not answer", () => {
            const both = step(step(opened, "hello:w"), "ready:k");
            const asked = step(both, "load");
            expect(asked.cover).toBe("wait");
            expect(asks(asked)).toBe("q2");
            expect(step(step(asked, "hello:w"), "ready:k")).toEqual(asked);
            expect(step(asked, "still:q2:w")).toEqual({ ...both, loads: 2 });
            expect(step(asked, "unanswered:q2").cover).toBe("left");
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
    const up = slotLoaded(slotMade("w", pathAsRead(OWN, APPROVE)), "q1");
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
        expect(askPage(slotLoaded(up, "q2"))).toBe("gone");
        expect(askPage(hello(slotLoaded(up, "q2"), "w"))).toBe("gone");
    });

    it("at a later load of a page that was shown: not shown while the dock's question is open, shown again for its answer, gone without one", () => {
        const asked = slotLoaded(hello(up, "w"), "q2");
        expect(askPage(asked)).toBe("wait");
        expect(askPage(hello(asked, "w"))).toBe("wait");
        expect(askPage(slotStill(asked, OWN, OWN, "q1", "w", APPROVE))).toBe("wait");
        expect(askPage(slotStill(asked, OTHER, OWN, "q2", "w", APPROVE))).toBe("wait");
        expect(askPage(slotStill(asked, OWN, OWN, "q2", "w", APPROVE))).toBe("shown");
        expect(askPage(slotStill(asked, OWN, OWN, "q2", "w", "/approve.html?request=7&user=alice#details"))).toBe("shown");
        expect(askPage(slotStill(asked, OWN, OWN, "q2", "w", "/approve.html?request=8&user=alice"))).toBe("gone");
        expect(askPage(slotUnanswered(asked, "q2"))).toBe("gone");
        expect(askPage(hello(slotUnanswered(asked, "q2"), "w"))).toBe("gone");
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
        expect(ask({ slot: run("load", "load") })).toEqual({ why: "not-your-slot" });
        expect(ask({ slot: run("load", "hello:w:/other") })).toEqual({ why: "not-your-slot" });
        // (While the dock's question to it is open: busy, as a moment later it is shown again, or dead.)
        expect(ask({ slot: run("load", "hello:w", "load") })).toEqual({ why: "busy" });
        expect(ask({ slot: run("load", "hello:w", "load", "still:q2:w") })).toEqual({ go: "/next?x=1#y" });
        expect(ask({ slot: run("load", "hello:w", "load", "unanswered:q2") })).toEqual({ why: "not-your-slot" });
        // (The reasons, in the order they are given: the keys view before anything, a bad path before the slot's state.)
        expect(ask({ keys: true, path: "//x", asking: true })).toEqual({ why: "keys-slot" });
        expect(ask({ path: "//x", asking: true, slot: run("load") })).toEqual({ why: "bad-path" });
    });
});
