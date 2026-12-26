// THE DOCK'S OWN ROUND THAT CAME WITH THE VAULT'S REQUEST, AND WHAT THE VAULT'S OWN PAGE THEN DOES WITH IT
// (quiet-entry.ts rule 5; gofractally/psibase#3359).
//
// The dock sends the tab to the sign-in page where this device could not sign for the account. In a browser that
// keeps the vault's storage apart the round carries a request of the vault's frame under the dock's pages: the keys
// there are to be placed again, on the vault's own page. That page put its question, "Let <the dock> use <account>?",
// for a grant that was given before and still stands, because the sign-in page left its note only in a round nobody
// pressed for. It leaves it in this round too. WHAT IS HELD HERE is what that comes to:
//   - where ALL OF THE VAULT'S OWN holds, the keys are placed again with no question;
//   - THE THREE CASES THAT STILL GET THE QUESTION, each decided by the vault alone: a vault locked by its holder or a
//     key that went; a sign-out since, which raised the account's epoch; an app never given the account;
//   - and no note at all for a round that is not the dock's own with a request, whatever its address says.
//
// WHAT IS REAL: the sign-in page's rule for leaving the note (quiet-entry.ts `leavesNote`), with the round read from
// the address as the page reads it (key-again.ts `isDockRound`); the mark out of the frame's answer (`noteMark`); the
// address the tab is sent to (enter.ts `vaultPageAddress`); and the vault's own rule and its note, as they are
// (Vault ui enter/again.ts `noteEntered`, `markOf`, `givenAgain`). WHAT IS PLAYED: the node's two routes for the
// note, and what the vault's own page knows by itself (its copy, its record of the grant, the account's epoch).
//
// NOT HELD HERE: the two pages' own lines that hand these rules their facts (sign-in main.ts `submitSession`, Vault
// ui enter/page.ts). Neither page can be loaded in a test; a walk on a node shows them.
import { afterEach, describe, expect, it, vi } from "vitest";

import { type Asked, givenAgain, markOf, noteEntered } from "../../../../Vault/ui/src/enter/again";
import { vaultPageAddress } from "./enter";
import { isDockRound } from "./key-again";
import { type QuietEntry, leavesNote, noteMark } from "./quiet-entry";

const VAULT = "https://vault.psibase.localhost";
const BACK = "https://supervisor.psibase.localhost/sign-in.html";
/** A request as the vault's frame makes one: 111 characters of the URL-safe alphabet. */
const REQUEST = "AQAE" + "aZ09_-".repeat(17) + "aZ09_";

/** The dock's round as the dock makes it (Home ui key-round.ts `roundAddress`), with the vault's request, and without. */
const DOCK_ROUND = `app=home&path=%2F%40tokens%2Fsend&refresh=1&asked=1&why=no-key&enter=${REQUEST}`;
const DOCK_ROUND_NO_REQUEST = "app=home&path=%2F%40tokens%2Fsend&refresh=1&asked=1&why=no-key";

/** The sign-in page's record had the app entered as the account when the round came, in a round that is not quiet; and the same where it had not. */
const entered: QuietEntry = { quiet: false, entered: true };
const notEntered: QuietEntry = { quiet: false, entered: false };

/** What the vault's own page knows by itself where a grant that was given before still stands: its copy whole, its record at the epoch that stands. */
const stands: Omit<Asked, "mark"> = { withoutPasskey: true, given: { epoch: 4 }, epoch: 4 };

