// The press on the sign-in page's log-out question (leave-press.ts): what it asks of the page, in which order, and
// what it leaves in this browser.
//
// WHAT IS REAL in the rows for the dock: the sign-out itself (../host/sign-out.ts `signOutOf`), this host's notes
// (../left-list.ts), the sign-in pages' record and its readers (device.ts), and the words of a chooser's row
// (chooser-row.ts). WHAT IS STOOD IN: the page's key store (who each app is entered as, and its logout), the apps'
// hosts (the drop of a session) and the vault's forget: doors that write down what they are asked. The browser's
// cookies are one jar of this file's, as in device-mark.test.ts.
import { afterAll, afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

import { noteArrival, takeUpArrivals } from "../arrived-list";
import { askerLeft, noteLeftByPress, notedSignedOut, takeKeyStands, takeLeft } from "../left-list";
import { chooserRow } from "./chooser-row";
import { accountsAsDrawn, keyStandsAccounts, rememberChoice } from "./device";
import { type LeaveAt, type LeaveDoors, isPersons, leavePress, notDoneWords, signOutWords } from "./leave-press";

const MINE = "https://supervisor.net.test";
const at = (app: string) => `https://${app}.net.test`;
/** An app that is not the dock, at its own origin. */
const WALLET: LeaveAt = { app: "wallet", origin: at("wallet") };

/**
 * The page's doors, each writing down what it is asked. The two that answer later also write down when they have
 * answered, a turn after they were asked: a press that does not wait for one writes its next line first. `fails`: what
 * each of those two rejects with, where it does.
 */
const page = (fails: { logout?: unknown; drop?: unknown } = {}) => {
    const asked: string[] = [];
    const warned: unknown[] = [];
    const answers = async (name: string, failure: unknown) => {
        await Promise.resolve();
        asked.push(`${name} answered`);
        if (failure !== undefined) throw failure;
    };
    const doors: LeaveDoors = {
        logout: (app) => {
            asked.push(`logout ${app}`);
            return answers("logout", fails.logout);
        },
        drop: (origin) => {
            asked.push(`drop ${origin}`);
            return answers("drop", fails.drop);
        },
        leave: (app) => void asked.push(`leave ${app}`),
        note: (app) => void asked.push(`note ${app}`),
        warn: (...said) => void warned.push(...said),
        entered: async (app) => void asked.push(`entered ${app}`),
        forget: async (account) => void asked.push(`forget ${account}`),
    };
    return { doors, asked, warned };
};

/** The press at `at` over `told`'s doors: how it ended ("done", or what it rejected with), what was asked, and what went to the console. */
const pressed = async (where: LeaveAt, told: ReturnType<typeof page>) => {
    const ended = await leavePress(where, told.doors, MINE).then(
        () => "done",
        (e: unknown) => e,
    );
    return { ended, asked: told.asked, warned: told.warned };
};

/** The four, as they are asked for the wallet where each waits for the one before it. */
const FOUR = ["logout wallet", "logout answered", "drop https://wallet.net.test", "drop answered", "leave wallet", "note wallet"];

describe('the press of "Log out" for an app that is not the dock', () => {
    it("asks four things, each once the one before it answered: the key store's logout for the app, the host's drop at the app's origin, the record, the note", async () => {
        expect(await pressed(WALLET, page())).toEqual({ ended: "done", asked: FOUR, warned: [] });
    });

    it("a key store that rejects: what it said goes to the console once, and the other three are asked all the same", async () => {
        const refusal = new Error("the plugins did not log the app out");
        expect(await pressed(WALLET, page({ logout: refusal }))).toEqual({ ended: "done", asked: FOUR, warned: [refusal] });
    });

    it("a host that rejects: what it said goes to the console once, and the record and the note are asked all the same", async () => {
        const kept = new Error("the app's host kept its session (500)");
        expect(await pressed(WALLET, page({ drop: kept }))).toEqual({ ended: "done", asked: FOUR, warned: [kept] });
    });

    it("both reject: each is said, in the order they were asked, and the record and the note are asked all the same", async () => {
        const refusal = new Error("the plugins did not log the app out");
        const kept = new Error("the app's host kept its session (500)");
        expect(await pressed(WALLET, page({ logout: refusal, drop: kept }))).toEqual({ ended: "done", asked: FOUR, warned: [refusal, kept] });
    });
});

// ------------------------------------------------------------------------------------------------- one browser

const KEY = "psibase.accounts.v1";
const keep = (record: unknown) => window.localStorage.setItem(KEY, JSON.stringify(record));
const kept = () => JSON.parse(window.localStorage.getItem(KEY) ?? "null");
/** An account as the sign-in pages list one. */
const listed = (name: string, more: object = {}) => ({ name, ownerSeq: "0", activeSeq: "0", held: true, ...more });
/** alice and bob on this browser, alice in front: the dock and the wallet are open as alice, another app as bob. */
const BOTH = { current: "alice", accounts: [listed("alice"), listed("bob")], apps: { home: "alice", wallet: "alice", tokens: "bob" } };
/** The dock, open as alice by the page's record. */
const DOCK: LeaveAt = { app: "home", origin: at("home"), who: "alice" };

const jar = new Map<string, string>();
const top = Object.getOwnPropertyDescriptor(window, "top");

beforeAll(() => {
    Object.defineProperty(document, "cookie", {
        configurable: true,
        get: () => [...jar].map(([name, value]) => `${name}=${value}`).join("; "),
        set: (line: string) => {
            const [pair, ...attributes] = line.split("; ");
            const cut = pair.indexOf("=");
            if (attributes.includes("Max-Age=0")) jar.delete(pair.slice(0, cut));
            else jar.set(pair.slice(0, cut), pair.slice(cut + 1));
        },
    });
    // (The sign-out says to the console what was not done; the rows read what it left.)
    vi.spyOn(console, "warn").mockImplementation(() => undefined);
});
afterAll(() => {
    delete (document as unknown as { cookie?: string }).cookie;
    vi.restoreAllMocks();
});
beforeEach(() => {
    jar.clear();
    window.localStorage.clear();
    // (A sign-in page is a document of its own: the top of its tab.)
    Object.defineProperty(window, "top", { configurable: true, value: window });
});
afterEach(() => {
    if (top) Object.defineProperty(window, "top", top);
    else delete (window as unknown as { top?: unknown }).top;
});

/**
 * A sign-in page's doors in that browser. The record and the note are the page's own, as main.ts gives them. The key
 * store (`users`: who it has each app entered as; a logout takes the app's entry away), the hosts and the vault
 * write down what they are asked; `fails`: what the key store's logout, a host's drop or the vault's forget rejects
 * with, where it does; `keeps`: the one origin whose host keeps its session; `unread`: the one app of which the key
 * store's record cannot be read.
 */
const browser = (
    fails: { logout?: unknown; drop?: unknown; forget?: unknown; keeps?: string; unread?: string } = {},
    users: Record<string, string> = { home: "alice", wallet: "alice", tokens: "bob", supervisor: "alice" },
) => {
    const asked: string[] = [];
    const store = new Map(Object.entries(users));
    const doors: LeaveDoors = {
        logout: async (app) => {
            asked.push(`logout ${app}`);
            if (fails.logout !== undefined) throw fails.logout;
            store.delete(app);
        },
        drop: async (origin) => {
            asked.push(`drop ${origin}`);
            if (fails.drop !== undefined) throw fails.drop;
            if (origin === fails.keeps) throw new Error("the app's host kept its session (500)");
        },
        leave: (app) => rememberChoice(app, undefined),
        note: noteLeftByPress,
        warn: () => undefined,
        entered: async (app) => {
            asked.push(`entered ${app}`);
            if (app === fails.unread) throw new Error("who the app is entered as could not be read");
            return store.get(app);
        },
        forget: async (account) => {
            asked.push(`forget ${account}`);
            if (fails.forget !== undefined) throw fails.forget;
        },
    };
    return { doors, asked };
};

/** What the record says after a press: which account each app is open as, and what each account's row of the chooser reads. */
const recorded = () => ({ apps: kept().apps, rows: accountsAsDrawn().map((entry) => chooserRow(entry).label) });
/**
 * What this host's notes say after a press, other than of the dock: who is noted as signed out, which apps are still
 * noted as left, and whose key is named as still kept (in the record's list, and in the note).
 */
const noted = () => ({ out: ["alice", "bob"].filter(notedSignedOut), left: takeLeft(), stands: { record: keyStandsAccounts(), note: takeKeyStands() } });

/** What the key store, the hosts and the vault are asked where the dock is open as alice and all of it is done. */
const WHOLE = [
    "logout home",
    "drop https://home.net.test",
    "forget alice",
    "entered wallet",
    "logout wallet",
    "drop https://wallet.net.test",
    "entered supervisor",
    "logout supervisor",
    "drop https://supervisor.net.test",
];
/** And what the record then says. */
const SIGNED_OUT = { apps: { home: "", wallet: "", tokens: "bob" }, rows: ["Log in as alice", "Continue as bob"] };

describe("the press for the dock, open as alice; the wallet is open as alice too, another app as bob", () => {
    const press = async () => {
        keep(BOTH);
        const told = browser();
        const answered = await leavePress(DOCK, told.doors, MINE);
        return { answered, asked: told.asked };
    };

    it("asks the key store and the dock's host first, then the vault to forget alice and nobody else, then ends alice's session at the wallet and at this host; bob's app is not asked about", async () => {
        expect((await press()).asked).toEqual(WHOLE);
    });

    it("the record: alice is signed out and bob is not; the dock and the wallet are left, bob's app is his; alice's row reads \"Log in as alice\", bob's \"Continue as bob\"", async () => {
        await press();
        expect(recorded()).toEqual(SIGNED_OUT);
    });

    it("the dock is noted as left", async () => {
        await press();
        expect(askerLeft("home")).toBe(true);
    });

    it("alice is noted as signed out and bob is not; no app stays noted as left, and nobody's key is named as still kept", async () => {
        await press();
        expect(noted()).toEqual({ out: ["alice"], left: [], stands: { record: [], note: [] } });
    });

    it("what is noted of alice's arrivals is dropped, at the dock and at another app; bob's arrival at an app of his stays, and is what a sign-in page then takes up", async () => {
        noteArrival({ app: "home", account: "alice", credentialId: "" });
        noteArrival({ app: "chat", account: "alice", credentialId: "" });
        noteArrival({ app: "files", account: "bob", credentialId: "" });
        await press();
        takeUpArrivals();
        expect(kept().apps).toEqual({ ...SIGNED_OUT.apps, files: "bob" });
    });

    it("answers that it is done", async () => {
        expect((await press()).answered).toBe("done");
    });

    it("THE ACCOUNT THE QUESTION NAMED IS THE ONE THAT LEAVES, also where the record has no entry for the dock (it is then open as whoever is in front): the same is asked, and the same rows read", async () => {
        keep({ ...BOTH, apps: { wallet: "alice", tokens: "bob" } });
        const told = browser();
        await leavePress(DOCK, told.doors, MINE);
        expect({ asked: told.asked, ...recorded() }).toEqual({ asked: WHOLE, ...SIGNED_OUT });
    });

    it("AN APP THE KEY STORE HAS ENTERED AS BOB IS LEFT AS IT IS, whatever the record says of it; one it knows nobody at is not logged out, and its host is told to drop its session all the same", async () => {
        keep(BOTH);
        const told = browser({}, { home: "alice", wallet: "bob", tokens: "bob" });
        const answered = await leavePress(DOCK, told.doors, MINE);
        expect({ answered, asked: told.asked }).toEqual({
            answered: "done",
            asked: ["logout home", "drop https://home.net.test", "forget alice", "entered wallet", "entered supervisor", "drop https://supervisor.net.test"],
        });
    });
});

describe("the press for the dock, open as alice, where a part of it is not done", () => {
    it("THE VAULT DOES NOT SAY IT FORGOT ALICE'S KEY: the answer is that it is not finished, alice is named as one whose key is still kept, and all the rest is done", async () => {
        keep(BOTH);
        const told = browser({ forget: new Error("the vault did not answer") });
        const answered = await leavePress(DOCK, told.doors, MINE);
        expect({ answered, asked: told.asked, ...recorded(), dock: askerLeft("home"), ...noted() }).toEqual({
            answered: "unfinished",
            asked: WHOLE,
            ...SIGNED_OUT,
            dock: true,
            out: ["alice"],
            left: [],
            stands: { record: ["alice"], note: ["alice"] },
        });
    });

    it("THE WALLET'S HOST KEEPS ITS SESSION: the answer is that it is not finished, the wallet stays noted as left, and all the rest is done", async () => {
        keep(BOTH);
        const told = browser({ keeps: at("wallet") });
        const answered = await leavePress(DOCK, told.doors, MINE);
        expect({ answered, asked: told.asked, ...recorded(), dock: askerLeft("home"), ...noted() }).toEqual({
            answered: "unfinished",
            asked: WHOLE,
            ...SIGNED_OUT,
            dock: true,
            out: ["alice"],
            left: ["wallet"],
            stands: { record: [], note: [] },
        });
    });

    it("WHO THE WALLET IS ENTERED AS CANNOT BE READ: the same; it is not logged out and its host is not asked, and this host's session is ended all the same", async () => {
        keep(BOTH);
        const told = browser({ unread: "wallet" });
        const answered = await leavePress(DOCK, told.doors, MINE);
        expect({ answered, asked: told.asked, ...recorded(), ...noted() }).toEqual({
            answered: "unfinished",
            asked: ["logout home", "drop https://home.net.test", "forget alice", "entered wallet", "entered supervisor", "logout supervisor", "drop https://supervisor.net.test"],
            ...SIGNED_OUT,
            out: ["alice"],
            left: ["wallet"],
            stands: { record: [], note: [] },
        });
    });

    it("THE KEY STORE REJECTS: the answer is that nothing is done; the dock's host and the vault are not asked, nothing is recorded and nothing is noted", async () => {
        keep(BOTH);
        const told = browser({ logout: new Error("the plugins did not log the app out") });
        const answered = await leavePress(DOCK, told.doors, MINE);
        expect({ answered, asked: told.asked, record: kept(), dock: askerLeft("home"), ...noted() }).toEqual({
            answered: "not-done",
            asked: ["logout home"],
            record: BOTH,
            dock: false,
            out: [],
            left: [],
            stands: { record: [], note: [] },
        });
    });

    it("THE DOCK'S HOST KEEPS ITS SESSION: the same; the vault is not asked, nothing is recorded and nothing is noted", async () => {
        keep(BOTH);
        const told = browser({ drop: new Error("the app's host kept its session (500)") });
        const answered = await leavePress(DOCK, told.doors, MINE);
        expect({ answered, asked: told.asked, record: kept(), dock: askerLeft("home"), ...noted() }).toEqual({
            answered: "not-done",
            asked: ["logout home", "drop https://home.net.test"],
            record: BOTH,
            dock: false,
            out: [],
            left: [],
            stands: { record: [], note: [] },
        });
    });
});

describe("every other press is an app's log-out: the four, and nothing of an account", () => {
    /** The dock's entry still names alice, whose key this browser no longer holds: by the page's rule the dock is open as nobody. */
    const NOT_HELD = { current: "alice", accounts: [listed("alice", { held: false }), listed("bob")], apps: { home: "alice", tokens: "bob" } };
    const wallet = async () => {
        keep(BOTH);
        const told = browser();
        const answered = await leavePress({ ...WALLET, who: "alice" }, told.doors, MINE);
        return { answered, asked: told.asked };
    };
    const nobody = async () => {
        keep(NOT_HELD);
        const told = browser();
        const answered = await leavePress({ app: "home", origin: at("home") }, told.doors, MINE);
        return { answered, asked: told.asked };
    };

    it("THE WALLET'S, open as alice: its key store's logout and its host's drop, and the record says the wallet was left. The vault is not asked, alice is not signed out, the dock is hers still, nothing is noted", async () => {
        const { asked } = await wallet();
        expect({ asked, ...recorded(), dock: askerLeft("home"), ...noted() }).toEqual({
            asked: ["logout wallet", "drop https://wallet.net.test"],
            apps: { home: "alice", wallet: "", tokens: "bob" },
            rows: ["Continue as alice", "Continue as bob"],
            dock: false,
            out: [],
            left: [],
            stands: { record: [], note: [] },
        });
    });

    it("THE DOCK'S, WITH NOBODY NAMED: the same four for the dock, which is noted as left. The vault is not asked and nobody is signed out", async () => {
        const { asked } = await nobody();
        expect({ asked, ...recorded(), dock: askerLeft("home"), ...noted() }).toEqual({
            asked: ["logout home", "drop https://home.net.test"],
            apps: { home: "", tokens: "bob" },
            rows: ["Continue as alice", "Continue as bob"],
            dock: true,
            out: [],
            left: [],
            stands: { record: [], note: [] },
        });
    });

    it("each answers that it is done", async () => {
        expect([(await wallet()).answered, (await nobody()).answered]).toEqual(["done", "done"]);
    });

    it("which press is the person's sign-out: the dock's, where the page's record names an account for it; no other app's, and not the dock's with nobody, the empty name or what is no account's name", () => {
        expect([DOCK, { ...WALLET, who: "alice" }, { ...DOCK, who: undefined }, { ...DOCK, who: "" }, { ...DOCK, who: "Not A Name" }].map(isPersons)).toEqual([true, false, false, false, false]);
    });
});

describe("the question's words where the press is the person's sign-out", () => {
    it("name the account, say what leaves and what stays, and what brings it back: its passkey, its secret key or its key file", () => {
        const says = "alice is signed out of this browser: Home and every app it is open in. Its keys leave this browser; what it saved here stays.";
        expect((["passkey", "unknown", "key", "key-file"] as const).map((way) => signOutWords("alice", way))).toEqual([
            { title: "Sign out alice?", detail: `${says} Your passkey brings it back.`, go: "Sign out" },
            { title: "Sign out alice?", detail: `${says} Your passkey brings it back.`, go: "Sign out" },
            { title: "Sign out alice?", detail: `${says} Its secret key brings it back.`, go: "Sign out" },
            { title: "Sign out alice?", detail: `${says} Its key file brings it back.`, go: "Sign out" },
        ]);
    });

    it("and where nothing of it was done, the page says that the browser is not signed out yet and where the account still is", () => {
        expect(notDoneWords("alice", "home.net.test")).toBe("This browser is not signed out yet: alice is still signed in to home.net.test.");
    });
});
