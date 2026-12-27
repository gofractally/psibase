// THE CHOOSER'S ROWS AS THE PAGE DRAWS AND PRESSES THEM (account.ts `runAccountStep`), for an account the dock signed
// out (gofractally/psibase#3409): such an account is in again only by its own log-in, which is its passkey, its secret
// key typed, or its key file, by this browser's record of it.
//
// The step is run as the page runs it, at its address and over the page's own markup (sign-in.html), with this
// browser's record where the pages keep it. The page around the step (main.ts, `PageContext`), the vault's frame and
// the plugins are stand-ins that record what they were asked; the node answers nothing (the accounts' check then
// leaves every entry as it is). A press is a click on the button the step drew. Nothing is waited for by the clock.
import { readFileSync } from "node:fs";
import { resolve } from "node:path";

import { afterEach, beforeAll, beforeEach, describe, expect, it, vi } from "vitest";

/** What the vault's frame was asked (its ops), and the accounts the plugins say the app was entered as before. */
const seen = vi.hoisted(() => ({ vault: [] as string[], connected: [] as string[] }));
vi.mock("../vault-client", () => ({
    shareVaultFrame: () => undefined,
    warmVault: () => undefined,
    vaultRequest: async (_service: string, _account: string, request: { op: string }) => {
        seen.vault.push(request.op);
        return { ok: true, value: {} };
    },
}));
vi.mock("./in-dock", () => ({
    leave: () => undefined,
    topAddress: () => new URL(window.location.href),
}));
vi.mock("@psibase/common-lib", async (original) => ({
    ...(await original<typeof import("@psibase/common-lib")>()),
    getSupervisor: () => ({ functionCall: async (call: { method: string }) => (call.method === "getConnectedAccounts" ? seen.connected : undefined) }),
}));

import type { PageContext } from "./context";

const DEVICE = "psibase.accounts.v1";
/** Ids as the vault says them (base64url): a passkey's own, and what stands in for a typed secret key. */
const PASSKEY = "cGFzc2tleS1pZA";
const STAND_IN = "c3RhbmQtaW4taWQ";
const listed = (name: string, more: object = {}) => ({ name, ownerSeq: "0", activeSeq: "0", held: true, ...more });
/** The three kinds: a passkey account, one that signs in here with its secret key, and one whose key was brought in from a key file. */
const PAT = listed("pat", { credentialId: PASSKEY });
const KAY = listed("kay", { credentialId: STAND_IN, byKey: true });
const KIT = listed("kit", { source: "imported" });
const out = <E extends object>(entry: E) => ({ ...entry, signedOut: true });
const keep = (accounts: { name: string }[], more: object = {}) => window.localStorage.setItem(DEVICE, JSON.stringify({ accounts, current: accounts[0]?.name, apps: {}, ...more }));
/** THE DOCK SIGNS `name` OUT while the page stands: this browser's record marks it, as the frame under the dock's page writes it (host/sign-out.ts `leftIn`). */
const signOut = (name: string) => {
    const record = JSON.parse(window.localStorage.getItem(DEVICE)!) as { accounts: { name: string }[] };
    window.localStorage.setItem(DEVICE, JSON.stringify({ ...record, accounts: record.accounts.map((a) => (a.name === name ? out(a) : a)) }));
};

/** The page's own markup, without its scripts. */
const BODY = readFileSync(resolve(import.meta.dirname, "../../sign-in.html"), "utf8")
    .replace(/^[\s\S]*<body[^>]*>/, "")
    .replace(/<\/body>[\s\S]*$/, "")
    .replace(/<script[\s\S]*?<\/script>/g, "");