/** The node, for the vault's host: the note in transit, taken once; and what the node was asked. */
const node = () => {
    let kept: string | undefined;
    const asked: string[] = [];
    vi.stubGlobal("fetch", async (url: string, init: RequestInit) => {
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
 * ONE ROUND, as far as the two rules decide it. THE SIGN-IN PAGE: where `leavesNote` says so, the vault's frame
 * leaves the note and answers its mark, which goes in the address of the vault's own page and nowhere else. THE
 * VAULT'S OWN PAGE: reads the app, the account and the mark from ITS address, and decides by `givenAgain` with what
 * it knows by itself (`known`).
 * `again`: the keys are placed again with no question (false: the page's question, as ever). `asked`: what the node
 * was asked. `waits`: a note is left with the node, not taken.
 */
const round = async (address: string, record: QuietEntry, known: Omit<Asked, "mark">) => {
    const { asked, waits } = node();
    const query = new URLSearchParams(address);
    const app = query.get("app") ?? "";
    const mark = leavesNote(record, { dock: isDockRound(query, app), withRequest: query.has("enter") }) ? noteMark({ mark: await noteEntered(app, "alice4") }) : undefined;
    const page = new URL(vaultPageAddress(VAULT, query, { account: "alice4", app, back: BACK, entered: mark })).searchParams;
    const again = await givenAgain({ ...known, mark: markOf(page.get("en")) }, page.get("app") ?? "", page.get("account") ?? "");
    return { again, asked, waits: waits() };
};

/** The note was left and taken; the note was left and NOT asked for (it waits); no note was left and none asked for. */
const LEFT_AND_TAKEN = ["PUT /common/transit/entered", "POST /common/transit/entered/take"];
const LEFT_NOT_ASKED = ["PUT /common/transit/entered"];

afterEach(() => {
    vi.unstubAllGlobals();
});

describe("THE DOCK'S OWN ROUND WITH THE VAULT'S REQUEST, where the sign-in page's record had the dock entered as the account", () => {
    it("ALL OF THE VAULT'S OWN HOLDS (its copy needed no passkey, its record says the dock was given the account at the epoch that stands): the note is left, taken for this visit, and the keys are placed again WITH NO QUESTION", async () => {
        expect(await round(DOCK_ROUND, entered, stands)).toEqual({ again: true, asked: LEFT_AND_TAKEN, waits: false });
    });

    it("STILL THE QUESTION: A VAULT LOCKED BY ITS HOLDER, OR A KEY THAT WENT (the vault's own copy needed the passkey in this visit). The note is not even asked for", async () => {
        expect(await round(DOCK_ROUND, entered, { ...stands, withoutPasskey: false })).toEqual({ again: false, asked: LEFT_NOT_ASKED, waits: true });
    });

    it("STILL THE QUESTION: A SIGN-OUT SINCE (the account's epoch was raised, and the vault's record of the grant is behind it). The note is not even asked for", async () => {
        expect(await round(DOCK_ROUND, entered, { ...stands, epoch: 5 })).toEqual({ again: false, asked: LEFT_NOT_ASKED, waits: true });
    });

    it("STILL THE QUESTION: AN APP NEVER GIVEN THE ACCOUNT (the vault has no record of such a grant). The note is not even asked for", async () => {
        expect(await round(DOCK_ROUND, entered, { ...stands, given: undefined })).toEqual({ again: false, asked: LEFT_NOT_ASKED, waits: true });
    });
});

describe("NO NOTE IS LEFT, and the vault's page asks as ever although all of its own holds", () => {
    const NOTHING = { again: false, asked: [], waits: false };

    it("the dock's round WITHOUT the vault's request", async () => {
        expect(await round(DOCK_ROUND_NO_REQUEST, entered, stands)).toEqual(NOTHING);
    });

    it("ANOTHER APP'S round, though its address says all that the dock's says: an address is any page's to write", async () => {
        expect(await round(DOCK_ROUND.replace("app=home", "app=tokens"), entered, stands)).toEqual(NOTHING);
    });

    it("an address for the dock that does not say `asked=1` as the dock's round does", async () => {
        expect([await round(DOCK_ROUND.replace("&asked=1", ""), entered, stands), await round(DOCK_ROUND.replace("asked=1", "asked=true"), entered, stands)]).toEqual([NOTHING, NOTHING]);
    });

    it("the dock's round with the request where the sign-in page's record did NOT have the dock entered as the account", async () => {
        expect(await round(DOCK_ROUND, notEntered, stands)).toEqual(NOTHING);
    });
});

describe("A ROUND NOBODY PRESSED FOR is as it was (gofractally/psibase#3208)", () => {
    it("into an app the record has entered as the account: the note is left and the keys are placed again; where the record has not, nothing", async () => {
        const quiet = `app=tokens&path=%2F&quiet=1&enter=${REQUEST}`;
        expect([await round(quiet, { quiet: true, entered: true }, stands), await round(quiet, { quiet: true, entered: false }, stands)]).toEqual([
            { again: true, asked: LEFT_AND_TAKEN, waits: false },
            { again: false, asked: [], waits: false },
        ]);
    });
});
