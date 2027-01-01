// @vitest-environment node
// WHAT A PASSKEY UNLOCKED IS HELD UNDER A SECRET THAT IS GONE ONCE ANYBODY SIGNS OUT (gofractally/psibase#3451; held.ts,
// ../enter/epoch.ts).
//
// What a passkey unlocked is kept for ten minutes under a handle (held.ts), so that the pages of one sign-in do not
// each ask for the passkey. It was sealed under a key kept beside it in the same storage, and nothing but its ten
// minutes ended it: after a sign-out the handle still opened it, in the tab that had it, and an account's epoch (a
// number in a cookie, which anybody at the machine writes back) had no part in it.
//
// DOCUMENTS OF ONE HOST over the stand-ins of ../browser.testkit.ts: each with what it stores (a frame the browser
// keeps apart has storage of its own), with its modules loaded anew, and all of them over ONE cookie jar, which ends a
// cookie at its Max-Age and has a clock the test moves.
//
// NO LINE HERE CAN PRINT A HANDLE OR A SECRET'S VALUE: what is compared is a count, a name's form, or words.
import { bytesToHex } from "@noble/hashes/utils";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { type Doc, type Jar, type Stored, at, fakeJar, openDoc, rowsOf } from "../browser.testkit";

const CHAIN = new Uint8Array(32).fill(7);
const ACCOUNT = "alice";
/** The account's epoch, as the vault keeps it in the host's cookies (../enter/epoch.ts). */
const EPOCH = `__Host-VE-${ACCOUNT}`;

/** The modules a document of these tests uses. */
type Modules = {
    held: typeof import("./held");
    passkey: typeof import("./passkey");
    ops: typeof import("./ops");
    epoch: typeof import("../enter/epoch");
    keystore: typeof import("../keystore");
    transport: typeof import("../enter/transport");
    transit: typeof import("../transit");
};
type Place = Doc & Modules;

/** The cookies of the vault's host: one jar for every document of a test. */
let jar: Jar;
/** What the node keeps in transit for the vault's host (../transit.ts): one value a slot, taken once. */
let transit: Map<string, string>;

const open = (kind: "own" | "frame", options: { stored?: Stored; blind?: boolean } = {}): Promise<Place> =>
    openDoc(
        jar,
        kind,
        async (): Promise<Modules> => ({
            held: await import("./held"),
            passkey: await import("./passkey"),
            ops: await import("./ops"),
            epoch: await import("../enter/epoch"),
            keystore: await import("../keystore"),
            transport: await import("../enter/transport"),
            transit: await import("../transit"),
        }),
        options,
    );

beforeEach(() => {
    jar = fakeJar();
    transit = new Map();
    vi.stubGlobal("fetch", async (url: string, init?: RequestInit) => {
        if (url === "/common/chainid") return new Response(JSON.stringify(bytesToHex(CHAIN)));
        const slot = /^\/common\/transit\/([a-z]+)(\/take)?$/.exec(url);
        if (slot && !slot[2] && init?.method === "PUT") return transit.set(slot[1], String(init.body)), new Response(null, { status: 204 });
        if (slot?.[2] && init?.method === "POST" && transit.has(slot[1])) {
            const value = transit.get(slot[1])!;
            transit.delete(slot[1]);
            return new Response(value);
        }
        return new Response("", { status: 404 });
    });
});
afterEach(() => {
    vi.restoreAllMocks();
    vi.unstubAllGlobals();
});

/** A passkey is used in `place`: what it unlocked. */
const used = (place: Place, secret = 0x2a) =>
    at(place).passkey.unlockWith({ credentialId: new Uint8Array(16).fill(secret), secret: new Uint8Array(32).fill(secret), secretIs: "answer" });
/** What `place` holds, as its storage keeps it: the rows by their handle. */
const rows = (place: Place) => rowsOf(place.stored, "psibase-passkey", "held");
/** How many records `place` holds. (A count: no handle is printed by a failing test.) */
const records = (place: Place) => rows(place).size;
/** What a take under `handle` gives in `place`: "the entry", or "nothing". What it gave is wiped. */
const taken = async (place: Place, handle: string) => {
    const kept = await at(place).held.take(handle);
    kept?.wipe();
    return kept ? "the entry" : "nothing";
};
/** The hold secrets among the host's cookies now, by their cookies' names. */
const holds = () => jar.names().filter((name) => name.startsWith("__Host-VH-"));
/** How `run` ended: "answered", or what it was refused with (the code where it has one, and the words). */
const ending = (run: Promise<unknown>): Promise<string> =>
    run.then(
        () => "answered",
        (e: unknown) => {
            const code = (e as { code?: unknown }).code;
            const words = e instanceof Error ? e.message : String(e);
            return typeof code === "string" ? `${code}: ${words}` : words;
        },
    );
