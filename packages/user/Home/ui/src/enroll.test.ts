// A NEW ACCOUNT FOR A VISITOR, BEGUN BY THE HOST'S SIGN-UP APP (enroll.ts): `enroll`, `enrollment`, and a visitor's
// `submit-signed`.
//
// WHAT IS HELD HERE, each by what an app's frame could otherwise do:
//   - WHO MAY ASK: only the one app the host names, only in front, only while nobody is signed in; and "the host could
//     not be asked" is never "the host names none".
//   - NOTHING A FRAME HANDS IN IS UNBOUNDED: the name, the request, the place to come back to, the signed bytes.
//   - THE ROUND: what the tab keeps (no key; the app's value byte for byte; no fragment), what the supervisor's frame
//     is told, where the tab is taken, and that a place's fragment is in no address and no message.
//   - WHAT BECAME OF IT: the frame's answer, handed on; "cancelled" once; a failed read is never "made" or "none".
//   - A VISITOR'S SIGNED TRANSACTION: the conditions under which it is sent, in their order; and a signed-in frame's
//     goes to the desk of that road as it did.
//
// WHAT IS PLAYED: the supervisor's frame (what it is asked, in order, and what it answers), the tab's stores, the
// port of a frame's message, and the hand that sends the signed bytes (the real one, proved-send.ts `forwardProof`,
// in the cases that say so: the supervisor's frame is played under it there). WHAT IS REAL: the desk, its table of
// sentences, the address (key-round.ts `enrollAddress`), the keeping of the fragment (kept-fragment.ts), the reader
// of the signed bytes and the desk of the signed-in road (proved-send.ts), and the supervisor's own rule for a
// round's word (Supervisor ui enroll-note.ts `isWord`). THE CHAIN'S RULE FOR A NAME'S NUMBER IS PLAYED where the desk
// is handed it (it refuses one name here, and no other), so that the desk's own rule for a name is what refuses the
// rest; the rule the page hands the desk (arrive.ts `mayBeAccount` with the tree's codec) is asked beside it about
// the names that are taken.
//
// NOT HELD HERE: the page's own lines that hand the desk its facts (main.ts: who is signed in, which frame is in
// front, the one frame of the supervisor's host). The page cannot be loaded in a test.
import { describe, expect, it, vi } from "vitest";

import { methodToNumber } from "../../../../../external/psio/js/src/compress-name";
import { accountNumber } from "../../../../shared-ui/lib/account-codec";
import { packSignedTransaction, packTransaction } from "../../../CommonApi/common/packages/common-lib/src/transaction-bytes";
import { isWord } from "../../../Supervisor/ui/src/enroll-note";
import { mayBeAccount } from "./arrive";
import { ROUND_KEY, SAID, enrollDesk } from "./enroll";
import { FRAGMENT_KEY, type Keeper, placeForRound, takeFragment } from "./kept-fragment";
import { NOT_SENT, NO_CONFIRMATION, forwardProof, proofDesk } from "./proved-send";

const SUPERVISOR = "https://supervisor.example";
const NOW = 1_800_000_000_000;
/** A name the rule for a name takes and the chain's rule for its number does not, as this test plays that rule. */
const NO_ACCOUNT = "nochain";
const REQUEST = Uint8Array.from({ length: 32 }, (_, i) => i + 1);
const OWNER = Uint8Array.of(1, 2, 3);
const ACTIVE = Uint8Array.of(4, 5, 6);
const ASKS = { name: "alice", request: REQUEST, resume: "/join.html?i=1" };
const ENROLL = { dock: 1, type: "enroll", ...ASKS };
const ENROLLMENT = { dock: 1, type: "enrollment" };
/** The place the tab comes back to for `ASKS`, as the dock's address has it. */
const PLACE = "/@shop/join.html?i=1";

/** A store of the tab, played. */
const tab = (): Keeper & { held: Map<string, string> } => {
    const held = new Map<string, string>();
    return { held, getItem: (key) => held.get(key) ?? null, setItem: (key, value) => void held.set(key, value), removeItem: (key) => void held.delete(key) };
};
/** One that takes nothing and says nothing. */
const deaf = (): Keeper => ({ getItem: () => null, setItem: () => undefined, removeItem: () => undefined });

/** ONE SIGNED TRANSACTION: an action for each service named, each with `size` bytes of arguments. */
const signed = (services: string[] = ["shop"], size = 1) =>
    packSignedTransaction(
        packTransaction({
            tapos: { expiration: 50n, refBlockIndex: 1, flags: 0, claimBudget: 100 },
            actions: services.map((service) => ({ sender: accountNumber("shop"), service: accountNumber(service), method: methodToNumber("join"), rawData: new Uint8Array(size) })),
            claims: [{ verifier: new Uint8Array(32), rawData: Uint8Array.of(1) }],
        }),
        [new Uint8Array(64)],
    ).slice();
const submitOf = (bytes: unknown = signed()) => ({ dock: 1, type: "submit-signed", signed: bytes });

type Result = { status: number; applied?: boolean; error?: string };

