// A ROUND THAT WAS ON ITS WAY WHEN THE DOCK SIGNED ITS ACCOUNT OUT (gofractally/psibase#3409): the last step, which
// posts before anything else of the page runs (last-step.ts `fromVaultPage`), posts nothing for it.
//
// The round began while the account was in: the app's login was made with the key the vault's frame kept, and the tab
// left for the vault's own page with a record that asks nothing more of the page (no key asked for, no login owed).
// "Sign out" was pressed at the dock, in another tab, while it stood there. Back, the page's first module posted the
// session with what the vault's page sealed, asking nothing of this browser's record or of the note of the sign-out:
// the app was entered as the account that had signed out, with no log-in.
//
// The page's first module is loaded as a browser loads it, at the address the tab is back at, with the tab's record
// where main.ts keeps it, this browser's record where the pages keep it, and the note as the frame under the dock's
// page writes it. A post is a form's `submit`, recorded. Then what the page does next with a record that was left for
// it, by the functions it calls: the notes taken up (../left-list.ts `takeUpLeft`, with device.ts's own doors) and the
// return read (enter.ts `refusedReturn`, asked of device.ts `signedOutHere`). main.ts's own lines around them are
// under no test here: its "no key came" branch, and what it does with the apps the take-up answers.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

const SUPERVISOR = "https://supervisor.net.test:8443";
const APP = "https://tokens.net.test:8443";
const BACK = `${SUPERVISOR}/sign-in.html?app=tokens&path=%2Fpay`;
/** The tab is back from the vault's own page, with a grant for the app's pages sealed in the fragment. */
const RETURN = `${BACK}&vg=1#vg=AbC-_09.s1`;
const DEVICE = "psibase.accounts.v1";
const HAND_OVER = "psibase.sign-in.hand-over.v1";
const setURL = (url: string) => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(url);

const listed = (name: string, more: object = {}) => ({ name, ownerSeq: "0", activeSeq: "0", held: true, ...more });
/** This browser's record: alice and bob, each with its key, and the app of the round entered as alice. */
const keep = (alice: object = {}, bob: object = {}) =>
    window.localStorage.setItem(DEVICE, JSON.stringify({ accounts: [listed("alice", alice), listed("bob", bob)], current: "alice", apps: { tokens: "alice" } }));
const record = () => JSON.parse(window.localStorage.getItem(DEVICE)!) as { accounts: { name: string; signedOut?: boolean }[]; apps: Record<string, string> };
/** The tab's record of the round, as main.ts keeps it before the visitor leaves for the vault's own page (last-step.ts `HandOver`): nothing more is asked of the page. */
const round = (over: Record<string, unknown> = {}) => ({
    token: "t0",
    exp: 2_000_000_000,
    visitorOnly: true,
    app: "tokens",
    path: "/pay",
    at: Date.now(),
    action: `${APP}/common/enter`,
    entering: true,
    back: BACK,
    account: "alice",
    ...over,
});
/** The notes of this host (../left-list.ts), as a script of the supervisor's origin reads and writes them. */
const notes = async () => {
    setURL(`${SUPERVISOR}/`);
    vi.resetModules();
    return import("../left-list");
};

/** THE TAB IS BACK: the page's first module, loaded at the address of the return with the tab's record `kept`. What it posted and to where, whether it says the load has left for the app, and whether the tab's record is still there. */
const back = async (kept: object) => {
    vi.resetModules();
    setURL(RETURN);
    window.sessionStorage.setItem(HAND_OVER, JSON.stringify(kept));
    const posted: { to: string | null; token: string | undefined }[] = [];
    const submit = vi.spyOn(HTMLFormElement.prototype, "submit").mockImplementation(function (this: HTMLFormElement) {
        posted.push({ to: this.getAttribute("action"), token: this.querySelector<HTMLInputElement>('input[name="token"]')?.value });
    });
    const { submitting } = await import("./last-step");
    submit.mockRestore();
    return { posted, submitting, recordLeft: window.sessionStorage.getItem(HAND_OVER) !== null };
};
/**
 * WHAT THE PAGE DOES NEXT WITH A RECORD THAT WAS LEFT FOR IT (main.ts `begin`, then `resumeHandOver`): the notes are
 * taken up into this browser's record, and the return is read. Answers what the return is read as (nothing: it is
 * read as it stands, and the round is completed), with the apps whose sessions the page then ends.
 */