/** What the frame's ops answer for a handle under which nothing is held any more. */
const GONE = "gone: The passkey has to be used again.";
/** What a hold fails with where the browser did not keep its secret. */
const NOT_KEPT = "This browser did not keep what the vault has to remember.";

describe("a sign-out ends what a passkey unlocked before it, in every place, and the account's number has no part in it", () => {
    it("HELD, THEN THE ACCOUNT IS SIGNED OUT, THEN TAKEN: nothing, and the record is removed. AND WITH THE ACCOUNT'S EPOCH WRITTEN BACK TO ITS OLD NUMBER (anybody at the machine can): nothing still", async () => {
        const own = await open("own");
        const handle = await own.held.hold(await used(own));
        const number = own.epoch.presentEpoch(ACCOUNT);
        expect({ taken: await taken(own, handle), number: jar.value(EPOCH) }, "before the sign-out").toEqual({ taken: "the entry", number: String(number) });
        expect(at(own).epoch.raiseEpoch(ACCOUNT), "the sign-out's raise").toBe(true);
        const afterTheSignOut = { taken: await taken(own, handle), records: records(own) };
        jar.rewrite(EPOCH, String(number));
        expect({ afterTheSignOut, withTheNumberWrittenBack: await taken(own, handle) }).toEqual({ afterTheSignOut: { taken: "nothing", records: 0 }, withTheNumberWrittenBack: "nothing" });
    });

    it("WHAT IS CARRIED TO ANOTHER PLACE after a sign-out: nothing, and the record is removed", async () => {
        const own = await open("own");
        const handle = await own.held.hold(await used(own));
        expect((await own.held.carried(handle)) !== undefined, "before the sign-out it is carried").toBe(true);
        own.epoch.raiseEpoch(ACCOUNT);
        expect({ carried: (await own.held.carried(handle)) !== undefined, records: records(own) }).toEqual({ carried: false, records: 0 });
    });

    it("TWO PLACES, ONE JAR: held on the vault's own page, carried to a frame the browser keeps apart, and kept there. ANOTHER ACCOUNT is signed out, in a third place: nothing is taken in the frame, and nothing on the vault's own page", async () => {
        const own = await open("own");
        const apart = await open("frame");
        const third = await open("frame");
        const handle = await at(own).held.hold(await used(own));
        const bytes = (await own.held.carried(handle))!;
        await at(apart).held.keepCarried(handle, bytes);
        // (The frame keeps the SAME hold: no second secret is written for its copy.)
        expect({ own: await taken(own, handle), apart: await taken(apart, handle), secrets: holds().length }, "before the sign-out").toEqual({ own: "the entry", apart: "the entry", secrets: 1 });
        expect(at(third).epoch.raiseEpoch("bob")).toBe(true);
        expect({ own: await taken(own, handle), apart: await taken(apart, handle), records: [records(own), records(apart)], secrets: holds().length }).toEqual({
            own: "nothing",
            apart: "nothing",
            records: [0, 0],
            secrets: 0,
        });
    });

    it("WHAT IS CARRIED IS STILL SEALED: nothing of what the passkey unlocked is in the bytes that leave the place, and they are kept as they came", async () => {
        const own = await open("own");
        const handle = await own.held.hold(await used(own));
        const bytes = (await own.held.carried(handle))!;
        const text = new TextDecoder().decode(bytes);
        // (What is held is text with these words in it, and the root's 128 hex digits: held.ts.)
        expect({ root: text.includes("root"), chainId: text.includes("chainId"), credentialId: text.includes("credentialId"), hex: /[0-9a-f]{128}/.test(text) }).toEqual({
            root: false,
            chainId: false,
            credentialId: false,
            hex: false,
        });
    });

    it("THE SIGN-OUT LANDS WHILE A COPY IS ON ITS WAY (carried, then the sign-out, then the frame is handed it): the frame keeps nothing of it", async () => {
        const own = await open("own");
        const apart = await open("frame");
        const handle = await at(own).held.hold(await used(own));
        const bytes = (await own.held.carried(handle))!;
        own.epoch.raiseEpoch(ACCOUNT);
        const ended = await ending(at(apart).held.keepCarried(handle, bytes));
        expect({ ended, records: records(apart), taken: await taken(apart, handle) }).toEqual({ ended: "what the passkey unlocked is not held any more", records: 0, taken: "nothing" });
    });

    it("A BROWSER THAT DOES NOT TAKE THE SECRETS OUT: the raise answers that it did NOT do what a sign-out says, though the number went up; where it takes them out, it answers that it did", async () => {
        const own = await open("own");
        await own.held.hold(await used(own));
        const number = own.epoch.presentEpoch(ACCOUNT);
        jar.refuses = "removals";
        const refused = { answered: own.epoch.raiseEpoch(ACCOUNT), number: jar.value(EPOCH), secrets: holds().length };
        jar.refuses = "nothing";
        const kept = { answered: own.epoch.raiseEpoch(ACCOUNT), number: jar.value(EPOCH), secrets: holds().length };
        // (The first raise finds the even number the epoch was begun at and leaves one more; the second finds that
        // odd number and leaves two more: enter/epoch.ts `raiseEpoch`.)
        expect({ refused, kept }).toEqual({ refused: { answered: false, number: String(number + 1), secrets: 1 }, kept: { answered: true, number: String(number + 3), secrets: 0 } });
    });

    it("A RAISE TAKES OUT EVERY COOKIE NAMED AS A HOLD'S SECRET, WHATEVER IS WRITTEN IN IT OR AFTER THE NAME'S BEGINNING (somebody at the machine, with the browser's own tools): a hold's cookie written to a short value, and a cookie of that beginning with a short id, are each out after it; and in a browser that takes no cookie out the raise answers for each that it did NOT do what a sign-out says", async () => {
        const said: unknown[] = [];
        for (const cookie of ["a hold's, written to a short value", "one named with a short id"] as const) {
            jar = fakeJar();
            const own = await open("own");
            if (cookie === "one named with a short id") jar.rewrite("__Host-VH-short", "A".repeat(43));
            else {
                await own.held.hold(await used(own));
                for (const name of holds()) jar.rewrite(name, "short");
            }
            jar.refuses = "removals";
            const refused = { answered: own.epoch.raiseEpoch(ACCOUNT), left: holds().length };
            jar.refuses = "nothing";
            const takenOut = { answered: own.epoch.raiseEpoch(ACCOUNT), left: holds().length };
            said.push({ cookie, refused, takenOut });
        }
        expect(said).toEqual([
            { cookie: "a hold's, written to a short value", refused: { answered: false, left: 1 }, takenOut: { answered: true, left: 0 } },
            { cookie: "one named with a short id", refused: { answered: false, left: 1 }, takenOut: { answered: true, left: 0 } },
        ]);
    });
});