/** THE DESK, with the dock's facts as the test sets them; what was asked of the supervisor's frame, where the tab was taken, and what was handed over to be sent. `send`: the hand that sends, where a case brings the real one; played otherwise. */
const dock = (given: { keeper?: Keeper; who?: string | null; front?: boolean; signUp?: unknown; begin?: unknown; became?: unknown; sent?: Result; waits?: string[]; fails?: boolean; send?: typeof forwardProof } = {}) => {
    const facts = { who: null as string | null | undefined, front: true, signUp: { asked: true, app: "shop" } as unknown, begin: { ok: true } as unknown, became: { is: "made", owner: OWNER, active: ACTIVE } as unknown, sent: { status: 200, applied: true } as Result, waits: [] as string[], fails: false, ...given };
    const keeper = given.keeper ?? tab();
    const fragments = tab();
    const asked: Record<string, unknown>[] = [];
    const releases: (() => void)[] = [];
    const went: string[] = [];
    const sends: { args: unknown[]; alive: (at: "send" | "answer") => boolean; signal: AbortSignal }[] = [];
    const held: AbortSignal[] = [];
    let frames = 0;
    let rounds = 0;
    const answerTo = (type: unknown) => (type === "dock/sign-up-app" ? facts.signUp : type === "dock/enroll-begin" ? facts.begin : facts.became);
    const frame = {
        ask: (message: object): Promise<unknown> => {
            const said = message as Record<string, unknown>;
            asked.push(said);
            if (facts.fails) return Promise.reject(new Error("no frame"));
            // (A question of a type the test holds back is answered when the test lets it go, with what the frame would say THEN.)
            return facts.waits.includes(String(said.type)) ? new Promise((done) => releases.push(() => done(answerTo(said.type)))) : Promise.resolve(answerTo(said.type));
        },
    };
    const sendings: ((result: Result) => void)[] = [];
    const desk = enrollDesk({
        who: () => facts.who,
        tab: keeper,
        mayBeAccount: (name) => name !== NO_ACCOUNT,
        origin: SUPERVISOR,
        frame: () => (frames++, frame),
        // (Each round's bytes are its own: ab.., then ac.., and so on.)
        random: (bytes) => new Uint8Array(bytes).fill(0xab + rounds++),
        place: (there) => placeForRound(fragments, there, NOW),
        go: (address) => void went.push(address),
        send: (...args) => {
            sends.push({ args, alive: args[2], signal: args[3] });
            if (given.send) return given.send(...args);
            return facts.waits.includes("send") ? new Promise((done) => sendings.push(done)) : Promise.resolve(facts.sent);
        },
        hold: (signal) => void held.push(signal),
    });
    /** A frame's message with one port: whether the desk took it, and what was answered on the port by the time the port was closed. */
    const says = (data: unknown, app = "shop", ports = 1): Promise<{ took: boolean; said: unknown[] }> =>
        new Promise((done) => {
            const said: unknown[] = [];
            const port = { postMessage: (message: unknown) => void said.push(message), close: () => done({ took: true, said }) };
            const took = desk.receive({ data, ports: Array.from({ length: ports }, () => port) } as unknown as MessageEvent, app, () => facts.front);
            if (!took) done({ took, said });
        });
    /** The record the tab keeps, as it is written there; undefined: none. */
    const record = (): Record<string, unknown> | undefined => {
        const text = keeper.getItem(ROUND_KEY);
        return text === null ? undefined : (JSON.parse(text) as Record<string, unknown>);
    };
    /** The oldest question the test held back is answered now. */
    const release = () => releases.shift()?.();
    return { facts, desk, keeper, fragments, asked, went, sends, sendings, held, says, record, release, frames: () => frames, types: () => asked.map((message) => message.type) };
};
/** The turns a desk needs to come to its next wait. */
const settle = async () => {
    for (let i = 0; i < 20; ++i) await Promise.resolve();
};
const WORD = "ab".repeat(16);
const refusal = (why: keyof typeof SAID.refused, words: string) => ({ ok: false, why, words });
const unsent = (why: keyof typeof SAID.refused, error: string) => ({ status: 0, applied: false, why, error });
/** A desk whose tab holds a round of `shop` for `alice`, begun through the desk itself. */
const begun = async (given: Parameters<typeof dock>[0] = {}) => {
    const d = dock(given);
    await d.says(ENROLL);
    d.desk.shown();
    d.asked.length = 0;
    return d;
};

describe("WHO MAY ASK: the one app the host names, in front, while nobody is signed in", () => {
    it("ONLY THE APP THE HOST NAMES: another app's `enroll` is refused, nothing is kept, the frame is told of no round and the tab stays", async () => {
        const d = dock();
        const { said } = await d.says(ENROLL, "market");
        expect([said, d.record(), d.types(), d.went]).toEqual([[refusal("not-sign-up-app", "Only this network's sign-up app can make a new account here.")], undefined, ["dock/sign-up-app"], []]);
    });

    it("THE HOST NAMES NONE: said as that", async () => {
        const d = dock({ signUp: { asked: true, app: null } });
        expect((await d.says(ENROLL)).said).toEqual([refusal("no-sign-up-app", "No sign-up app is set up here.")]);
    });

    it.each([
        // (The frame's own word that the host was not asked: the desk cannot tell whether another asking mends it. No advice.)
        ["the frame says the host was not asked", { signUp: { asked: false } }, "That could not be checked just now."],
        ["the frame says it was asked, and no app or none", { signUp: { asked: true } }, "That could not be checked just now. Try again."],
        ["the frame's word for the app is no name", { signUp: { asked: true, app: 7 } }, "That could not be checked just now. Try again."],
        ["the frame's word that it asked is not its plain word", { signUp: { asked: "true", app: "shop" } }, "That could not be checked just now. Try again."],
        ["the frame answers nothing that is an answer", { signUp: "shop" }, "That could not be checked just now. Try again."],
        ["the frame cannot be asked", { fails: true }, "That could not be checked just now. Try again."],
    ])("COULD NOT BE ASKED IS NEVER \"NAMES NONE\" (%s): refused as not read, in the sentence of its row, and nothing begins", async (_what, given, words) => {
        const d = dock(given);
        const { said } = await d.says(ENROLL);
        expect([said, d.record(), d.went]).toEqual([[refusal("not-read", words)], undefined, []]);
    });

    it("A FRAME THAT IS NOT IN FRONT is refused BEFORE the supervisor's frame is asked for: a visitor's dock makes no such frame for it", async () => {
        const d = dock({ front: false });
        const { said } = await d.says(ENROLL);
        expect([said, d.frames(), d.asked]).toEqual([[refusal("not-in-front", "This app is not the one in front.")], 0, []]);
    });

    it("SOMEBODY IS SIGNED IN: `enroll` is refused with their name, and the supervisor's frame is not asked", async () => {
        const d = dock({ who: "bob" });
        const { said } = await d.says(ENROLL);
        expect([said, d.frames()]).toEqual([[refusal("signed-in", "You are signed in as bob. Sign out to make a new account.")], 0]);
    });

    it("THE NETWORK HAS NOT SAID WHO IS SIGNED IN: refused as not read, and the supervisor's frame is not asked", async () => {
        const d = dock({ who: undefined });
        const { said } = await d.says(ENROLL);
        expect([said, d.frames()]).toEqual([[refusal("not-read", "That could not be checked just now. Try again.")], 0]);
    });

    it.each([
        ["the app left the front", (facts: ReturnType<typeof dock>["facts"]) => void (facts.front = false), refusal("not-in-front", "This app is not the one in front.")],
        ["somebody signed in", (facts: ReturnType<typeof dock>["facts"]) => void (facts.who = "bob"), refusal("signed-in", "You are signed in as bob. Sign out to make a new account.")],
    ])("WHILE THE FRAME'S WORD ON THE APP WAS WAITED FOR, %s: refused by how things stand when it comes, and the frame is told of no round", async (_what, change, refused) => {
        const d = dock({ waits: ["dock/sign-up-app"] });
        const answered = d.says(ENROLL);
        await settle();
        change(d.facts);
        d.release();
        expect([(await answered).said, d.types(), d.record(), d.went]).toEqual([[refused], ["dock/sign-up-app"], undefined, []]);
    });

});

