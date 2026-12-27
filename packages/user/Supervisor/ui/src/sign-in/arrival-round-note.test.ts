// THE ROUND THAT TAKES UP AN ARRIVAL, AND WHAT THE VAULT'S OWN PAGE THEN DOES WITH IT
// (quiet-entry.ts rule 6; gofractally/psibase#3413).
//
// A sign-up ends on the vault's own page, which sends the person straight to the app. In a browser that keeps a
// framed page's storage apart, the supervisor's frame there (../arrive.ts) sends them round by the sign-in page once,
// with the request of the vault's frame under the app's pages, so that a sign-in page takes the arrival up and keeps
// its own session while the guest's login is still good. That round is not quiet and it goes by the vault's own
// page, which put its question, "Let <app> use <account>?", for a grant it had made itself a moment before: the
// sign-in page left its note only in a round nobody pressed for and in the dock's own. It leaves it in this round
// too. WHAT IS HELD HERE is what that comes to:
//   - where ALL OF THE VAULT'S OWN holds, the keys are placed again with no question;
//   - THE THREE CASES THAT STILL GET THE QUESTION, each decided by the vault alone: an app never given the account
//     (an arrival whose keys are not under the app's pages: the sign-up began at another host's page); a sign-out
//     since, which raised the account's epoch; a vault locked by its holder or a key that went;
//   - NO NOTE BY THIS RULE where the load takes up no arrival of this account at this app: an arrival is taken up
//     ONCE; one at an app that was logged out of since is not taken up at all; one at another app is not this
//     round's; and none without the vault's request. (Another account's at this app: the last lines of this file.)
//
// WHAT IS REAL: the arriving frame's note and a sign-in page's taking up of it (../arrived-list.ts `noteArrival`,
// `keepArrival`, `settleArrivals`, `arrivedAt`); what a Log out does to the note and to the record (`forgetArrival`,
// ../host/sign-out.ts `leftIn`); the record as the page reads it (device.ts `choiceFor`); the round read from the
// address as the page reads it (quiet.ts `isQuietRound`, key-again.ts `isDockRound`); the rule (`leavesNote`), the
// mark (`noteMark`), the address the tab is sent to (enter.ts `vaultPageAddress`); and the vault's own rule and its
// note, as they are (Vault ui enter/again.ts `noteEntered`, `markOf`, `givenAgain`). All in the page's own order:
// what was noted is taken up FIRST, then the record is read (main.ts). WHAT IS PLAYED: the node's routes for the
// note and for a guest's login, and what the vault's own page knows by itself.
//
// NOT HELD HERE: the two pages' own lines that hand these rules their facts (sign-in main.ts `submitSession`, Vault
// ui enter/page.ts), and that a Log out reaches `forgetArrival` (host/sign-out.ts `signOutOf`; its own tests).
// Neither page can be loaded in a test; a walk on a node shows them.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { type Asked, givenAgain, markOf, noteEntered } from "../../../../Vault/ui/src/enter/again";
import { arrivedAt, forgetArrival, keepArrival, noteArrival, settleArrivals } from "../arrived-list";
import { leftIn } from "../host/sign-out";
import { choiceFor } from "./device";
import { vaultPageAddress } from "./enter";
import { isDockRound } from "./key-again";
import { isQuietRound } from "./quiet";
import { leavesNote, noteMark } from "./quiet-entry";

const VAULT = "https://vault.psibase.localhost";
const BACK = "https://supervisor.psibase.localhost/sign-in.html";
const DEVICE = "psibase.accounts.v1";
/** A request as the vault's frame makes one: 111 characters of the URL-safe alphabet. */
const REQUEST = "AQAE" + "aZ09_-".repeat(17) + "aZ09_";

/** The round as the app's entering page makes it where the arriving frame answered `arrive/nothing` (CommonApi's `/common/enter`: `leave`), with the vault's request, and without. */
const ROUND = `app=home&path=%2F&via=enter&enter=${REQUEST}`;
const ROUND_NO_REQUEST = "app=home&path=%2F&via=enter";

/** The guest's login the vault's page signed for the supervisor, still good. */
const proof = () => ({ key: "3036", exp: Math.floor(Date.now() / 1000) + 100, sig: "00" });
/** The arriving frame's note of a new account at the dock, as it leaves it where its storage is kept apart. */
const arrival = (account = "alice4", app = "home") => ({ app, account, credentialId: "cred", proof: proof() });

/** What the vault's own page knows by itself after a sign-up that began at this app's page: its copy whole, its record of the grant at the epoch that stands. */
const stands: Omit<Asked, "mark"> = { withoutPasskey: true, given: { epoch: 4 }, epoch: 4 };