describe("each hold has a secret of its own among the host's cookies, written once, which lives as long as the hold", () => {
    it("TWO HOLDS: two cookies of two names and two values, neither named by a piece of its handle; and the FIRST is taken after the second was made, as the second is", async () => {
        const own = await open("own");
        const first = await own.held.hold(await used(own));
        const second = await own.held.hold(await used(own, 0x2b));
        const names = holds();
        expect({
            secrets: names.length,
            names: new Set(names).size,
            values: new Set(names.map((name) => jar.value(name))).size,
            form: names.every((name) => /^__Host-VH-[A-Za-z0-9_-]{11}$/.test(name) && /^[A-Za-z0-9_-]{43}$/.test(jar.value(name) ?? "")),
            // (The id is what follows the prefix: eleven characters that are found in neither handle.)
            namedFromAHandle: names.map((name) => name.slice("__Host-VH-".length)).some((id) => first.includes(id) || second.includes(id)),
            taken: [await taken(own, first), await taken(own, second)],
        }).toEqual({ secrets: 2, names: 2, values: 2, form: true, namedFromAHandle: false, taken: ["the entry", "the entry"] });
    });

    it("THE BROWSER DOES NOT KEEP THE SECRET (it keeps no write; it does not show this document the host's cookies; it refuses the write with an error): the hold fails in the vault's words, and NOTHING is put in the store", async () => {
        const said: unknown[] = [];
        for (const browser of ["keeps no write", "shows no cookie", "refuses with an error"] as const) {
            jar = fakeJar();
            const own = await open("own", { blind: browser === "shows no cookie" });
            const unlocked = await used(own);
            jar.refuses = browser === "keeps no write" ? "writes" : browser === "refuses with an error" ? "throws" : "nothing";
            said.push({ browser, ended: await ending(own.held.hold(unlocked)), records: records(own) });
        }
        expect(said).toEqual([
            { browser: "keeps no write", ended: NOT_KEPT, records: 0 },
            { browser: "shows no cookie", ended: NOT_KEPT, records: 0 },
            { browser: "refuses with an error", ended: NOT_KEPT, records: 0 },
        ]);
    });

    it("THE SECRET'S COOKIE WRITTEN TO ANOTHER VALUE (somebody at the machine, with the browser's own tools): nothing is taken, and the record is removed", async () => {
        const own = await open("own");
        const handle = await own.held.hold(await used(own));
        for (const name of holds()) jar.rewrite(name, "A".repeat(43));
        expect({ taken: await taken(own, handle), records: records(own) }).toEqual({ taken: "nothing", records: 0 });
    });

    it("ITS LIFE IS THE BROWSER'S TO END, eleven minutes after the hold, WHATEVER IS WRITTEN INTO THE RECORD: with the record's own time written an hour forward it is taken a moment before the eleven minutes are up, and not once they are", async () => {
        const own = await open("own");
        const handle = await own.held.hold(await used(own));
        (rows(own).get(handle) as { until: number }).until += 60 * 60 * 1000;
        jar.advance(11 * 60 * 1000 - 1);
        const before = await taken(own, handle);
        jar.advance(1);
        expect({ before, after: await taken(own, handle), records: records(own) }).toEqual({ before: "the entry", after: "nothing", records: 0 });
    });

    it("GIVEN UP IN ONE PLACE (the sign-in page lets go of its frame's copy after every log-in), THE COPY IN THE OTHER IS STILL TAKEN: a release removes the record where it is asked, and leaves the hold's secret", async () => {
        const own = await open("own");
        const apart = await open("frame");
        const handle = await at(own).held.hold(await used(own));
        await at(apart).held.keepCarried(handle, (await at(own).held.carried(handle))!);
        await at(apart).held.release(handle);
        expect({ apart: records(apart), secrets: holds().length, own: await taken(own, handle) }).toEqual({ apart: 0, secrets: 1, own: "the entry" });
    });

    it("NOT ENDED WHERE NOBODY SIGNED OUT: the account's kept key is taken away as one that was replaced (no sign-out, no raise), another passkey is used meanwhile, and what the first unlocked is taken again and again", async () => {
        const own = await open("own");
        const { handle } = await at(own).ops.holdAndDescribe(await used(own));
        await own.ops.passkeyOp({ op: "pk/adopt", handle, account: ACCOUNT, ownerSeq: "0", activeSeq: "0" });
        const number = jar.value(EPOCH);
        // (As the vault's own page does where it finds the account's key replaced on the network: enter/page.ts.)
        await own.keystore.forgetAccountKey(ACCOUNT);
        await own.held.hold(await used(own, 0x2b));
        expect({ number: jar.value(EPOCH), taken: [await taken(own, handle), await taken(own, handle)], described: await ending(own.ops.passkeyOp({ op: "pk/describe", handle })) }).toEqual({
            number,
            taken: ["the entry", "the entry"],
            described: "answered",
        });
    });
});

