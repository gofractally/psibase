import { describe, expect, it } from "vitest";

import { isRoute } from "./desk";
import { PROOF_WAIT_MS, WORD_BYTES, askPage, asksProof, canonicalOf, goRuling, inDoubt, mayBeFolder, servedAs, withSlash, keysOpens, leftWords, pathAsRead, pathSaid, posts, slotAsked, slotHeld, slotHello, slotKeysReady, slotLoaded, slotMade, slotProved, slotUnproved, slotWaited, wordOf, type Slot } from "./slot";

const OWN = "https://notes.net.example";
const OTHER = "https://supervisor.net.example";
const PATH = "/list?x=1#top";

/**
 * A run of what the dock sees of one frame, made with the word "w" at PATH. `load` (the frame's n-th load: were it
 * to put the slot in doubt, the dock's challenge is "c<n>"); `waited`; `hello:<word>` (at PATH), `hello:<word>:<path>`,
 * `hello` (no word); `other:<word>` (the same from another origin); `ready:<word>`; `proof:<word>:<challenge>` (the
 * answer to a challenge, from the app's origin) and `otherproof:<word>:<challenge>` (from another); `unproved:<challenge>`
 * (the wait for the answer to that challenge ran out).
 */
const made = (keys?: string) => slotMade("w", PATH, keys);
const step = (slot: Slot, said: string): Slot => {
    const [what, word, path] = said.split(":");
    if (what === "load") return slotLoaded(slot, `c${slot.loads + 1}`);
    if (what === "waited") return slotWaited(slot);
    if (what === "ready") return slotKeysReady(slot, OWN, OWN, word);
    if (what === "proof" || what === "otherproof") return slotProved(slot, what === "proof" ? OWN : OTHER, OWN, word, path);
    if (what === "unproved") return slotUnproved(slot, word);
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
        const spaced = slotLoaded(slotMade("w", pathAsRead(OWN, "/a b/ü?q=c d#é f")), "c1");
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

    it("covers the slot after a later load that nobody answers for, kills the word, and nothing lifts it", () => {
        const gone = run("load", "hello:w", "load", "unproved:c2");
        expect(gone.cover).toBe("left");
        expect(gone.word).toBeUndefined();
        expect(run("load", "hello:w", "load", "unproved:c2", "hello:w").cover).toBe("left");
        expect(run("load", "hello:w", "load", "unproved:c2", "hello").cover).toBe("left");
        expect(run("load", "hello:w", "load", "unproved:c2", "waited").cover).toBe("left");
        expect(run("load", "hello:w", "load", "unproved:c2", "load", "hello:w").cover).toBe("left");
        // (Before the hello: the document was replaced before it answered. Dead AT the load, with nothing asked.)
        expect(run("load", "load").cover).toBe("left");
        expect(run("load", "load", "hello:w").cover).toBe("left");
        // (And one that got its hello in before its own load, then moved: covered when nobody answers.)
        expect(run("hello:w", "load", "load", "unproved:c2").cover).toBe("left");
    });

    describe("a load after the first: the slot in doubt", () => {
        const shown = run("load", "hello:w");
        /** The frame's second load: the dock's challenge is "c2". */
        const doubted = step(shown, "load");
        const proved = step(doubted, "proof:w:c2");
        const unanswered = step(doubted, "unproved:c2");

        it("puts a slot that is shown in doubt at a later load: not dead, not covered (the frame stays drawn), the load counted", () => {
            expect(inDoubt(made())).toBe(false);
            expect(inDoubt(run("load"))).toBe(false);
            expect(inDoubt(shown)).toBe(false);
            expect(inDoubt(doubted)).toBe(true);
            expect(doubted.cover).toBeUndefined();
            expect(doubted.word).toBe("w");
            expect(doubted.loads).toBe(2);
            // (A page that greeted before its frame's first load: that load is the first, and no doubt; the next is.)
            expect(inDoubt(run("hello:w", "load"))).toBe(false);
            expect(inDoubt(run("hello:w", "load", "load"))).toBe(true);
        });

        it("asks once, with the challenge of the load that opened the doubt, and at no other time", () => {
            expect(asksProof(shown, doubted)).toBe("c2");
            // (The first load is answered with the word, not asked anything.)
            expect(asksProof(made(), run("load"))).toBeUndefined();
            // (Nothing the frame says, and no answer, is a reason to ask.)
            expect(asksProof(doubted, step(doubted, "hello:w"))).toBeUndefined();
            expect(asksProof(doubted, proved)).toBeUndefined();
            expect(asksProof(doubted, doubted)).toBeUndefined();
            // (A slot that is dead at its later load is asked nothing.)
            expect(asksProof(run("load"), run("load", "load"))).toBeUndefined();
            // (After the answer, the NEXT later load is a doubt of its own, with its own challenge.)
            const next = step(proved, "load");
            expect(asksProof(proved, next)).toBe("c3");
            expect(next.loads).toBe(3);
            expect(inDoubt(next)).toBe(true);
        });

        it("a later load of a slot already in doubt asks nothing again: dead at once", () => {
            const again = step(doubted, "load");
            expect(asksProof(doubted, again)).toBeUndefined();
            expect(again.cover).toBe("left");
            expect(again.word).toBeUndefined();
            expect(inDoubt(again)).toBe(false);
            expect(again.loads).toBe(3);
            // (And the answer to the first challenge, come late, lifts nothing.)
            expect(step(again, "proof:w:c2").cover).toBe("left");
        });

        it("only a slot that is shown can be in doubt: before the hello, when the page did not come up, and when it is dead, a later load kills at once", () => {
            for (const slot of [run("load", "load"), run("load", "waited", "load"), run("load", "hello:v", "load"), run("load", "hello:w:/other", "load")]) {
                expect(inDoubt(slot)).toBe(false);
                expect(slot.cover).toBe("left");
                expect(slot.word).toBeUndefined();
            }
        });

        it("the word with the challenge, from the app's origin, makes the slot as it was before the doubt, with the load counted", () => {
            expect(proved).toEqual({ ...shown, loads: 2 });
            expect(inDoubt(proved)).toBe(false);
            expect(proved.cover).toBeUndefined();
            expect(proved.greeted).toBe(true);
            expect(proved.word).toBe("w");
        });

        it("in doubt nothing the frame says is taken: a hello changes nothing, not even one that would be refused", () => {
            expect(step(doubted, "hello:w")).toEqual(doubted);
            expect(step(doubted, "hello:v")).toEqual(doubted);
            expect(step(doubted, "hello")).toEqual(doubted);
            // (The word with another path kills a slot that is not in doubt. In doubt it is not heard: only the answer is.)
            expect(step(shown, "hello:w:/other").cover).toBe("left");
            expect(step(doubted, "hello:w:/other")).toEqual(doubted);
            expect(step(doubted, "ready:w")).toEqual(doubted);
            expect(step(doubted, "waited")).toEqual(doubted);
        });

        it("no answer: when the wait runs out the word is dead and the slot covered `left`, and nothing lifts it", () => {
            expect(unanswered.cover).toBe("left");
            expect(unanswered.word).toBeUndefined();
            expect(unanswered.greeted).toBe(false);
            expect(inDoubt(unanswered)).toBe(false);
            expect(unanswered.loads).toBe(2);
            expect(step(unanswered, "proof:w:c2").cover).toBe("left");
            expect(step(unanswered, "hello:w").cover).toBe("left");
            expect(leftWords("Notes").said).toBe("Notes's page left for another page.");
        });

        it("only the wait of the open doubt ends it: one that runs out after the answer, or is of an earlier doubt, changes nothing", () => {
            expect(step(proved, "unproved:c2")).toEqual(proved);
            expect(step(shown, "unproved:c2")).toEqual(shown);
            const later = step(proved, "load");
            expect(step(later, "unproved:c2")).toEqual(later);
            expect(step(later, "unproved:c3").cover).toBe("left");
        });

        it("the wait for the one answer is short: never above half a second", () => {
            expect(PROOF_WAIT_MS).toBeGreaterThan(0);
            expect(PROOF_WAIT_MS).toBeLessThanOrEqual(500);
        });

        it("an answer with another challenge, from another origin, or when no doubt is open (a second one) lifts nothing and ends nothing", () => {
            expect(step(doubted, "proof:w:c3")).toEqual(doubted);
            expect(step(doubted, "proof:v:c3")).toEqual(doubted);
            expect(step(doubted, "proof:w:")).toEqual(doubted);
            for (const challenge of [undefined, null, 2, ["c2"], "C2", "c2 "]) expect(slotProved(doubted, OWN, OWN, "w", challenge), String(challenge)).toEqual(doubted);
            // (Another origin: both right, or the challenge right and the word wrong. Not heard either way.)
            expect(step(doubted, "otherproof:w:c2")).toEqual(doubted);
            expect(step(doubted, "otherproof:v:c2")).toEqual(doubted);
            // (A second answer, the same or with another word: no doubt is open, and none is made.)
            expect(step(proved, "proof:w:c2")).toEqual(proved);
            expect(step(proved, "proof:v:c2")).toEqual(proved);
            // (An answer to a slot that was never asked.)
            expect(step(shown, "proof:w:c2")).toEqual(shown);
            expect(step(shown, "proof:v:c2")).toEqual(shown);
            expect(slotProved(shown, OWN, OWN, "v", undefined)).toEqual(shown);
        });

        it("the right challenge with another word, or none, kills at once, and the right answer after it lifts nothing", () => {
            for (const word of ["v", "", "W", "w ", undefined, null, 7, ["w"]]) {
                const killed = slotProved(doubted, OWN, OWN, word, "c2");
                expect(killed.cover, String(word)).toBe("left");
                expect(killed.word, String(word)).toBeUndefined();
                expect(inDoubt(killed), String(word)).toBe(false);
            }
            expect(step(step(doubted, "proof:v:c2"), "proof:w:c2").cover).toBe("left");
        });

        it("a slot whose word is gone, or whose page never said hello, is never in doubt, and one with no word is never answered for, whatever else it holds", () => {
            // (No run of the rule makes these: a slot handed in with no word, or uncovered with no hello, must still be closed.)
            const wordless: Slot = { ...shown, word: undefined };
            const ungreeted: Slot = { ...shown, greeted: false };
            for (const slot of [wordless, ungreeted]) {
                const loaded = slotLoaded(slot, "c2");
                expect(inDoubt(loaded)).toBe(false);
                expect(loaded.cover).toBe("left");
                expect(loaded.word).toBeUndefined();
            }
            for (const word of [undefined, "", "w"]) expect(slotProved({ ...doubted, word: undefined }, OWN, OWN, word, "c2").cover, String(word)).toBe("left");
        });

        it("THE WORD STAYS CLOSED: in doubt and after it, however it ended, nothing is posted and a page that asks is given nothing", () => {
            const after = { doubted, proved, unanswered, killed: step(doubted, "proof:v:c2"), again: step(doubted, "load"), next: step(proved, "load"), nextProved: step(step(proved, "load"), "proof:w:c3") };
            for (const [name, slot] of Object.entries(after)) {
                expect(posts(slot), name).toBeUndefined();
                expect(slotAsked(slot, OWN, OWN), name).toBeUndefined();
                expect(slotAsked(slot, OTHER, OWN), name).toBeUndefined();
            }
            // (The slots here that still hold the word are the ones the test is about: the word is there, and not given.)
            expect([doubted.word, proved.word, after.next.word, after.nextProved.word]).toEqual(["w", "w", "w", "w"]);
        });

        it("what the frame says in doubt is kept up to 64 things: with fewer than that kept, one more leaves the slot as it is", () => {
            // FAULT CAUGHT: the bound is lower than 64 (a page that says a few things as it steps back is covered).
            for (const kept of [0, 1, 63]) expect(slotHeld(doubted, kept), String(kept)).toBe(doubted);
        });

        it("the 65th thing said in one doubt ends it: dead, covered `left`, and neither the right answer nor a page that asks gets anything after", () => {
            // FAULT CAUGHT: no bound (the dock keeps whatever a document in the frame says, for the length of the wait),
            // or one above 64; or the doubt is lifted, not ended.
            for (const kept of [64, 65, 1000]) {
                const over = slotHeld(doubted, kept);
                expect(over.cover, String(kept)).toBe("left");
                expect(over.word, String(kept)).toBeUndefined();
                expect(over.greeted, String(kept)).toBe(false);
                expect(inDoubt(over), String(kept)).toBe(false);
                expect(over.loads, String(kept)).toBe(2);
            }
            const over = slotHeld(doubted, 64);
            expect(step(over, "proof:w:c2").cover).toBe("left");
            expect(posts(over)).toBeUndefined();
            expect(slotAsked(over, OWN, OWN)).toBeUndefined();
        });

        it("how much was kept ends no slot that is not in doubt: one that is shown, answered for, not yet greeted, or dead already", () => {
            // FAULT CAUGHT: the bound is ruled on for any slot (a page that is shown is covered for what was kept before).
            for (const slot of [shown, proved, made(), run("load"), unanswered]) expect(slotHeld(slot, 1000)).toBe(slot);
        });
    });

    describe("Account & keys: the load's word AND the keys-open word", () => {
        const opened = slotLoaded(made("k"), "c1");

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
            expect(keysOpens(greeted, slotLoaded(greeted, "c2"))).toBeUndefined();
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

        it("a later load of that frame puts it in doubt when it is shown, and kills both words when nobody answers", () => {
            const both = step(step(opened, "hello:w"), "ready:k");
            const doubted = step(both, "load");
            expect(inDoubt(doubted)).toBe(true);
            expect(asksProof(both, doubted)).toBe("c2");
            expect(step(doubted, "proof:w:c2")).toEqual({ ...both, loads: 2 });
            // (The `keys-open` word is not the load's word: it answers no challenge.)
            expect(step(doubted, "proof:k:c2").cover).toBe("left");
            const gone = step(doubted, "unproved:c2");
            expect(gone.cover).toBe("left");
            expect(step(step(gone, "hello:w"), "ready:k").cover).toBe("left");
            expect(posts(gone)).toBeUndefined();
            expect(keysOpens(doubted, step(doubted, "proof:w:c2"))).toBeUndefined();
            // (Not shown yet, with either word still out: dead at the load.)
            expect(step(step(slotLoaded(opened, "c2"), "ready:k"), "hello:w").cover).toBe("left");
            expect(slotLoaded(step(opened, "hello:w"), "c2").cover).toBe("left");
            expect(slotLoaded(step(opened, "ready:k"), "c2").cover).toBe("left");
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
    const up = slotLoaded(slotMade("w", pathAsRead(OWN, APPROVE)), "c1");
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

    it("is gone for the word with another path or none, and at a load of its own before its hello, and nothing brings it back", () => {
        for (const path of ["/approve.html", "/approve.html?request=8&user=alice", "/", null, 7]) expect(askPage(hello(up, "w", path)), String(path)).toBe("gone");
        expect(askPage(hello(hello(up, "w", "/"), "w"))).toBe("gone");
        expect(askPage(slotLoaded(up, "c2"))).toBe("gone");
        expect(askPage(hello(slotLoaded(up, "c2"), "w"))).toBe("gone");
    });

    it("at a later load of a page that was shown it waits again (no press) until the word comes back with the challenge; with no answer, or another word, it is gone", () => {
        const doubted = slotLoaded(hello(up, "w"), "c2");
        expect(askPage(doubted)).toBe("wait");
        expect(askPage(hello(doubted, "w"))).toBe("wait");
        expect(askPage(slotProved(doubted, OWN, OWN, "w", "c3"))).toBe("wait");
        expect(askPage(slotProved(doubted, OTHER, OWN, "w", "c2"))).toBe("wait");
        expect(askPage(slotProved(doubted, OWN, OWN, "w", "c2"))).toBe("shown");
        expect(askPage(slotUnproved(doubted, "c2"))).toBe("gone");
        expect(askPage(slotProved(doubted, OWN, OWN, "v", "c2"))).toBe("gone");
        expect(askPage(hello(slotUnproved(doubted, "c2"), "w"))).toBe("gone");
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
        expect(ask({ slot: run("load", "hello:w", "load", "unproved:c2") })).toEqual({ why: "not-your-slot" });
        expect(ask({ slot: run("load", "hello:w:/other") })).toEqual({ why: "not-your-slot" });
        // (IN DOUBT the page is not known to be its slot's: refused until the word has come back with the challenge.)
        expect(ask({ slot: run("load", "hello:w", "load") })).toEqual({ why: "not-your-slot" });
        expect(ask({ slot: run("load", "hello:w", "load", "proof:w:c2") })).toEqual({ go: "/next?x=1#y" });
        // (The reasons, in the order they are given: the keys view before anything, a bad path before the slot's state.)
        expect(ask({ keys: true, path: "//x", asking: true })).toEqual({ why: "keys-slot" });
        expect(ask({ path: "//x", asking: true, slot: run("load") })).toEqual({ why: "bad-path" });
    });
});