/** What the step asked of the page around it. */
let did: string[] = [];
/** As the page shows a view: that one, and no other. */
const show = (view: string) => {
    for (const each of document.querySelectorAll<HTMLElement>(".si-view")) each.hidden = each.id !== `view-${view}`;
};
/** The page around the step. `app`: the app the visitor is on the way to. `quiet`: what the page says of its round (main.ts `isQuiet`). */
const context = (app: string, quiet: boolean): PageContext => ({
    session: { token: "t", guest: "g", exp: Math.floor(Date.now() / 1000) + 3600, publicKey: "30", credentialId: PASSKEY },
    app,
    path: "/",
    rootName: "net.test",
    net: { siblingOrigin: (service) => `https://${service}.net.test`, token: "t" },
    $: <T extends HTMLElement>(id: string) => document.getElementById(id) as T,
    show,
    // (While the page works, its "working" view stands in the step's place.)
    working: () => show("working"),
    unlock: async () => {
        did.push("passkey asked for");
        throw new Error("no passkey in this test");
    },
    carried: () => undefined,
    enterApp: async (account) => void did.push(`app entered as ${account}`),
    signupOptions: async () => [],
    isCancelled: () => false,
    logIn: async (account, other) => void did.push(`log in ${account}${other ? ", with its secret key" : ""}`),
    go: (step, extra) => void did.push(`go ${step} ${JSON.stringify(extra ?? {})}`),
    listed: () => undefined,
    quiet: () => quiet,
});

const at = (more = "", app = "tokens") => (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`https://supervisor.net.test/sign-in.html?step=account&app=${app}&path=%2F${more}`);
/** The accounts step, loaded at its address (`more`: the rest of it; `app`: the app it is for; `quiet`: the page's word of its round) and run to where it stands. */
const run = async (more = "", app = "tokens", quiet = false) => {
    at(more, app);
    document.body.innerHTML = BODY;
    vi.resetModules();
    const { runAccountStep } = await import("./account");
    await runAccountStep(context(app, quiet));
};
/** THE NOTES OF THIS HOST (../left-list.ts), as the page's own scripts read and write them: the frame under the dock's page notes a sign-out there. */
const notes = () => import("../left-list");
const rows = () => Array.from(document.querySelectorAll<HTMLButtonElement>("#acct-list button"));
const labels = () => rows().map((row) => row.textContent);
/** The press is over: the page was asked for something, or the step stands on a screen of its own again. */
const settled = () => did.length > 0 || !document.getElementById("view-account")!.hidden;
/**
 * A press of the row that reads `label`, and everything the press starts, to its end. (A row that is not there is not
 * pressed, and a press that never ends is not waited for beyond the runner's own patience: what the test then holds
 * of the page says so at its own line.)
 */
const press = async (label: string) => {
    rows()
        .find((each) => each.textContent === label)
        ?.click();
    await vi.waitFor(() => expect(settled()).toBe(true)).catch(() => undefined);
};
/** The form for a key file, as it stands: its title, whose key the name's field says it is, and where the caret is. */
const form = () => ({
    title: document.getElementById("acct-title")!.textContent,
    name: (document.getElementById("import-for") as HTMLInputElement | null)?.value,
    focus: document.activeElement?.id,
});

// THE STEP AND ALL IT IMPORTS ARE LOADED ONCE BEFORE THE FIRST TEST. Each test loads the step anew (`run`), and the
// first load is the one that reads and prepares every file: on a busy machine that alone took the first test to the
// runner's five seconds (seen once, at a load of 98). Loaded here, it is on no test's clock.
beforeAll(async () => {
    at();
    await import("./account");
});
beforeEach(async () => {
    window.localStorage.clear();
    window.sessionStorage.clear();
    at();
    (await notes()).takeSignedOut();
    did = [];
    seen.vault.length = 0;
    seen.connected = [];
    vi.stubGlobal("fetch", async () => {
        throw new Error("the node answers nothing in this test");
    });
});
afterEach(() => vi.unstubAllGlobals());

describe("THE ROWS OF ACCOUNTS THE DOCK SIGNED OUT, one of each kind, drawn by the page", () => {
    beforeEach(() => keep([out(PAT), out(KAY), out(KIT)]));

    it("each says its own way back in", async () => {
        await run();
        expect(labels()).toEqual(["Log in as pat", "Log in as kay with a secret key", "Log in as kit with a key file", "Log in to another account"]);
    });

    it("the passkey account's press: its log-in, with the passkey", async () => {
        await run();
        await press("Log in as pat");
        expect(did).toEqual(["log in pat"]);
    });

    it("the key account's press: its log-in, with the secret key in the passkey's place", async () => {
        await run();
        await press("Log in as kay with a secret key");
        expect(did).toEqual(["log in kay, with its secret key"]);
    });

    it("THE KEY-FILE ACCOUNT'S PRESS: THE FORM FOR A KEY FILE, WITH ITS NAME FILLED IN AND THE KEY'S FIELD READY. Nothing is asked of the page around it (no log-in, no passkey, no app entered) and nothing of the vault", async () => {
        await run();
        await press("Log in as kit with a key file");
        expect({ form: form(), did, vault: seen.vault }).toEqual({ form: { title: "Import an account with its key", name: "kit", focus: "import-key" }, did: [], vault: [] });
    });
});