describe("the frame's passkey door after a sign-out: a handle from before it opens nothing, whatever is asked with it", () => {
    /** The passkey is used once in `place`, and what it unlocked is held there as the door holds it (`pk/get`): its handle. */
    const usedAt = async (place: Place) => (await at(place).ops.holdAndDescribe(await used(place))).handle;
    /** "Sign out" in the dock, as the frame under the dock's page does it before its worker is told (../frame.ts): the raise. */
    const dockSignOut = (told: Place) => at(told).epoch.raiseEpoch(ACCOUNT);

    it('"Sign out of this browser" told to the frame (`pk/forget-account`), THEN THE OWNER KEY IS ASKED TO SIGN with the handle (`pk/sign-owner`): the passkey has to be used again; asked once more, the same; and the record is removed', async () => {
        const frame = await open("frame");
        const handle = await usedAt(frame);
        const signs = () => ending(at(frame).ops.passkeyOp({ op: "pk/sign-owner", handle, account: ACCOUNT, ownerSeq: "0", digest: "11".repeat(32) }));
        expect(await signs(), "before the sign-out").toBe("answered");
        expect(await ending(frame.ops.passkeyOp({ op: "pk/forget-account", account: ACCOUNT }))).toBe("answered");
        expect({ signs: [await signs(), await signs()], records: records(frame) }).toEqual({ signs: [GONE, GONE], records: 0 });
    });

    it('"Sign out" in the dock, told to ANOTHER frame, THEN THE ACCOUNT IS SIGNED IN with the handle (`pk/adopt`): the passkey has to be used again, and the frame keeps no key of the account\'s', async () => {
        const frame = await open("frame");
        const handle = await usedAt(frame);
        expect(dockSignOut(await open("frame"))).toBe(true);
        const adopted = await ending(at(frame).ops.passkeyOp({ op: "pk/adopt", handle, account: ACCOUNT, ownerSeq: "0", activeSeq: "0" }));
        expect({ adopted, keeps: await frame.ops.passkeyOp({ op: "pk/keeps-account-key", account: ACCOUNT }) }).toEqual({ adopted: GONE, keeps: { kept: false } });
    });

    it('A BROWSER THAT DOES NOT TAKE THE SECRETS OUT: "Sign out of this browser" is NOT answered to be done. It fails in the one sentence the raise has, for what the passkey unlocked is still held there', async () => {
        const frame = await open("frame");
        const handle = await usedAt(frame);
        jar.refuses = "removals";
        const ended = await ending(at(frame).ops.passkeyOp({ op: "pk/forget-account", account: ACCOUNT }));
        jar.refuses = "nothing";
        expect({ ended, described: await ending(frame.ops.passkeyOp({ op: "pk/describe", handle })) }).toEqual({
            ended: `This browser did not keep what the vault has to remember about ${ACCOUNT}: copies of its keys under other pages still stand.`,
            described: "answered",
        });
    });

    it('"Sign out" in the dock, told to another frame, THEN WHAT NAMES NO ACCOUNT (`pk/describe`): the passkey has to be used again. Before the sign-out it was described', async () => {
        const frame = await open("frame");
        const handle = await usedAt(frame);
        const described = () => ending(at(frame).ops.passkeyOp({ op: "pk/describe", handle }));
        const before = await described();
        dockSignOut(await open("frame"));
        expect({ before, after: await described() }).toEqual({ before: "answered", after: GONE });
    });
});