describe("`enroll`: NOTHING A FRAME HANDS IN IS UNBOUNDED, and each is looked at in its turn", () => {
    it.each([
        ["what is no text", 7, "That is not an account name."],
        ["a capital letter", "Alice", "Alice is not an account name."],
        ["a hyphen at its end", "alice-", "alice- is not an account name."],
        ["a hyphen at its beginning", "-alice", "-alice is not an account name."],
        ["25 characters", "a".repeat(25), `${"a".repeat(25)} is not an account name.`],
        ["a text of no characters, which is not said back", "", "That is not an account name."],
        ["what the chain's rule for a name's number does not take", NO_ACCOUNT, `${NO_ACCOUNT} is not an account name.`],
        ["a text too long to be a name, which is not said back", "a".repeat(200), "That is not an account name."],
        ["a text with a line break in it, which is not said back", "ali\nce", "That is not an account name."],
    ])("THE NAME: %s is refused, and nothing begins", async (_what, name, words) => {
        const d = dock();
        const { said } = await d.says({ ...ENROLL, name });
        expect([said, d.record(), d.types(), d.went]).toEqual([[refusal("bad-name", words)], undefined, ["dock/sign-up-app"], []]);
    });

    it.each([
        ["a digit at its beginning", "4alice"],
        ["digits alone", "1234"],
        ["24 characters", "a".repeat(24)],
    ])("THE NAME IS AN ACCOUNT'S, NOT AN APP'S: %s is taken (by the rule the page hands the desk for its number too), and the round begins for that name", async (_what, name) => {
        const d = dock();
        const { said } = await d.says({ ...ENROLL, name });
        expect([said, mayBeAccount(name, accountNumber), d.record()?.name, d.asked[1], d.went.map((address) => new URL(address).searchParams.get("account"))]).toEqual([
            [],
            true,
            name,
            { type: "dock/enroll-begin", word: WORD, name, path: PLACE, app: "shop" },
            [name],
        ]);
    });

    it.each([
        ["15 bytes", new Uint8Array(15)],
        ["129 bytes", new Uint8Array(129)],
        ["a list of numbers", Array.from(REQUEST)],
        ["bytes written as text", "ab".repeat(32)],
        ["nothing", undefined],
    ])("THE REQUEST: %s is refused, and nothing begins", async (_what, request) => {
        const d = dock();
        const { said } = await d.says({ ...ENROLL, request });
        expect([said, d.record(), d.went]).toEqual([[refusal("bad-request", "The request value is 16 to 128 bytes.")], undefined, []]);
    });

    it.each([
        ["16 bytes", new Uint8Array(16).fill(9)],
        ["128 bytes", new Uint8Array(128).fill(9)],
    ])("THE REQUEST: %s is taken", async (_what, request) => {
        const d = dock();
        const { said } = await d.says({ ...ENROLL, request });
        expect([said, d.went.length]).toEqual([[], 1]);
    });

    it.each([
        ["513 characters", `/${"p".repeat(512)}`],
        ["a path that does not begin at the root", "join.html"],
        ["a path that names another host", "//elsewhere.example/join.html"],
        ["a path with a backslash", "/\\elsewhere.example"],
        ["what is no text", null],
    ])("THE PLACE TO COME BACK TO: %s is refused, and nothing begins", async (_what, resume) => {
        const d = dock();
        const { said } = await d.says({ ...ENROLL, resume });
        expect([said, d.record(), d.went]).toEqual([[refusal("bad-resume", "That is not a path of this app.")], undefined, []]);
    });

    it("THE PLACE TO COME BACK TO: 512 characters are taken", async () => {
        const d = dock();
        const { said } = await d.says({ ...ENROLL, resume: `/${"p".repeat(511)}` });
        expect([said, d.went.length]).toEqual([[], 1]);
    });

    it("IN THEIR TURN: who may ask, then the name, then the request, then the place; each is refused while what comes before it stands", async () => {
        const all = { dock: 1, type: "enroll", name: "Alice", request: new Uint8Array(1), resume: "join" };
        const whys = async (given: Parameters<typeof dock>[0], data: object, app = "shop") => ((await dock(given).says(data, app)).said[0] as { why: string }).why;
        expect([
            await whys({ who: "bob", front: false }, all, "market"),
            await whys({ front: false }, all, "market"),
            await whys({}, all, "market"),
            await whys({}, all),
            await whys({}, { ...all, name: "alice" }),
            await whys({}, { ...all, name: "alice", request: REQUEST }),
        ]).toEqual(["signed-in", "not-in-front", "not-sign-up-app", "bad-name", "bad-request", "bad-resume"]);
    });
});

describe("`enroll`: THE ROUND BEGINS", () => {
    it("THE TAB KEEPS THE REQUEST, THE SUPERVISOR'S FRAME IS TOLD OF THE ROUND, AND THE TAB IS TAKEN TO THE NETWORK'S SIGN-IN PAGE; the app is answered nothing", async () => {
        const d = dock();
        const { took, said } = await d.says(ENROLL);
        const address = new URL(d.went[0]);
        expect([took, said, d.record(), d.asked, d.went.length, address.origin + address.pathname, Object.fromEntries(address.searchParams)]).toEqual([
            true,
            [],
            { app: "shop", name: "alice", request: "0102030405060708090a0b0c0d0e0f101112131415161718191a1b1c1d1e1f20", resume: "/join.html?i=1", word: WORD },
            [{ type: "dock/sign-up-app" }, { type: "dock/enroll-begin", word: WORD, name: "alice", path: PLACE, app: "shop" }],
            1,
            `${SUPERVISOR}/sign-in.html`,
            { app: "home", path: PLACE, enroll: WORD, account: "alice" },
        ]);
    });

    it("THE FRAME IS TOLD WHICH APP ASKS, each time the one whose frame asked: the host's sign-up app begins a round, and when the host names another app and that one begins the next, the frame is told that one", async () => {
        const d = dock({ signUp: { asked: true, app: "market" } });
        await d.says(ENROLL, "market");
        d.desk.shown();
        d.facts.signUp = { asked: true, app: "shop" };
        await d.says(ENROLL, "shop");
        expect(d.asked.filter((message) => message.type === "dock/enroll-begin").map((message) => message.app)).toEqual(["market", "shop"]);
    });

    it("THE ROUND'S WORD is one the supervisor's frame takes: sixteen random bytes, by that frame's own rule for a word", async () => {
        const d = dock();
        await d.says(ENROLL);
        expect([isWord(d.asked[1].word), d.asked[1].word]).toEqual([true, WORD]);
    });

    it("A PLACE WITH A FRAGMENT: the sign-in page's address, the frame's message and the tab's record of the round hold none of it; the tab keeps it under the place to come back to, and gives it back there once", async () => {
        const d = dock();
        await d.says({ ...ENROLL, resume: "/join.html?i=1#invite=SECRET" });
        const inAddress = d.went[0].includes("SECRET") || d.went[0].includes("#") || d.went[0].includes("%23");
        const inMessage = JSON.stringify(d.asked).includes("SECRET");
        const inRecord = JSON.stringify(d.record()).includes("SECRET");
        const kept = JSON.parse(d.fragments.getItem(FRAGMENT_KEY) ?? "null") as { place?: string; fragment?: string } | null;
        expect([inAddress, inMessage, inRecord, d.asked[1].path, kept?.place, kept?.fragment]).toEqual([false, false, false, PLACE, PLACE, "#invite=SECRET"]);
        expect([takeFragment(d.fragments, PLACE, NOW + 1), takeFragment(d.fragments, PLACE, NOW + 2)]).toEqual(["#invite=SECRET", ""]);
    });

    it.each([
        // (Its plain word that its note was not left: nothing was saved there, and nothing was asked of the network.)
        ["it says the note was not left", { begin: { ok: false } }, "This browser could not save what a new account needs. No passkey was made."],
        ["it answers nothing that is an answer", { begin: undefined }, "That could not be checked just now. Try again."],
        ["its word is not its plain word", { begin: { ok: "true" } }, "That could not be checked just now. Try again."],
    ])("THE FRAME DID NOT TAKE THE ROUND (%s): refused as not read, in the sentence of its row, the tab's record is gone, the tab stays, and a new `enroll` is taken", async (_what, given, words) => {
        const d = dock(given);
        const { said } = await d.says(ENROLL);
        const after = [d.record(), d.went.length];
        d.facts.begin = { ok: true };
        const next = await d.says(ENROLL);
        expect([said, after, next.said, d.went.length]).toEqual([[refusal("not-read", words)], [undefined, 0], [], 1]);
    });

    it("A TAB THAT KEEPS NOTHING: refused as not read, as not saved, BEFORE the frame is told of a round, and the tab stays", async () => {
        const d = dock({ keeper: deaf() });
        const { said } = await d.says(ENROLL);
        expect([said, d.types(), d.went]).toEqual([[refusal("not-read", "This browser could not save what a new account needs. No passkey was made.")], ["dock/sign-up-app"], []]);
    });

    it("ONE ROUND AT A TIME: a second `enroll` while the first has not left is refused as busy, and the record is the first's", async () => {
        const d = dock({ waits: ["dock/enroll-begin"] });
        const first = d.says(ENROLL);
        await settle();
        const second = await d.says({ ...ENROLL, name: "carol" });
        d.release();
        await first;
        expect([second.said, d.record()?.name, d.went.length]).toEqual([[refusal("busy", "A new account is already being set up in this tab.")], "alice", 1]);
    });

    it("THE PAGE IS SHOWN AGAIN AS IT WAS WHILE IT WAS LEAVING: until the dock is told, a new `enroll` is refused as busy; after it, one is taken", async () => {
        const d = dock();
        await d.says(ENROLL);
        const before = await d.says({ ...ENROLL, name: "carol" });
        d.desk.shown();
        const after = await d.says({ ...ENROLL, name: "carol" });
        expect([before.said, after.said, d.record()?.name, d.went.length]).toEqual([[refusal("busy", "A new account is already being set up in this tab.")], [], "carol", 2]);
    });

    it.each([
        ["the app left the front", (facts: ReturnType<typeof dock>["facts"]) => void (facts.front = false), "not-in-front"],
        ["somebody signed in", (facts: ReturnType<typeof dock>["facts"]) => void (facts.who = "bob"), "signed-in"],
    ])("WHILE THE FRAME WAS TOLD OF THE ROUND, %s: refused, the tab's record is gone and the tab stays", async (_what, change, why) => {
        const d = dock({ waits: ["dock/enroll-begin"] });
        const answered = d.says(ENROLL);
        await settle();
        change(d.facts);
        d.release();
        expect([((await answered).said[0] as { why: string }).why, d.record(), d.went]).toEqual([why, undefined, []]);
    });
});