/** The node: for the vault's host, the note in transit, taken once; for a guest's login, the guest's session. `asked`: what was asked of the note's two routes. */
const node = () => {
    let kept: string | undefined;
    const asked: string[] = [];
    vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
        if (url === "/guest-login") return { ok: true, json: async () => ({ access_token: "the guest's session", guest: "g", exp: Math.floor(Date.now() / 1000) + 3600 }) };
        asked.push(`${init.method} ${url}`);
        if (url === "/common/transit/entered" && init.method === "PUT") {
            kept = String(init.body);
            return new Response(null, { status: 204 });
        }
        if (url === "/common/transit/entered/take" && init.method === "POST") {
            const value = kept;
            kept = undefined;
            return value === undefined ? new Response("", { status: 404 }) : new Response(value, { status: 200 });
        }
        return new Response("", { status: 404 });
    });
    return { asked, waits: () => kept !== undefined };
};

/**
 * ONE LOAD OF THE SIGN-IN PAGE, as far as the rules decide it, in the page's own order. THE SIGN-IN PAGE takes up what
 * was noted, THEN reads its record and the round from its address; where `leavesNote` says so, the vault's frame
 * leaves the note and answers its mark, which goes in the address of the vault's own page and nowhere else. THE
 * VAULT'S OWN PAGE reads the app, the account and the mark from ITS address, and decides by `givenAgain` with what it
 * knows by itself (`known`).
 * `tookUp`: this load took up an arrival of `account` at the round's app. `again`: the keys are placed again with no
 * question (false: the page's question, as ever). `asked`: what the node was asked of the note. `waits`: a note is
 * left with the node, not taken.
 */
const load = async (address: string, account: string, known: Omit<Asked, "mark">) => {
    const { asked, waits } = node();
    const query = new URLSearchParams(address);
    const app = query.get("app") ?? "";
    const settled = await settleArrivals("/guest-login");
    const tookUp = arrivedAt(settled, app, account);
    const round = { quiet: isQuietRound(query, window.sessionStorage, app, Date.now()), entered: choiceFor(app) === account };
    const mark = leavesNote(round, { dock: isDockRound(query, app), withRequest: query.has("enter"), arrival: tookUp }) ? noteMark({ mark: await noteEntered(app, account) }) : undefined;
    const page = new URL(vaultPageAddress(VAULT, query, { account, app, back: BACK, entered: mark })).searchParams;
    const again = await givenAgain({ ...known, mark: markOf(page.get("en")) }, page.get("app") ?? "", page.get("account") ?? "");
    return { tookUp, again, asked, waits: waits() };
};

/** The note was left and taken; the note was left and NOT asked for (it waits); no note was left and none asked for. */
const LEFT_AND_TAKEN = ["PUT /common/transit/entered", "POST /common/transit/entered/take"];
const LEFT_NOT_ASKED = ["PUT /common/transit/entered"];

beforeEach(() => {
    window.localStorage.clear();
    window.sessionStorage.clear();
    document.cookie = "ARRIVED=; Path=/; Max-Age=0";
});
afterEach(() => {
    vi.unstubAllGlobals();
});

describe("THE ROUND THAT TAKES UP AN ARRIVAL, with the vault's request", () => {
    it("ALL OF THE VAULT'S OWN HOLDS (its copy needed no passkey, its record says the app was given the account at the epoch that stands: the sign-up's own grant): the note is left, taken for this visit, and the keys are placed again WITH NO QUESTION", async () => {
        noteArrival(arrival());
        // FAULT (the note is left as before #3413, in a round nobody pressed for and in the dock's own only): red here; the vault's page asked its question at the end of the sign-up.
        expect(await load(ROUND, "alice4", stands)).toEqual({ tookUp: true, again: true, asked: LEFT_AND_TAKEN, waits: false });
    });

    it("STILL THE QUESTION: AN APP NEVER GIVEN THE ACCOUNT (the vault has no record of such a grant: the arrival's keys are not under the app's pages). The note is not even asked for", async () => {
        noteArrival(arrival());
        // FAULT (the vault gives on the note alone, its record of the grant not asked): red here.
        expect(await load(ROUND, "alice4", { ...stands, given: undefined })).toEqual({ tookUp: true, again: false, asked: LEFT_NOT_ASKED, waits: true });
    });

    it("STILL THE QUESTION: A SIGN-OUT SINCE (the account's epoch was raised, and the vault's record of the grant is behind it). The note is not even asked for", async () => {
        noteArrival(arrival());
        // FAULT (the vault gives on the note alone, the epoch of its record not compared): red here.
        expect(await load(ROUND, "alice4", { ...stands, epoch: 5 })).toEqual({ tookUp: true, again: false, asked: LEFT_NOT_ASKED, waits: true });
    });

    it("STILL THE QUESTION: A VAULT LOCKED BY ITS HOLDER, OR A KEY THAT WENT (the vault's own copy needed the passkey in this visit). The note is not even asked for", async () => {
        noteArrival(arrival());
        // FAULT (the vault gives on the note alone, whether or not its own copy was whole): red here.
        expect(await load(ROUND, "alice4", { ...stands, withoutPasskey: false })).toEqual({ tookUp: true, again: false, asked: LEFT_NOT_ASKED, waits: true });
    });
});