describe("a log-in where the frame under the sign-in page is kept apart: what the passkey unlocked is carried to it under the same hold", () => {
    /**
     * THE ROUND, as far as what the passkey unlocked goes. The frame asks for it to be carried (`pk/hop-begin`: its
     * one-time request). The passkey is used ON THE VAULT'S OWN PAGE, which holds what it unlocked, seals what `carried`
     * gives to the frame's request and leaves the one-time key with the node (page.ts `leaveWith`). The frame is handed
     * the sealed text (`pk/hop-finish`). The handle, and how the frame's taking ended.
     */
    const round = async (own: Place, frame: Place) => {
        const { request } = (await at(frame).ops.passkeyOp({ op: "pk/hop-begin" })) as { request: string };
        const handle = await at(own).held.hold(await used(own));
        const sealed = await own.transport.sealFor(own.transport.decodeRequest(request)!, "passkey", handle, (await own.held.carried(handle))!);
        await own.transit.put("pk", sealed.key);
        return { handle, finished: await ending(at(frame).ops.passkeyOp({ op: "pk/hop-finish", handle, sealed: sealed.message })) };
    };
    const described = (frame: Place, handle: string) => ending(at(frame).ops.passkeyOp({ op: "pk/describe", handle }));

    it("THE FRAME READS THE HOST'S COOKIES: it keeps what it was handed and describes it; the sign-in page lets go of the frame's copy (`pk/release`), and the vault's own page still takes its own, under the one secret", async () => {
        const own = await open("own");
        const frame = await open("frame");
        const { handle, finished } = await round(own, frame);
        const said = { finished, described: await described(frame, handle) };
        await frame.ops.passkeyOp({ op: "pk/release", handle });
        expect({ ...said, frame: records(frame), own: await taken(own, handle), secrets: holds().length }).toEqual({ finished: "answered", described: "answered", frame: 0, own: "the entry", secrets: 1 });
    });

    it("THE FRAME IS NOT SHOWN THE HOST'S COOKIES (it can never read the hold's secret): it keeps nothing, and says of the handle that the passkey has to be used again. It asks for nothing by itself: the round ends with that sentence. The vault's own page still holds its own", async () => {
        const own = await open("own");
        const frame = await open("frame", { blind: true });
        const { handle, finished } = await round(own, frame);
        expect({ finished, frame: records(frame), described: await described(frame, handle), own: await taken(own, handle) }).toEqual({
            finished: "what the passkey unlocked is not held any more",
            frame: 0,
            described: GONE,
            own: "the entry",
        });
    });
});
