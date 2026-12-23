// The same grant, given again with no question (again.ts; gofractally/psibase#3208): the rule the vault's own page
// decides by, the sign-in page's note that its own record has the app entered as the account, and WHEN the node is
// asked for that note: last, and only where it decides.
import { afterEach, describe, expect, it, vi } from "vitest";

import { type Asked, givenAgain, markOf, noteDecides, noteEntered, takeEntered } from "./again";
import { toB64Url } from "./transport";

const MARK = "AAECAwQFBgcICQoLDA0ODw";
const OTHER_MARK = "Dw4NDAsKCQgHBgUEAwIBAA";
/** Everything the page knows by itself, as it is where a grant is given again: the copy whole, the record at the epoch that stands, a mark in the address. */
const all: Asked = { withoutPasskey: true, given: { epoch: 4 }, epoch: 4, mark: MARK };
/** Each way one of them does not hold, by what it is. */
const NOT: [string, Asked][] = [
    ["the passkey was needed in this visit: the account's vault, its unlock or its signing key was not here", { ...all, withoutPasskey: false }],
    ["the vault has no record that the app was given the account", { ...all, given: undefined }],
    ["no record, and no epoch that can be read", { ...all, given: undefined, epoch: undefined }],
    ["the record says no epoch (it was written before the epoch was kept in it)", { ...all, given: {} }],
    ["the record's epoch is said and is nothing", { ...all, given: { epoch: undefined } }],
    ["the record's epoch is behind the one that stands: the account was signed out of this browser since", { ...all, given: { epoch: 3 } }],
    ["the record's epoch is ahead of what can be read", { ...all, given: { epoch: 5 } }],
    ["the account's epoch cannot be read here, whatever the record says", { ...all, epoch: undefined }],
    ["neither says an epoch", { ...all, given: { epoch: undefined }, epoch: undefined }],
    ["what the record says for its epoch is not a number, though it reads the same", { ...all, given: { epoch: "4" } }],
    ["what the record says for its epoch is null", { ...all, given: { epoch: null } }],
    ["this visit's address carries no mark: a round a person pressed for, or any address somebody else wrote", { ...all, mark: undefined }],
    ["what the address carries where a mark goes is not one (too short)", { ...all, mark: MARK.slice(1) }],
    ["what the address carries where a mark goes is not one (too long)", { ...all, mark: `${MARK}A` }],
    ["what the address carries where a mark goes is not one (another letter)", { ...all, mark: `${MARK.slice(1)}.` }],
    ["what the address carries where a mark goes is empty", { ...all, mark: "" }],
];

describe("whether the sign-in page's note can change what the vault's own page does (`noteDecides`)", () => {
    it("it can where the page's own copy needed no passkey, its record says the app was given the account at the epoch that stands, and this visit's address carries a mark", () => {
        expect(noteDecides(all)).toBe(true);
        expect(noteDecides({ ...all, given: { epoch: 1 }, epoch: 1, mark: OTHER_MARK })).toBe(true);
    });
    for (const [what, known] of NOT) it(`NOT where ${what}`, () => expect(noteDecides(known)).toBe(false));
    it("a mark is 22 characters of A-Z a-z 0-9 - _ (16 bytes), and nothing else is one", () => {
        expect(markOf(MARK)).toBe(MARK);
        expect(markOf("abcdefghijklmnopqrst-_")).toBe("abcdefghijklmnopqrst-_");
        for (const not of [null, undefined, "", 22, MARK.slice(1), `${MARK}A`, `${MARK.slice(1)}+`, `${MARK.slice(1)}/`, `${MARK.slice(1)}=`, ` ${MARK.slice(1)}`]) expect(markOf(not), String(not)).toBeUndefined();
    });
});

describe("whether the vault's own page gives an app's pages their keys again with no question (`givenAgain`): the note is asked for LAST, and only where it decides", () => {
    /** The note's taker, in the place of `takeEntered`: what it was asked, and what it says. */
    const taker = (says: boolean) => {
        const asked: string[] = [];
        return {
            asked,
            take: async (app: string, account: string, mark: string) => {
                asked.push(`${app} ${account} ${mark}`);
                return says;
            },
        };
    };
    it("where all the rest holds the note is asked for, once, for this app, this account and the mark this visit's address carries; and the grant is given again where the note says so", async () => {
        const note = taker(true);
        expect(await givenAgain(all, "tokens", "alice4", note.take)).toBe(true);
        expect(note.asked).toEqual([`tokens alice4 ${MARK}`]);
    });
    it("where all the rest holds and the note does not say so (none was left, it is another visit's, or it is too old), the grant is NOT given again", async () => {
        const note = taker(false);
        expect(await givenAgain(all, "tokens", "alice4", note.take)).toBe(false);
        expect(note.asked).toEqual([`tokens alice4 ${MARK}`]);
    });
    for (const [what, known] of NOT)
        it(`the note is NOT ASKED FOR, and the grant is not given again, where ${what}`, async () => {
            // (The note would say yes: what is held is that it is not asked.)
            const note = taker(true);
            expect(await givenAgain(known, "tokens", "alice4", note.take)).toBe(false);
            expect(note.asked).toEqual([]);
        });
});