describe("A ROW DRAWN WHILE THE ACCOUNT WAS IN, AND PRESSED AFTER THE DOCK SIGNED IT OUT, does what the row drawn now does (device.ts `inHere`)", () => {
    it("a passkey account: its log-in. The app is NOT entered, and the vault is not told that the account was chosen for it", async () => {
        keep([PAT]);
        await run();
        signOut("pat");
        await press("Continue as pat");
        expect({ did, vault: seen.vault }).toEqual({ did: ["log in pat"], vault: [] });
    });

    it("an account that signs in here with its secret key: its log-in with the key", async () => {
        keep([KAY]);
        await run();
        signOut("kay");
        await press("Continue as kay");
        expect({ did, vault: seen.vault }).toEqual({ did: ["log in kay, with its secret key"], vault: [] });
    });

    it("a key-file account: the form for its key file, with its name filled in", async () => {
        keep([KIT]);
        await run();
        signOut("kit");
        await press("Continue as kit");
        expect({ form: form(), did, vault: seen.vault }).toEqual({ form: { title: "Import an account with its key", name: "kit", focus: "import-key" }, did: [], vault: [] });
    });

    it("AN ACCOUNT THAT IS STILL IN is entered as before, and the vault is told it was chosen for the app", async () => {
        keep([PAT]);
        await run();
        await press("Continue as pat");
        expect({ did, vault: seen.vault }).toEqual({ did: ["app entered as pat"], vault: ["pk/chosen"] });
    });

    // (The frame under the dock's page keeps its record apart from this page's: the sign-out is in no record this page
    // reads, and the note of it is the dock's word here. ../left-list.ts `notedSignedOut`.)
    it("SIGNED OUT WHERE THIS PAGE'S RECORD COULD NOT BE WRITTEN, the note of it standing: the row's press is the account's log-in all the same. The app is NOT entered, the vault is not told, and the note is left for the sign-in page that starts next", async () => {
        keep([PAT, KAY]);
        await run();
        (await notes()).noteSignedOut("pat");
        await press("Continue as pat");
        expect({ did, vault: seen.vault, noted: (await notes()).takeSignedOut() }).toEqual({ did: ["log in pat"], vault: [], noted: ["pat"] });
    });

    it("the note of ANOTHER account's sign-out: the account that is in is entered as before", async () => {
        keep([PAT, KAY]);
        await run();
        (await notes()).noteSignedOut("kay");
        await press("Continue as pat");
        expect({ did, vault: seen.vault }).toEqual({ did: ["app entered as pat"], vault: ["pk/chosen"] });
    });
});

// gofractally/psibase#3452. Somebody signed out of the dock in this browser, and the note of this host that the dock was
// left stands (../left-list.ts `noteAskerLeft`). ANOTHER ACCOUNT OF THE BROWSER THAT IS STILL IN has "Continue as", and
// its press for the dock is the person's own doing: the note is dropped AT THE PRESS, by the page's one door for a
// choice (passkey.ts `personChose`, which is real here over the real note; the vault's frame is the stand-in above).
// The dock's page names the account before the frame under it has entered, and a tab that left then never reached the
// frame's own drop.
describe("\"CONTINUE AS\" PRESSED FOR THE DOCK IN A BROWSER THAT HAD LEFT IT: the standing note that the dock was left", () => {
    /** The dock was left in this browser; the step is run for the dock, in a round the page says is `quiet` or not; the row of pat, who is in, is pressed. */
    const pressedForDock = async (quiet: boolean) => {
        keep([PAT]);
        (await notes()).noteAskerLeft("home");
        await run("", "home", quiet);
        await press("Continue as pat");
        return { did, vault: seen.vault, stands: (await notes()).askerLeft("home") };
    };
    afterEach(async () => (await notes()).forgetAskerLeft("home"));

    it("the note is dropped at the press; the vault is told of the choice and the dock is entered, as for any app", async () => {
        // RED BEFORE THE MEND: the note stood.
        // FAULT (the page's door is wired with no dropper): red here.
        expect(await pressedForDock(false)).toEqual({ did: ["app entered as pat"], vault: ["pk/chosen"], stands: false });
    });

    it("IN A ROUND THE PAGE SAYS IS QUIET the note stands: the step hands the door the page's own word of the round", async () => {
        // FAULT (the step hands the door "not quiet", whatever the page says): red here.
        expect(await pressedForDock(true)).toEqual({ did: ["app entered as pat"], vault: ["pk/chosen"], stands: true });
    });
});