describe("`enrollment`: WHAT BECAME OF THE ROUND, asked of the supervisor's frame each time", () => {
    it("NO ROUND IN THIS TAB: none, and the frame is not asked what became of one", async () => {
        const d = dock();
        const { said } = await d.says(ENROLLMENT);
        expect([said, d.types()]).toEqual([[{ state: "none" }], ["dock/sign-up-app"]]);
    });

    it("A ROUND ANOTHER APP BEGAN HERE (the host named that one then): none to this one, the frame is not asked, and the record stays", async () => {
        const d = await begun();
        // (The tab's record is of a round `market` began, which the host named then; now it names `shop`.)
        const round = { ...d.record(), app: "market" };
        d.keeper.setItem(ROUND_KEY, JSON.stringify(round));
        const { said } = await d.says(ENROLLMENT);
        expect([said, d.types(), d.record()]).toEqual([[{ state: "none" }], ["dock/sign-up-app"], round]);
    });

    it.each(["made", "active"])("A VAULT WAS MADE (`%s`): the name, the app's own value byte for byte, and the two public keys AS THE BYTES THE FRAME GAVE; asked twice, said twice, and the record stays", async (is) => {
        const d = await begun({ became: { is, owner: OWNER, active: ACTIVE } });
        const [first, second] = [await d.says(ENROLLMENT), await d.says(ENROLLMENT)];
        const answer = first.said[0] as { owner: unknown; active: unknown };
        expect([first.said, second.said, answer.owner === OWNER, answer.active === ACTIVE, d.asked[1], d.record()?.word]).toEqual([
            [{ state: is, name: "alice", request: REQUEST, owner: OWNER, active: ACTIVE }],
            [{ state: is, name: "alice", request: REQUEST, owner: OWNER, active: ACTIVE }],
            true,
            true,
            { type: "dock/enrollment", word: WORD, name: "alice" },
            WORD,
        ]);
    });

    it.each([
        ["its first 128 byte values", Uint8Array.from({ length: 128 }, (_, i) => i)],
        ["its last 128 byte values", Uint8Array.from({ length: 128 }, (_, i) => 128 + i)],
    ])("THE APP'S OWN VALUE COMES BACK BYTE FOR BYTE (%s), and the tab keeps it as text with no key beside it", async (_what, request) => {
        const d = dock();
        await d.says({ ...ENROLL, request });
        d.desk.shown();
        const { said } = await d.says(ENROLLMENT);
        const answer = said[0] as { request: Uint8Array };
        expect([answer.request instanceof Uint8Array, Array.from(answer.request), Object.keys(d.record() ?? {}).sort(), typeof d.record()?.request]).toEqual([true, Array.from(request), ["app", "name", "request", "resume", "word"], "string"]);
    });

    it.each([
        ["taken", "alice is already taken. Choose another name."],
        ["held", "This browser already has a vault for alice."],
        ["not-read", "alice could not be checked with the network. No passkey was made. Try again."],
        ["no-secret", "This device made a passkey, but it can't produce the secret this network derives your keys from."],
        ["not-made", "Setting up a passkey for alice was not completed."],
        ["kept-apart", "alice was not set up in this browser. Try another browser or another device."],
    ])("NO VAULT WAS MADE (`%s`): said ONCE, with that cause by its name and in its sentence, the name and the app's own value; the record goes with it, and the next asking is answered none with the frame not asked", async (cause, words) => {
        const d = await begun({ became: { is: "cancelled", cause } });
        const first = await d.says(ENROLLMENT);
        const kept = d.record();
        const second = await d.says(ENROLLMENT);
        expect([first.said, kept, second.said, d.types()]).toEqual([[{ state: "cancelled", name: "alice", request: REQUEST, cause, words }], undefined, [{ state: "none" }], ["dock/sign-up-app", "dock/enrollment", "dock/sign-up-app"]]);
    });

    it("A FRAME'S WORD THAT THERE IS NO SUCH ROUND: none, and the record goes", async () => {
        const d = await begun({ became: { is: "none" } });
        const { said } = await d.says(ENROLLMENT);
        expect([said, d.record()]).toEqual([[{ state: "none" }], undefined]);
    });

    it.each([
        ["the frame says it could not read", { is: "not-read" }],
        ["the frame answers nothing that is an answer", undefined],
        ["made, with no keys", { is: "made" }],
        ["made, with the keys as text", { is: "made", owner: "010203", active: "040506" }],
        ["made, with one key", { is: "made", owner: OWNER }],
        ["cancelled, for a cause that is none of the frame's", { is: "cancelled", cause: "other" }],
        ["a state this dock does not know", { is: "sent", owner: OWNER, active: ACTIVE }],
    ])("A FAILED READ IS NEVER \"made\" AND NEVER \"none\" (%s): refused as not read, with no advice, and the record stays", async (_what, became) => {
        const d = await begun({ became });
        const { said } = await d.says(ENROLLMENT);
        expect([said, d.record()?.word]).toEqual([[refusal("not-read", "That could not be checked just now.")], WORD]);
    });

    it.each([
        ["somebody is signed in: none, and the frame is not asked", { who: "bob" }, "shop", { state: "none" }, 0],
        ["the network has not said who is signed in", { who: undefined }, "shop", refusal("not-read", "That could not be checked just now. Try again."), 0],
        ["the app is not in front", { front: false }, "shop", refusal("not-in-front", "This app is not the one in front."), 0],
        ["another app than the host names", {}, "market", refusal("not-sign-up-app", "Only this network's sign-up app can make a new account here."), 1],
        ["the host names none", { signUp: { asked: true, app: null } }, "shop", refusal("no-sign-up-app", "No sign-up app is set up here."), 1],
        ["the frame says the host was not asked: with no advice", { signUp: { asked: false } }, "shop", refusal("not-read", "That could not be checked just now."), 1],
    ])("WHO MAY ASK, for `enrollment` too (%s)", async (_what, given, app, answer, frames) => {
        const d = await begun();
        Object.assign(d.facts, given);
        const before = d.frames();
        const { said } = await d.says(ENROLLMENT, app);
        expect([said, d.frames() - before, d.types().includes("dock/enrollment"), d.record()?.word]).toEqual([[answer], frames, false, WORD]);
    });

    it("AN `enroll` TAKEN HERE HAS NOT LEFT YET: `enrollment` is refused as busy, and the frame is NOT asked what became of the round (it would take its note back)", async () => {
        const d = dock({ waits: ["dock/enroll-begin"] });
        const leaving = d.says(ENROLL);
        await settle();
        const { said } = await d.says(ENROLLMENT);
        d.release();
        await leaving;
        expect([said, d.types(), d.went.length]).toEqual([[refusal("busy", "A new account is already being set up in this tab.")], ["dock/sign-up-app", "dock/enroll-begin", "dock/sign-up-app"], 1]);
    });

    it("WHILE THE FRAME WAS ASKED WHAT BECAME OF A ROUND, A NEW ONE WAS BEGUN: refused as busy, and the new round's record is not touched", async () => {
        const d = await begun({ became: { is: "none" } });
        d.facts.waits = ["dock/enrollment"];
        const asked = d.says(ENROLLMENT);
        await settle();
        const next = await d.says({ ...ENROLL, name: "carol" });
        d.release();
        expect([(await asked).said, next.said, d.record()?.name]).toEqual([[refusal("busy", "A new account is already being set up in this tab.")], [], "carol"]);
    });

    it.each([
        ["there is no such round", { is: "none" }],
        ["no vault was made, and why", { is: "cancelled", cause: "taken" }],
    ])("WHILE THE FRAME WAS ASKED, THE TAB'S RECORD BECAME ANOTHER ROUND'S (the frame's word: %s): none is said of the round asked about, and that record is not touched", async (_what, became) => {
        const d = await begun({ became });
        d.facts.waits = ["dock/enrollment"];
        const asked = d.says(ENROLLMENT);
        await settle();
        const other = { ...d.record(), word: "cd".repeat(16), name: "carol" };
        d.keeper.setItem(ROUND_KEY, JSON.stringify(other));
        d.release();
        expect([(await asked).said, d.record()]).toEqual([[{ state: "none" }], other]);
    });

    it.each([
        ["somebody signed in: none", (facts: ReturnType<typeof dock>["facts"]) => void (facts.who = "bob"), { state: "none" }],
        ["the app left the front", (facts: ReturnType<typeof dock>["facts"]) => void (facts.front = false), refusal("not-in-front", "This app is not the one in front.")],
    ])("WHILE THE FRAME WAS ASKED WHAT BECAME OF THE ROUND, %s: answered by how things stand when its word comes, and the record stays", async (_what, change, answer) => {
        const d = await begun({ became: { is: "none" } });
        d.facts.waits = ["dock/enrollment"];
        const asked = d.says(ENROLLMENT);
        await settle();
        change(d.facts);
        d.release();
        expect([(await asked).said, d.record()?.word]).toEqual([[answer], WORD]);
    });

    it.each([
        ["somebody signed in: none", (facts: ReturnType<typeof dock>["facts"]) => void (facts.who = "bob"), { state: "none" }],
        ["the app left the front", (facts: ReturnType<typeof dock>["facts"]) => void (facts.front = false), refusal("not-in-front", "This app is not the one in front.")],
    ])("WHILE THE FRAME WAS ASKED WHAT BECAME OF THE ROUND, %s, AND THE FRAME'S WORD IS THAT NO VAULT WAS MADE, which it says once: answered by how things stand when its word comes, AND THE CAUSE IS KEPT WITH THE RECORD. The next asking, in front with nobody signed in, is told it in its sentence, once, and the frame is not asked about that round again", async (_what, change, answer) => {
        const d = await begun({ became: { is: "cancelled", cause: "held" } });
        d.facts.waits = ["dock/enrollment"];
        const asked = d.says(ENROLLMENT);
        await settle();
        change(d.facts);
        d.release();
        const then = (await asked).said;
        const kept = d.record()?.ended;
        // (What the frame would say of that round from now on: it has no outcome of it any more.)
        Object.assign(d.facts, { who: null, front: true, waits: [], became: { is: "cancelled", cause: "not-made" } });
        d.asked.length = 0;
        const [first, second] = [await d.says(ENROLLMENT), await d.says(ENROLLMENT)];
        expect([then, kept, first.said, second.said, d.types()]).toEqual([
            [answer],
            "held",
            [{ state: "cancelled", name: "alice", request: REQUEST, cause: "held", words: "This browser already has a vault for alice." }],
            [{ state: "none" }],
            ["dock/sign-up-app", "dock/sign-up-app"],
        ]);
    });

    it.each([
        ["what the key holds is no JSON", "{"],
        ["a record with no word", JSON.stringify({ app: "shop", name: "alice", request: "ab".repeat(16), resume: "/" })],
        ["a record whose value is not bytes as text", JSON.stringify({ app: "shop", name: "alice", request: "zz".repeat(16), resume: "/", word: WORD })],
        ["a record whose value is shorter than a request", JSON.stringify({ app: "shop", name: "alice", request: "ab".repeat(15), resume: "/", word: WORD })],
        ["a record whose value is longer than a request", JSON.stringify({ app: "shop", name: "alice", request: "ab".repeat(129), resume: "/", word: WORD })],
        ["a record whose name is no text", JSON.stringify({ app: "shop", name: 7, request: "ab".repeat(16), resume: "/", word: WORD })],
        ["a record whose place is no text", JSON.stringify({ app: "shop", name: "alice", request: "ab".repeat(16), word: WORD })],
    ])("WHAT THE TAB HOLDS THAT IS NO RECORD OF A ROUND (%s) is read as none: the frame is not asked what became of it", async (_what, text) => {
        const d = dock();
        d.keeper.setItem(ROUND_KEY, text);
        const { said } = await d.says(ENROLLMENT);
        expect([said, d.types()]).toEqual([[{ state: "none" }], ["dock/sign-up-app"]]);
    });
});