describe("the sign-in page's note that its record has an app entered as an account", () => {
    afterEach(() => {
        vi.unstubAllGlobals();
        vi.restoreAllMocks();
    });
    const NOW = 1_800_000_000_000;
    /** The node, for this host: what was put under each slot, taken once. */
    const node = () => {
        const kept = new Map<string, string>();
        const asked: string[] = [];
        vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
            asked.push(`${init.method} ${url}`);
            const slot = /^\/common\/transit\/([a-z]+)(\/take)?$/.exec(url);
            if (!slot) return new Response("", { status: 404 });
            if (init.method === "PUT") return kept.set(slot[1], String(init.body)), new Response(null, { status: 204 });
            const value = kept.get(slot[1]);
            kept.delete(slot[1]);
            return value === undefined ? new Response("", { status: 404 }) : new Response(value, { status: 200 });
        });
        return { kept, asked };
    };
    const at = (ms: number) => vi.spyOn(Date, "now").mockReturnValue(ms);
    const said = (value: string) => JSON.parse(new TextDecoder().decode(Uint8Array.from(atob(value.replace(/-/g, "+").replace(/_/g, "/")), (c) => c.charCodeAt(0))));

    it("is left under its own slot, not the one a press is noted under, and says the app, the account, when, and its mark, which is what the one who left it is answered", async () => {
        const { kept, asked } = node();
        at(NOW);
        const mark = await noteEntered("tokens", "alice4");
        expect(asked).toEqual(["PUT /common/transit/entered"]);
        expect([...kept.keys()]).toEqual(["entered"]);
        expect(markOf(mark)).toBe(mark);
        expect(said(kept.get("entered")!)).toEqual({ v: 1, app: "tokens", account: "alice4", at: NOW, mark });
    });
    it("each note has a mark of its own, of the browser's making: 16 bytes, never the same twice", async () => {
        node();
        const made = vi.spyOn(crypto, "getRandomValues");
        const marks = new Set<string>();
        for (let i = 0; i < 8; ++i) marks.add(await noteEntered("tokens", "alice4"));
        expect(marks.size).toBe(8);
        expect(made.mock.calls.map(([into]) => (into as Uint8Array).length)).toEqual(Array(8).fill(16));
    });
    it("stands for that app, that account and the visit whose address carries its mark, for two minutes, and is gone once taken", async () => {
        const { asked } = node();
        at(NOW);
        const mark = await noteEntered("tokens", "alice4");
        at(NOW + 120_000);
        expect(await takeEntered("tokens", "alice4", mark)).toBe(true);
        expect(await takeEntered("tokens", "alice4", mark)).toBe(false);
        expect(asked).toEqual(["PUT /common/transit/entered", "POST /common/transit/entered/take", "POST /common/transit/entered/take"]);
    });
    it("does not stand for another app, for another account, or once it is older than two minutes; and is gone all the same", async () => {
        const { kept } = node();
        for (const [app, account, later] of [
            ["wallet", "alice4", 0],
            ["tokens", "bob5", 0],
            ["tokens", "alice4", 120_001],
        ] as const) {
            at(NOW);
            const mark = await noteEntered("tokens", "alice4");
            at(NOW + later);
            expect(await takeEntered(app, account, mark), `${app} ${account} ${later}`).toBe(false);
            expect(kept.size, `${app} ${account} ${later}`).toBe(0);
        }
    });
    it("is ANOTHER VISIT'S where the mark is not its own: an address that carries another mark is given nothing by it, and it is gone all the same", async () => {
        const { kept } = node();
        at(NOW);
        const mark = await noteEntered("tokens", "alice4");
        expect(mark).not.toBe(OTHER_MARK);
        expect(await takeEntered("tokens", "alice4", OTHER_MARK)).toBe(false);
        expect(kept.size).toBe(0);
    });
    it("a note that holds no mark (as one was left before notes had them) is no visit's: nothing is given by it", async () => {
        const { kept } = node();
        at(NOW);
        kept.set("entered", toB64Url(new TextEncoder().encode(JSON.stringify({ v: 1, app: "tokens", account: "alice4", at: NOW }))));
        expect(await takeEntered("tokens", "alice4", MARK)).toBe(false);
        kept.set("entered", toB64Url(new TextEncoder().encode(JSON.stringify({ v: 1, app: "tokens", account: "alice4", at: NOW, mark: 7 }))));
        expect(await takeEntered("tokens", "alice4", MARK)).toBe(false);
    });
    it("WITHOUT A MARK NOTHING IS ASKED OF THE NODE, and the note stays where it is: for the visit that carries its mark", async () => {
        const { kept, asked } = node();
        at(NOW);
        const mark = await noteEntered("tokens", "alice4");
        for (const none of ["", mark.slice(1), `${mark}A`, undefined as unknown as string]) expect(await takeEntered("tokens", "alice4", none), String(none)).toBe(false);
        expect(asked).toEqual(["PUT /common/transit/entered"]);
        expect(kept.size).toBe(1);
        expect(await takeEntered("tokens", "alice4", mark)).toBe(true);
    });
    it("a note of a press is not this note: what is under the slot of the chosen account says nothing here", async () => {
        const { kept } = node();
        at(NOW);
        kept.set("chosen", toB64Url(new TextEncoder().encode(JSON.stringify({ v: 1, app: "tokens", account: "alice4", at: NOW, mark: MARK }))));
        expect(await takeEntered("tokens", "alice4", MARK)).toBe(false);
        expect([...kept.keys()]).toEqual(["chosen"]);
    });
    it("is not left for what is no app's name or no account's name: nothing is asked of the node", async () => {
        const { asked } = node();
        await expect(noteEntered("4you", "alice4")).rejects.toThrow("not an app and an account");
        await expect(noteEntered("tokens", "alice-")).rejects.toThrow("not an app and an account");
        await expect(noteEntered("", "alice4")).rejects.toThrow("not an app and an account");
        expect(asked).toEqual([]);
    });
    it("is not left where the node did not keep it: the one who asked is told, and is answered no mark", async () => {
        vi.stubGlobal("fetch", async () => new Response("no", { status: 403 }));
        await expect(noteEntered("tokens", "alice4")).rejects.toThrow(/403/);
    });

    describe("and what the node is asked on the vault's own page (`givenAgain`, with the note taken as the page takes it)", () => {
        it("where all the rest holds and the address carries the note's mark: ONE question, answered with the note; the grant is given again, and the note is gone", async () => {
            const { kept, asked } = node();
            at(NOW);
            const mark = await noteEntered("tokens", "alice4");
            at(NOW + 2_000);
            expect(await givenAgain({ ...all, mark }, "tokens", "alice4")).toBe(true);
            expect(asked).toEqual(["PUT /common/transit/entered", "POST /common/transit/entered/take"]);
            expect(kept.size).toBe(0);
        });
        for (const [what, known] of NOT)
            it(`NO question at all, though a note waits, where ${what}`, async () => {
                const { kept, asked } = node();
                at(NOW);
                const mark = await noteEntered("tokens", "alice4");
                // (Where the address's mark is the thing that fails, it is the failing one that is carried; else the note's own.)
                const carried = known.mark === MARK ? mark : known.mark;
                expect(await givenAgain({ ...known, mark: carried }, "tokens", "alice4")).toBe(false);
                expect(asked).toEqual(["PUT /common/transit/entered"]);
                expect(kept.size).toBe(1);
            });
        it("a note that was NOT taken in its own round (the rest did not hold then) gives nothing to a later visit that carries no mark, or another: a round a person pressed for asks its question as ever", async () => {
            const { kept, asked } = node();
            at(NOW);
            const mark = await noteEntered("tokens", "alice4");
            // Its own round: the record's epoch was behind. Nothing asked, the note stays.
            expect(await givenAgain({ ...all, given: { epoch: 3 }, mark }, "tokens", "alice4")).toBe(false);
            // A moment later the rest holds (the grant was made again), in a round that carries no mark.
            at(NOW + 30_000);
            expect(await givenAgain({ ...all, mark: undefined }, "tokens", "alice4")).toBe(false);
            expect(asked).toEqual(["PUT /common/transit/entered"]);
            expect(kept.size).toBe(1);
            // And one whose address carries a mark somebody made up: asked, not given, and the note is gone.
            expect(await givenAgain({ ...all, mark: OTHER_MARK }, "tokens", "alice4")).toBe(false);
            expect(kept.size).toBe(0);
        });
    });
});