// A ROW SAYS WHAT ITS PRESS DOES, ALSO WHERE ONLY THE NOTE KNOWS OF THE SIGN-OUT (device.ts `accountsAsDrawn`): on a page
// that takes no note up (one in the dock's frame; one that was open before the sign-out), the record has no mark, and
// the row read "Continue as <name>" while its press was the account's log-in.
describe("THE ROWS WHERE THE DOCK'S SIGN-OUT IS IN NO RECORD THIS PAGE READS, the note of it standing: drawn as signed out, by the note", () => {
    /** The small link under the rows: its words, or nothing where it is not offered. */
    const link = () => (document.getElementById("acct-other")!.hidden ? undefined : document.getElementById("acct-other-way")!.textContent);
    const record = () => window.localStorage.getItem(DEVICE);

    it("A PAGE THAT STARTS WITH THE NOTE STANDING: each row says its own way back in, in the words of its kind, and the small link for the other way is offered. The record is not written and the note is left", async () => {
        keep([PAT, KAY, KIT]);
        const before = record();
        at();
        for (const name of ["pat", "kay", "kit"]) (await notes()).noteSignedOut(name);
        await run();
        expect({ rows: labels(), link: link(), record: record(), noted: (await notes()).takeSignedOut() }).toEqual({
            rows: ["Log in as pat", "Log in as kay with a secret key", "Log in as kit with a key file", "Log in to another account"],
            link: "Other options",
            record: before,
            noted: ["pat", "kay", "kit"],
        });
    });

    for (const [row, does] of [
        ["Log in as pat", { did: ["log in pat"], form: undefined }],
        ["Log in as kay with a secret key", { did: ["log in kay, with its secret key"], form: undefined }],
        ["Log in as kit with a key file", { did: [], form: "kit" }],
    ] as const) {
        it(`THE PRESS OF "${row}" IS THAT LOG-IN: the app is not entered and the vault is told nothing`, async () => {
            keep([PAT, KAY, KIT]);
            at();
            for (const name of ["pat", "kay", "kit"]) (await notes()).noteSignedOut(name);
            await run();
            await press(row);
            expect({ did, form: form().name, vault: seen.vault }).toEqual({ ...does, vault: [] });
        });
    }

    it("A PAGE OPEN FROM BEFORE THE SIGN-OUT, ITS ROWS DRAWN ANEW (the small link pressed twice): the row that read \"Continue as pat\" reads \"Log in as pat\", and its press is the log-in", async () => {
        keep([PAT, out(KAY)]);
        await run();
        const drawn = labels();
        (await notes()).noteSignedOut("pat");
        for (const _press of [1, 2]) document.getElementById("acct-other-way")!.click();
        const anew = labels();
        await press("Log in as pat");
        expect({ drawn, anew, did, vault: seen.vault }).toEqual({
            drawn: ["Continue as pat", "Log in as kay with a secret key", "Log in to another account"],
            anew: ["Log in as pat", "Log in as kay with a secret key", "Log in to another account"],
            did: ["log in pat"],
            vault: [],
        });
    });

    it("THE NOTE OF ONE ACCOUNT'S SIGN-OUT CHANGES NO OTHER ROW: the accounts that are in read \"Continue as\", and no link is offered beyond what that one row needs", async () => {
        keep([PAT, KAY, KIT]);
        at();
        (await notes()).noteSignedOut("kit");
        await run();
        expect({ rows: labels(), link: link() }).toEqual({ rows: ["Continue as pat", "Continue as kay", "Log in as kit with a key file", "Log in to another account"], link: undefined });
    });

    it("AN ACCOUNT LISTED WITH NO KEY HERE KEEPS ITS OWN ROW where nothing says it signed out: \"Continue as\", as before", async () => {
        keep([PAT, listed("ned", { held: false })]);
        await run();
        expect({ rows: labels(), link: link() }).toEqual({ rows: ["Continue as pat", "Continue as ned", "Log in to another account"], link: undefined });
    });
});