const thenThePage = async () => {
    const { takeUpLeft } = await import("../left-list");
    const { appsEnteredAs, markSignedOut, rememberChoice, signedOutHere } = await import("./device");
    const { readReturn, refusedReturn } = await import("./enter");
    const ended = takeUpLeft({ entered: appsEnteredAs, leave: (app) => rememberChoice(app, undefined), mark: (account) => markSignedOut(account, true) });
    const read = refusedReturn({ href: window.location.href, kept: window.sessionStorage.getItem(HAND_OVER), now: Date.now() }, signedOutHere);
    return { ended, readAs: read && { ...readReturn(read.href), loginOwed: (JSON.parse(read.kept) as { loginOwed?: unknown }).loginOwed } };
};
/** A return read as ONE THAT BROUGHT NO KEY, WITH THE LOGIN OWED: nothing sealed is taken from the address, and main.ts's own branch for it posts nothing and shows the account's log-in. */
const REFUSED = { here: BACK, sealed: undefined, carried: undefined, error: null, loginOwed: true };
const POSTED = { posted: [{ to: `${APP}/common/enter#grant=AbC-_09.s1`, token: "t0" }], submitting: true, recordLeft: false };
const NOT_POSTED = { posted: [], submitting: false, recordLeft: true };

beforeEach(async () => {
    window.localStorage.clear();
    window.sessionStorage.clear();
    (await notes()).takeSignedOut();
    keep();
});
afterEach(() => vi.restoreAllMocks());

describe("BACK FROM THE VAULT'S OWN PAGE WITH A ROUND THAT ASKS NOTHING MORE OF THE PAGE (last-step.ts `fromVaultPage`)", () => {
    it("the round's account is in: the session is posted at once to the app's entering page, with what the vault's page sealed, as before", async () => {
        expect(await back(round())).toEqual(POSTED);
    });

    it("THE DOCK SIGNED THE ACCOUNT OUT WHILE THE TAB WAS AWAY, AND ONLY THE NOTE SAYS SO (the frame under the dock's page keeps its record apart): NOTHING IS POSTED, the load has not left, and the tab's record is left for the page", async () => {
        (await notes()).noteSignedOut("alice");
        expect(await back(round())).toEqual(NOT_POSTED);
    });

    it("AND THE PAGE THEN REFUSES IT: the note is taken up (the account marked, the round's app left in the record and answered as one whose session is to be ended), and the return is read as one that brought no key, with the login owed", async () => {
        (await notes()).noteSignedOut("alice");
        await back(round());
        expect({ ...(await thenThePage()), record: record() }).toEqual({
            ended: ["tokens"],
            readAs: REFUSED,
            record: { accounts: [listed("alice", { signedOut: true }), listed("bob")], current: "alice", apps: { tokens: "" } },
        });
    });

    it("THE RECORD'S MARK AND NO NOTE (a sign-in page that started in another tab meanwhile took the note up): nothing is posted either, and the page refuses it the same", async () => {
        keep({ signedOut: true });
        const first = await back(round());
        expect({ first, then: (await thenThePage()).readAs }).toEqual({ first: NOT_POSTED, then: REFUSED });
    });

    it("ANOTHER ACCOUNT'S NOTE stops no post: the round of the account that is in goes on as before", async () => {
        (await notes()).noteSignedOut("bob");
        expect(await back(round())).toEqual(POSTED);
    });

    it("ANOTHER ACCOUNT'S MARK stops no post", async () => {
        keep({}, { signedOut: true });
        expect(await back(round())).toEqual(POSTED);
    });

    it("a record that names no account is nobody's to ask about: posted as before, whoever is noted or marked", async () => {
        keep({ signedOut: true });
        (await notes()).noteSignedOut("alice");
        expect(await back(round({ account: undefined }))).toEqual(POSTED);
    });
});

describe("the mark as it is read with nothing else of the record's module (device-mark.ts)", () => {
    it("`markedSignedOut`: an entry of that name whose mark is `true`, and nothing else: another name, a mark that is not `true`, an entry or a list that is none", async () => {
        const { markedSignedOut } = await import("./device-mark");
        const accounts = [listed("alice", { signedOut: true }), listed("bob"), listed("carol", { signedOut: "true" }), null, "dave", { signedOut: true }];
        expect(["alice", "bob", "carol", "dave", "erin"].map((name) => markedSignedOut(accounts, name))).toEqual([true, false, false, false, false]);
        expect([undefined, null, "alice", { alice: { signedOut: true } }, 7].map((none) => markedSignedOut(none, "alice"))).toEqual([false, false, false, false, false]);
    });

    it("`dockSignedOut`: by the record's mark, or by the note; a record that cannot be read marks nobody, and the note is still asked", async () => {
        const mark = async () => (await import("./device-mark")).dockSignedOut;
        keep({ signedOut: true });
        expect(["alice", "bob"].map(await mark())).toEqual([true, false]);
        keep();
        (await notes()).noteSignedOut("bob");
        expect(["alice", "bob"].map(await mark())).toEqual([false, true]);
        window.localStorage.setItem(DEVICE, "{not a record");
        expect(["alice", "bob"].map(await mark())).toEqual([false, true]);
    });

    it("`dockSignedOut` READS THE NOTE AND LEAVES IT: it is the sign-in page's to take up, with the apps to leave", async () => {
        (await notes()).noteSignedOut("bob");
        const asked = (await import("./device-mark")).dockSignedOut("bob");
        expect({ asked, left: (await import("../left-list")).takeSignedOut() }).toEqual({ asked: true, left: ["bob"] });
    });
});