describe("NO NOTE IS LEFT BY THIS RULE, and the vault's page asks as ever although all of its own holds", () => {
    const NOTHING = { again: false, asked: [], waits: false };

    it("AN ARRIVAL IS TAKEN UP ONCE: the load that takes it up leaves the note; the next load of a sign-in page finds no arrival and leaves none, with the same address and the record as that load left it", async () => {
        noteArrival(arrival());
        expect((await load(ROUND, "alice4", stands)).again).toBe(true);
        // FAULT (a sign-in page leaves what was noted where it is, and the next one takes it up again): red here.
        expect(await load(ROUND, "alice4", stands)).toEqual({ tookUp: false, ...NOTHING });
    });

    it("THE APP'S OWN \"Log out\" ENDS IT while the arrival's note would still be there (the person never came to a sign-in page): the Log out drops the note of an arrival at that app, and the round that follows takes up nothing", async () => {
        // (Under another app's page than the dock's the arriving frame notes the arrival and records nothing: arrived-list.ts `keepArrival`.)
        keepArrival(arrival("alice4", "chat"), true, false);
        // (What an app's own Log out does of the note: host/sign-out.ts `signOutOf`, its last door.)
        forgetArrival("chat");
        // FAULT (an app's own Log out leaves the note of an arrival at that app): red here; the next sign-in page took the arrival up, wrote the app as entered as the account again, and the vault repeated its grant.
        expect(await load(ROUND.replace("app=home", "app=chat"), "alice4", stands)).toEqual({ tookUp: false, ...NOTHING });
    });

    it("AND SO DOES THE DOCK'S \"Sign out\" as the account, which is the person's: the account's note goes wherever it arrived, and the round into that app that follows takes up nothing", async () => {
        keepArrival(arrival("alice4", "chat"), true, false);
        // (The dock's own record of the account, written by its frame; the sign-out marks it and leaves the dock: `leftIn`.)
        keepArrival({ app: "home", account: "alice4", credentialId: "cred" }, false, true);
        window.localStorage.setItem(DEVICE, leftIn(window.localStorage.getItem(DEVICE)!, "home", "alice4")!);
        forgetArrival("home", "alice4");
        // FAULT (the dock's sign-out drops the notes of arrivals at the dock only, not the account's at other apps): red here.
        expect(await load(ROUND.replace("app=home", "app=chat"), "alice4", stands)).toEqual({ tookUp: false, ...NOTHING });
    });

    it("the round WITHOUT the vault's request, though it takes the arrival up", async () => {
        noteArrival(arrival());
        // FAULT (an arrival that was taken up leaves the note whether or not the round came with a request): red here.
        expect(await load(ROUND_NO_REQUEST, "alice4", stands)).toEqual({ tookUp: true, ...NOTHING });
    });

    it("an arrival of this account AT ANOTHER APP: the round into this app is not the arrival's, though the record has this app entered as the account and the load took the arrival up", async () => {
        // (The record has `tokens` entered as the account, from before; the account's arrival at the dock is noted after it.)
        window.localStorage.setItem(DEVICE, JSON.stringify({ accounts: [{ name: "alice4", ownerSeq: "0", activeSeq: "0", held: true }], apps: { tokens: "alice4" }, current: "alice4" }));
        noteArrival(arrival("alice4", "home"));
        // FAULT (an arrival of the account counts wherever it arrived): red here.
        expect(await load(ROUND.replace("app=home", "app=tokens"), "alice4", stands)).toEqual({ tookUp: false, ...NOTHING });
    });
    // (ANOTHER ACCOUNT'S arrival at this app is no case of its own: the taking up writes the app as entered as the one
    // who arrived, so the round into the app is as THAT account, and is the arrival's. That `arrivedAt` holds the
    // account as it holds the app: ../arrived-list.test.ts.)
});