describe("A VISITOR'S `submit-signed`: the sign-up app's one signed transaction, sent with nobody asked", () => {
    it("(a) SOMEBODY IS SIGNED IN: not taken here, nothing is asked and nothing is sent", async () => {
        const d = await begun();
        d.facts.who = "alice";
        const before = d.frames();
        const { took, said } = await d.says(submitOf());
        expect([took, said, d.frames() - before, d.sends]).toEqual([false, [], 0, []]);
    });

    it("(a) THE NETWORK HAS NOT SAID WHO IS SIGNED IN: taken here and refused as not read, with that code; the supervisor's frame is not asked and nothing is sent. ONCE IT HAS SAID THAT SOMEBODY IS, that frame's next one is not taken here", async () => {
        const d = await begun();
        d.facts.who = undefined;
        const before = d.frames();
        const early = await d.says(submitOf());
        d.facts.who = "alice";
        const later = await d.says(submitOf());
        expect([early.took, early.said, later.took, later.said, d.frames() - before, d.sends]).toEqual([true, [unsent("not-read", "That could not be checked just now. Try again.")], false, [], 0, []]);
    });

    it("(a) A SIGNED-IN FRAME'S `submit-signed` REACHES THE DESK OF THE SIGNED-IN ROAD AS IT DID: the person is asked, and the bytes go on as that app's and that person's", async () => {
        const d = await begun();
        d.facts.who = "alice";
        const ask = vi.fn(async (): Promise<"once" | "deny" | "allow" | undefined> => "once");
        const send = vi.fn(async () => ({ status: 200, applied: true }));
        const proofs = proofDesk(ask, send);
        // (The page's own window, as far as that desk looks at it: it is the tab's top.)
        const top: { top?: unknown } = {};
        top.top = top;
        vi.stubGlobal("window", top);
        try {
            const bytes = signed();
            const frame = Object.assign(new EventTarget(), { isConnected: true, inert: false, contentWindow: {} }) as unknown as HTMLIFrameElement;
            const answered = await new Promise<unknown[]>((done) => {
                const said: unknown[] = [];
                const port = { postMessage: (message: unknown) => void said.push(message), close: () => done(said) };
                const event = { data: submitOf(bytes), ports: [port], source: frame.contentWindow } as unknown as MessageEvent;
                // (The page's two lines, in their order: the visitor's desk first, then the desk of the signed-in road. main.ts.)
                if (d.desk.receive(event, "shop", () => true)) done(["taken by the visitor's desk"]);
                else proofs.receive(event, "shop", frame, () => d.facts.who, () => true);
            });
            expect([answered, ask.mock.calls.length, send.mock.calls.map((call) => [(call as unknown[])[0], (call as unknown[])[1], (call as unknown[])[4]]), d.sends]).toEqual([[{ status: 200, applied: true }], 1, [["shop", bytes, "alice"]], []]);
        } finally {
            vi.unstubAllGlobals();
        }
    });

    it("(b) NOT IN FRONT: refused, and the supervisor's frame is not asked", async () => {
        const d = await begun();
        d.facts.front = false;
        const before = d.frames();
        const { said } = await d.says(submitOf());
        expect([said, d.frames() - before, d.sends]).toEqual([[unsent("not-in-front", "This app is not the one in front.")], 0, []]);
    });

    it.each([
        ["another app than the host names: as any guest's", {}, "market", unsent("sign-in", "Sign in to send this transaction.")],
        ["the host names none: as any guest's", { signUp: { asked: true, app: null } }, "shop", unsent("sign-in", "Sign in to send this transaction.")],
        ["the frame says the host was not asked: with no advice", { signUp: { asked: false } }, "shop", unsent("not-read", "That could not be checked just now.")],
    ])("(c) THE HOST'S SIGN-UP APP'S ONLY (%s): refused, and nothing is sent", async (_what, given, app, answer) => {
        const d = await begun();
        Object.assign(d.facts, given);
        const { said } = await d.says(submitOf(), app);
        expect([said, d.types().includes("dock/enrollment"), d.sends]).toEqual([[answer], false, []]);
    });

    it("(d) NO ROUND IN THIS TAB: refused as no account being made, and the frame is not asked what became of one", async () => {
        const d = dock();
        const { said } = await d.says(submitOf());
        expect([said, d.types(), d.sends]).toEqual([[unsent("not-made", "No new account is ready in this tab.")], ["dock/sign-up-app"], []]);
    });

    it("(d) THE CHAIN'S RECORD HOLDS THE NEW ACCOUNT'S TWO KEYS (the frame says `active`): one was applied for this new account, and no further one goes. Refused AS IN A BLOCK, in that row's sentence, and not as no account being made; nothing is sent, and the record stays, WITH THE ROUND'S MARK: should the frame say `made` of the round again, a further one is refused as in a block still", async () => {
        const d = await begun({ became: { is: "active", owner: OWNER, active: ACTIVE } });
        const first = await d.says(submitOf());
        const marked = d.record()?.inBlock;
        d.facts.became = { is: "made", owner: OWNER, active: ACTIVE };
        const second = await d.says(submitOf());
        expect([first.said, marked, second.said, d.record()?.word, d.sends]).toEqual([
            [unsent("in-a-block", "The network already has this new account's request.")],
            true,
            [unsent("in-a-block", "The network already has this new account's request.")],
            WORD,
            [],
        ]);
    });

    it.each([
        ["a frame's word that there is no such round: the record goes", { is: "none" }, unsent("not-made", "No new account is ready in this tab."), false],
        ["what became of it could not be read: with no advice", { is: "not-read" }, unsent("not-read", "That could not be checked just now."), true],
    ])("(d) ONLY WHILE A VAULT IS MADE FOR THE ROUND (%s): refused, and nothing is sent", async (_what, became, answer, keeps) => {
        const d = await begun({ became });
        const { said } = await d.says(submitOf());
        expect([said, d.record() !== undefined, d.sends]).toEqual([[answer], keeps, []]);
    });

    it("(d) THE FRAME SAYS HERE THAT NO VAULT WAS MADE, which it says once: refused, nothing is sent; the frame is not asked about that round again; and the app's next `enrollment` is told why in that cause's sentence, once", async () => {
        const d = await begun({ became: { is: "cancelled", cause: "taken" } });
        const sent = await d.says(submitOf());
        // (What the frame would say of that round from now on: it has no outcome of it any more.)
        d.facts.became = { is: "cancelled", cause: "not-made" };
        d.asked.length = 0;
        const again = await d.says(submitOf());
        const [first, second] = [await d.says(ENROLLMENT), await d.says(ENROLLMENT)];
        expect([sent.said, again.said, first.said, second.said, d.types(), d.sends]).toEqual([
            [unsent("not-made", "No new account is ready in this tab.")],
            [unsent("not-made", "No new account is ready in this tab.")],
            [{ state: "cancelled", name: "alice", request: REQUEST, cause: "taken", words: "alice is already taken. Choose another name." }],
            [{ state: "none" }],
            ["dock/sign-up-app", "dock/sign-up-app", "dock/sign-up-app"],
            [],
        ]);
    });

    it.each([
        ["what is no bytes", "0102"],
        ["bytes that are no signed transaction", Uint8Array.of(1, 2, 3)],
        ["a signed transaction with two actions of the app", signed(["shop", "shop"])],
        ["a signed transaction with one action of another service", signed(["tokens"])],
        ["a signed transaction with an action of the app and one of another service", signed(["shop", "tokens"])],
        ["bytes that are a part of their buffer", signed().subarray(1)],
    ])("(e) THE BYTES ARE ONE SIGNED TRANSACTION WITH ONE ACTION OF THE ASKING APP'S OWN SERVICE (%s): refused, and nothing is sent", async (_what, bytes) => {
        const d = await begun();
        const { said } = await d.says(submitOf(bytes));
        expect([said, d.sends]).toEqual([[unsent("bad-transaction", "That is not one signed transaction with one action of this app.")], []]);
    });

    it("(e) AT MOST 16,384 BYTES: one of exactly that many is sent, and one of one byte more is refused", async () => {
        const fits = signed(["shop"], 16384 - signed(["shop"], 0).length);
        const over = signed(["shop"], 16385 - signed(["shop"], 0).length);
        const [d, e] = [await begun(), await begun()];
        const [sent, refused] = [await d.says(submitOf(fits)), await e.says(submitOf(over))];
        expect([fits.length, over.length, sent.said, d.sends.length, refused.said, e.sends]).toEqual([16384, 16385, [{ status: 200, applied: true }], 1, [unsent("bad-transaction", "That is not one signed transaction with one action of this app.")], []]);
    });

    it("(f) NONE OF THIS TAB'S IS ON ITS WAY: a second one meanwhile is refused, and so is a new `enroll`; once the first is answered and was not taken into a block, one may be sent again", async () => {
        const d = await begun({ waits: ["send"] });
        const first = d.says(submitOf());
        await settle();
        const [second, round] = [await d.says(submitOf()), await d.says({ ...ENROLL, name: "carol" })];
        d.sendings[0]({ status: 400, applied: false, error: "the node's words" });
        const answered = await first;
        d.facts.waits = [];
        const third = await d.says(submitOf());
        expect([second.said, round.said, answered.said, third.said, d.sends.length, d.record()?.name]).toEqual([
            [unsent("on-its-way", "A transaction of this app is already on its way.")],
            [refusal("busy", "A new account is already being set up in this tab.")],
            [{ status: 400, applied: false, error: "the node's words" }],
            [{ status: 200, applied: true }],
            2,
            "alice",
        ]);
    });

    it("(g) NONE WAS ANSWERED \"IN A BLOCK\" FOR THIS ROUND: after one was, another is refused, also by a dock loaded anew in this tab; the mark is the record's and is not said to the app", async () => {
        const d = await begun();
        const first = await d.says(submitOf());
        const second = await d.says(submitOf());
        const anew = dock({ keeper: d.keeper });
        const third = await anew.says(submitOf());
        const told = await anew.says(ENROLLMENT);
        expect([first.said, second.said, third.said, d.sends.length + anew.sends.length, d.record()?.inBlock, told.said]).toEqual([
            [{ status: 200, applied: true }],
            [unsent("in-a-block", "The network already has this new account's request.")],
            [unsent("in-a-block", "The network already has this new account's request.")],
            1,
            true,
            [{ state: "made", name: "alice", request: REQUEST, owner: OWNER, active: ACTIVE }],
        ]);
    });

    it.each([
        ["the node refused it: answered in the node's words as they came", { status: 400, applied: false, error: "the node's words" }, { status: 400, applied: false, error: "the node's words" }],
        ["it did not leave this page", { status: 0, error: NOT_SENT }, unsent("not-sent", "Home did not send this transaction.")],
        ["it left, and no answer came", { status: 0, error: NO_CONFIRMATION }, unsent("no-answer", "The outcome is not known. The network may still have taken it.")],
    ])("(g) ONE THAT WAS NOT ANSWERED \"IN A BLOCK\" (%s) leaves no mark and may be sent again", async (_what, sent, answer) => {
        const d = await begun({ sent });
        const first = await d.says(submitOf());
        d.facts.sent = { status: 200, applied: true };
        const second = await d.says(submitOf());
        expect([first.said, second.said, d.sends.length]).toEqual([[answer], [{ status: 200, applied: true }], 2]);
    });

    it("WHAT IS HANDED OVER TO BE SENT: the app, the bytes as they came, and NO PERSON; BEFORE THE BYTES LEAVE it is alive only while nobody is signed in and the app is in front, and FOR THE FRAME'S ANSWER it is alive however things stand; and the page is held from loading anew by itself until the answer is in", async () => {
        const d = await begun({ waits: ["send"] });
        const bytes = signed();
        const answered = d.says(submitOf(bytes));
        await settle();
        const { args, alive, signal } = d.sends[0];
        const lives = [[alive("send"), alive("answer")]];
        d.facts.front = false;
        lives.push([alive("send"), alive("answer")]);
        d.facts.front = true;
        d.facts.who = "bob";
        lives.push([alive("send"), alive("answer")]);
        d.facts.who = null;
        const during = [d.held[0] === signal, signal.aborted];
        d.sendings[0]({ status: 200, applied: true });
        await answered;
        expect([args.length, args[0], args[1] === bytes, lives, during, signal.aborted]).toEqual([4, "shop", true, [[true, true], [false, true], [false, true]], [true, false], true]);
    });

    it.each([
        ["the app left the front", (facts: ReturnType<typeof dock>["facts"]) => void (facts.front = false)],
        ["somebody signed in", (facts: ReturnType<typeof dock>["facts"]) => void (facts.who = "bob")],
    ])("(g) AN ANSWER \"IN A BLOCK\" THAT ARRIVES AFTER %s STILL MARKS THE ROUND, AND THE APP IS ANSWERED WHAT THE FRAME ANSWERED: through the real hand that sends (proved-send.ts `forwardProof`), with the supervisor's frame played under it. A further one is refused as in a block, and the frame was posted to once", async (_what, change) => {
        /** The port the hand listens on for the frame's answer, and the frame it posts to. */
        const reply = { onmessage: (_event: { data: unknown }) => {}, close() {} };
        const postMessage = vi.fn();
        class Frame {
            src = "https://supervisor.example.test/host.html";
            contentWindow = { postMessage };
            dataset = { ready: "1" };
        }
        vi.stubGlobal("window", globalThis);
        vi.stubGlobal("location", new URL("https://home.example.test/"));
        vi.stubGlobal("HTMLIFrameElement", Frame);
        vi.stubGlobal("document", { body: {}, getElementById: () => new Frame() });
        vi.stubGlobal("MutationObserver", class { observe() {} disconnect() {} });
        vi.stubGlobal("MessageChannel", class { port1 = reply; port2 = { close() {} }; });
        try {
            const d = await begun({ send: forwardProof });
            const first = d.says(submitOf());
            await settle();
            change(d.facts);
            reply.onmessage({ data: { status: 200, applied: true } });
            const answered = await first;
            const marked = d.record()?.inBlock;
            Object.assign(d.facts, { who: null, front: true });
            const second = await d.says(submitOf());
            expect([answered.said, marked, second.said, postMessage.mock.calls.length]).toEqual([[{ status: 200, applied: true, error: "" }], true, [unsent("in-a-block", "The network already has this new account's request.")], 1]);
        } finally {
            vi.unstubAllGlobals();
        }
    });

    it("IN THEIR TURN: in front, the host's sign-up app, a round in the tab, the chain's record not holding its keys yet, the bytes, in a block; each is refused while what comes before it stands", async () => {
        const why = async (d: ReturnType<typeof dock>, bytes: unknown, app = "shop") => ((await d.says(submitOf(bytes), app)).said[0] as { why: string }).why;
        const bad = Uint8Array.of(1);
        const d = await begun({ became: { is: "active", owner: OWNER, active: ACTIVE } });
        // (A round whose transaction is in a block already.)
        d.keeper.setItem(ROUND_KEY, JSON.stringify({ ...d.record(), inBlock: true }));
        d.facts.front = false;
        const whys = [await why(d, bad, "market")];
        d.facts.front = true;
        whys.push(await why(d, bad, "market"));
        // (A tab with no round, and then this one, where the chain's record holds the keys: each is said before the bytes are looked at.)
        whys.push(await why(dock(), bad));
        whys.push(await why(d, bad));
        d.facts.became = { is: "made", owner: OWNER, active: ACTIVE };
        whys.push(await why(d, bad));
        whys.push(await why(d, signed()));
        expect(whys).toEqual(["not-in-front", "sign-in", "not-made", "in-a-block", "bad-transaction", "in-a-block"]);
    });

    it("IN THEIR TURN: one on its way is said before the round's mark", async () => {
        const d = await begun({ waits: ["send"] });
        const first = d.says(submitOf());
        await settle();
        d.keeper.setItem(ROUND_KEY, JSON.stringify({ ...d.record(), inBlock: true }));
        const second = await d.says(submitOf());
        d.sendings[0]({ status: 0, error: NO_CONFIRMATION });
        await first;
        expect(second.said).toEqual([unsent("on-its-way", "A transaction of this app is already on its way.")]);
    });

    it("AN `enroll` TAKEN HERE HAS NOT LEFT YET: a signed transaction is refused as no account being made, and the frame is not asked what became of the round", async () => {
        const d = dock({ waits: ["dock/enroll-begin"] });
        const leaving = d.says(ENROLL);
        await settle();
        const { said } = await d.says(submitOf());
        d.release();
        await leaving;
        expect([said, d.types().includes("dock/enrollment"), d.sends]).toEqual([[unsent("not-made", "No new account is ready in this tab.")], false, []]);
    });

    it.each([
        ["the tab's record became another round's", (d: Awaited<ReturnType<typeof begun>>) => d.keeper.setItem(ROUND_KEY, JSON.stringify({ ...d.record(), word: "cd".repeat(16) })), "not-made"],
        ["the app left the front", (d: Awaited<ReturnType<typeof begun>>) => void (d.facts.front = false), "not-in-front"],
        ["somebody signed in", (d: Awaited<ReturnType<typeof begun>>) => void (d.facts.who = "bob"), "not-in-front"],
    ])("WHILE THE FRAME WAS ASKED WHAT BECAME OF THE ROUND, %s: refused, nothing is sent, and the record is not touched", async (_what, change, why) => {
        const d = await begun({ became: { is: "none" } });
        d.facts.waits = ["dock/enrollment"];
        const asked = d.says(submitOf());
        await settle();
        change(d);
        const kept = d.record();
        d.release();
        expect([((await asked).said[0] as { why: string }).why, d.record(), d.sends]).toEqual([why, kept, []]);
    });

    it("WHILE THE FRAME WAS ASKED WHAT BECAME OF THE ROUND, THE APP LEFT THE FRONT, AND THE FRAME'S WORD IS THAT NO VAULT WAS MADE, which it says once: refused as not in front, nothing is sent, AND THE CAUSE IS KEPT WITH THE RECORD; the app's next `enrollment` is told it in its sentence, once, and the frame is not asked about that round again", async () => {
        const d = await begun({ became: { is: "cancelled", cause: "no-secret" } });
        d.facts.waits = ["dock/enrollment"];
        const asked = d.says(submitOf());
        await settle();
        d.facts.front = false;
        d.release();
        const then = (await asked).said;
        // (What the frame would say of that round from now on: it has no outcome of it any more.)
        Object.assign(d.facts, { front: true, waits: [], became: { is: "cancelled", cause: "not-made" } });
        d.asked.length = 0;
        const [first, second] = [await d.says(ENROLLMENT), await d.says(ENROLLMENT)];
        expect([then, first.said, second.said, d.types(), d.sends]).toEqual([
            [unsent("not-in-front", "This app is not the one in front.")],
            [{ state: "cancelled", name: "alice", request: REQUEST, cause: "no-secret", words: "This device made a passkey, but it can't produce the secret this network derives your keys from." }],
            [{ state: "none" }],
            ["dock/sign-up-app", "dock/sign-up-app"],
            [],
        ]);
    });

    it("A BLOCK'S MARK IS WRITTEN ONLY ON THE RECORD OF THE ROUND THE TRANSACTION WAS SENT FOR: where the tab's record is another round's when the answer comes, that record is not marked", async () => {
        const d = await begun({ waits: ["send"] });
        const first = d.says(submitOf());
        await settle();
        const other = { ...d.record(), word: "cd".repeat(16), name: "carol" };
        d.keeper.setItem(ROUND_KEY, JSON.stringify(other));
        d.sendings[0]({ status: 200, applied: true });
        await first;
        expect(d.record()).toEqual(other);
    });
});

describe("WHAT IS TAKEN AS ONE OF THE THREE: a message of the dock's kind, with ONE port for the one answer", () => {
    it.each([
        ["`enroll` with no port", ENROLL, 0],
        ["`enroll` with two ports", ENROLL, 2],
        ["`enrollment` with no port", ENROLLMENT, 0],
        ["a visitor's `submit-signed` with two ports", submitOf(), 2],
        ["`enroll` that is not of the dock's kind", { ...ENROLL, dock: 2 }, 1],
        ["another request of the dock's kind", { dock: 1, type: "activate" }, 1],
        ["`enroll` that does not say which kind it is of", { type: "enroll", ...ASKS }, 1],
        ["nothing", null, 1],
    ])("%s is not taken: nothing is asked, kept or answered", async (_what, data, ports) => {
        const d = dock();
        const { took, said } = await d.says(data, "shop", ports);
        expect([took, said, d.frames(), d.record()]).toEqual([false, [], 0, undefined]);
    });
});