/** A key file the form takes for none it can use: one protected by a password. (No key is in it.) */
const LOCKED_FILE = "-----BEGIN ENCRYPTED PRIVATE KEY-----\nAAAA\n-----END ENCRYPTED PRIVATE KEY-----";
const LOCKED_SAID = "That key file is protected by a password. Remove the password first.";
/** What the page says above the form ("" where it says nothing). */
const said = () => {
    const notice = document.getElementById("acct-notice")!;
    return notice.hidden ? "" : notice.textContent;
};
/** The person puts `text` in the key's field (and, where given, `name` in the name's) and presses "Import": the press, to where the page says why not. */
const offer = async (text: string, name?: string) => {
    if (name !== undefined) (document.getElementById("import-for") as HTMLInputElement).value = name;
    (document.getElementById("import-key") as HTMLTextAreaElement).value = text;
    document.getElementById("import-go")?.click();
    await vi.waitFor(() => expect(said()).not.toBe("")).catch(() => undefined);
};

describe("A KEY FILE THAT IS REFUSED: the form is back for the account it was for, the reason said above it", () => {
    it("ON THE FORM A ROW'S PRESS OPENED: the row's name is filled in again and the key's field is ready, as after the press", async () => {
        keep([out(PAT), out(KAY), out(KIT)]);
        await run();
        await press("Log in as kit with a key file");
        await offer(LOCKED_FILE);
        expect({ form: form(), said: said(), did, vault: seen.vault }).toEqual({
            form: { title: "Import an account with its key", name: "kit", focus: "import-key" },
            said: LOCKED_SAID,
            did: [],
            vault: [],
        });
    });

    it("a name the person typed over the one filled in stays: the form is back with what they typed", async () => {
        keep([KIT]);
        await run("&intent=import&account=kit");
        await offer(LOCKED_FILE, "kay");
        expect({ form: form(), said: said() }).toEqual({ form: { title: "Import an account with its key", name: "kay", focus: "import-key" }, said: LOCKED_SAID });
    });

    it("with the name's field emptied, the form is back with the account the address names, as it opened", async () => {
        keep([KIT]);
        await run("&intent=import&account=kit");
        await offer(LOCKED_FILE, "");
        expect({ form: form(), said: said() }).toEqual({ form: { title: "Import an account with its key", name: "kit", focus: "import-key" }, said: "Enter the account's name." });
    });
});

describe("AN ADDRESS'S WORD FOR AN ACCOUNT THE DOCK SIGNED OUT (`switch=<name>`, with the switching page's yes for it still noted)", () => {
    it("is nobody's press: the app is not entered and nothing is asked. The accounts are shown, the signed-out one with its log-in", async () => {
        keep([out(PAT), KAY], { apps: { tokens: "kay" } });
        seen.connected = ["pat", "kay"];
        (await import("./switch-sent")).noteSent("tokens", "pat", true);
        await run("&switch=pat");
        expect({ did, vault: seen.vault, shown: labels() }).toEqual({ did: [], vault: [], shown: ["Log in as pat", "Continue as kay", "Log in to another account"] });
    });

    it("AN ACCOUNT THAT IS IN, by the same word: entered", async () => {
        keep([PAT, KAY], { apps: { tokens: "kay" } });
        seen.connected = ["pat", "kay"];
        (await import("./switch-sent")).noteSent("tokens", "pat", true);
        await run("&switch=pat");
        expect(did).toEqual(["app entered as pat"]);
    });
});
