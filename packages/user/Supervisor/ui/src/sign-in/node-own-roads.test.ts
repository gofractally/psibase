// THE NODE'S OWN SERVICES ARE NOT APPS AN ACCOUNT IS SIGNED IN TO (node-own.ts; gofractally/psibase#3386): the roads
// beside the sign-in page's own address (node-own.test.ts), each by itself.
//
// ENTERING IS REFUSED: an arrival at one is not noted, not taken up and not recorded (../arrived-list.ts), a page at
// one's host is not served by the arriving frame (../arrive.ts `arrivesAt`; through the frame's door: ../arrive.test.ts),
// and no account is recorded as chosen for one (device.ts `rememberChoice`). The switching page: switch.test.ts.
//
// ENDING IS NOT: a browser that entered one before that was refused has a session at its host, its name in the
// sign-out list and a choice in its record. The sign-out list (destination.ts `signedOutAt`), the record's choices as
// they are read for leaving (device.ts `appsEnteredAs`, `rememberChoice` with no account) and the list of apps that
// were left (../left-list.ts) treat such a name as any app's, so the person's sign-out ends what is there.
//
// Every assertion names the fault that turns it red (FAULT).
import { beforeEach, describe, expect, it } from "vitest";

import { arrivesAt } from "../arrive";
import { noteArrival, recordArrival, settleArrivals } from "../arrived-list";
import { endLeft, noteLeft, noteSignedOut, takeLeft, takeUpLeft } from "../left-list";
import { signedOutAt } from "./destination";
import { appsEnteredAs, rememberChoice } from "./device";

const DEVICE = "psibase.accounts.v1";
const keep = (record: unknown) => window.localStorage.setItem(DEVICE, JSON.stringify(record));
const kept = () => JSON.parse(window.localStorage.getItem(DEVICE) ?? "null") as { accounts?: { name: string }[]; apps?: Record<string, string> } | null;
const alice = (apps: Record<string, string>) => ({ current: "alice1", accounts: [{ name: "alice1", sequence: 0, credentialId: "aa" }], apps });
/** Whether a note of an arrival stands in this host's cookie. */
const noted = () => /ARRIVED=[^;]/.test(document.cookie);
const b64 = (text: string) => btoa(text).replace(/\+/g, "-").replace(/\//g, "_").replace(/=+$/, "");

beforeEach(() => {
    window.localStorage.clear();
    for (const name of ["ARRIVED", "LEFT", "OUT"]) document.cookie = `${name}=; Path=/; Max-Age=0`;
});

describe("ENTERING: an account that arrives at an app without passing the sign-in pages", () => {
    it("the arriving frame serves a page at an app's host, `ax-b` and `xevents` among them", () => {
        // FAULT (`name.includes("x-")` for the rule): red here at `ax-b`. FAULT (`name.startsWith("x")`): red here at `xevents`.
        for (const app of ["shop", "home", "ax-b", "xevents"]) expect(arrivesAt(app), app).toBe(true);
    });

    it("NOT a page at one of the node's own services; nor, as before, one at this host's or the vault's, or at what is no app's name", () => {
        // FAULT (`arrivesAt` does not ask whether the name is the node's own): red here.
        for (const app of ["x-events", "x-admin"]) expect(arrivesAt(app), app).toBe(false);
        // FAULT (this host's own name no longer refused by `arrivesAt`): red here at `supervisor`.
        for (const app of ["supervisor", "vault", "Not A Name", "", null, undefined]) expect(arrivesAt(app), String(app)).toBe(false);
    });

    it("an arrival at one of the node's own services IS NOT NOTED; one at an app is", () => {
        noteArrival({ app: "x-events", account: "bob", credentialId: "cred" });
        // FAULT (`noteArrival` notes an arrival whatever the app's name): red here.
        expect(noted()).toBe(false);
        noteArrival({ app: "home", account: "bob", credentialId: "cred" });
        // FAULT (`noteArrival` notes nothing at all): red here.
        expect(noted()).toBe(true);
    });

    it("A NOTE OF ONE THAT STANDS IN THE COOKIE ALL THE SAME IS NOT TAKEN UP: the sign-in page records the arrival at the app beside it, and no choice for the node's own service", async () => {
        document.cookie = `ARRIVED=${b64(
            JSON.stringify([
                { app: "x-events", account: "bob", credentialId: "" },
                { app: "home", account: "carol", credentialId: "" },
            ]),
        )}; Path=/`;
        const settled = await settleArrivals("/guest-login");
        // FAULT (the note's app read by its form alone): red here: `bob@x-events` is taken up too, and `x-events: bob` recorded.
        expect({ settled: settled.map((a) => `${a.account}@${a.app}`), apps: kept()?.apps }).toEqual({ settled: ["carol@home"], apps: { home: "carol" } });
    });

    it("NOR IS ONE RECORDED AT ONCE, where the arriving frame's storage is the sign-in pages' own; an arrival at an app is", () => {
        recordArrival({ app: "x-events", account: "bob", credentialId: "" });
        // FAULT (`recordArrival` records an arrival whatever the app's name): red here: the record has `x-events: bob`.
        expect(kept()).toBeNull();
        recordArrival({ app: "home", account: "bob", credentialId: "" });
        // FAULT (`recordArrival` records nothing at all): red here.
        expect(kept()?.apps).toEqual({ home: "bob" });
    });
});

describe("ENTERING: the choice of an account for an app, in this browser's record (device.ts `rememberChoice`)", () => {
    it("NO ACCOUNT IS RECORDED FOR ONE OF THE NODE'S OWN SERVICES; for an app one is, `ax-b` and `xevents` among them", () => {
        keep(alice({}));
        for (const app of ["x-events", "tokens", "ax-b", "xevents"]) rememberChoice(app, "alice1");
        // FAULT (`rememberChoice` records an account whatever the app's name): red here: `x-events: alice1` is there.
        // FAULT (`name.includes("x-")` for the rule): red here, `ax-b` is missing. FAULT (`name.startsWith("x")`): red here, `xevents` is missing.
        expect(kept()?.apps).toEqual({ tokens: "alice1", "ax-b": "alice1", xevents: "alice1" });
    });
});

describe("ENDING STAYS: what a browser that entered one of the node's own services before that was refused still holds is ended as any app's", () => {
    it("THE SIGN-OUT LIST: every app's name in it, each once, the node's own services among them, and the destination; what is no name is not asked", () => {
        // FAULT (the node's own services filtered out of the sign-out list): red here: `x-events` is not ended.
        // FAULT (the destination left out where the list has it not): red here: `home` is missing.
        expect(signedOutAt(["tokens", "x-events", "tokens", "Not A Name", 7, null], "home")).toEqual(["tokens", "x-events", "home"]);
    });

    it("a sign-out list that is no list at all ends the destination's session, and the sign-out goes on", () => {
        // FAULT (what is stored taken for a list without looking): this line throws.
        for (const stored of [null, "tokens", 7, { tokens: true }]) expect(signedOutAt(stored, "home"), JSON.stringify(stored)).toEqual(["home"]);
    });

    it("THE RECORD'S CHOICES, read for leaving: an app the record says is entered as the account is found, one of the node's own services too", () => {
        keep(alice({ "x-events": "alice1", home: "alice1", tokens: "" }));
        // FAULT (`appsEnteredAs` leaves the node's own services out): red here.
        expect(new Set(appsEnteredAs("alice1"))).toEqual(new Set(["x-events", "home"]));
    });

    it("THAT ONE OF THEM WAS LEFT IS RECORDED, as for any app: the record no longer says it is entered", () => {
        keep(alice({ "x-events": "alice1", home: "alice1" }));
        rememberChoice("x-events", undefined);
        // FAULT (`rememberChoice` writes nothing at all for one of the node's own services): red here: `x-events: alice1` stands.
        expect(kept()?.apps).toEqual({ "x-events": "", home: "alice1" });
    });

    it("THE LIST OF APPS THAT WERE LEFT: one of the node's own services is noted and taken up as any app", () => {
        noteLeft("x-events");
        noteLeft("shop");
        // FAULT (the node's own services not noted, or not read back, by ../left-list.ts): red here.
        expect(takeLeft()).toEqual(["x-events", "shop"]);
    });

    it("THE DOCK'S SIGN-OUT, taken up by a sign-in page: every app the record says is entered as that account is left, one of the node's own services too, and its session is ended", async () => {
        noteSignedOut("alice1");
        const left: string[] = [];
        const apps = takeUpLeft({ entered: () => ["x-events", "home"], leave: (app) => void left.push(app), mark: () => undefined });
        // FAULT (`takeUpLeft` skips the node's own services): red here.
        expect({ apps, left }).toEqual({ apps: ["x-events", "home"], left: ["x-events", "home"] });
        const ended: string[] = [];
        const standing = await endLeft(apps, { logout: async (app) => void ended.push(`logout ${app}`), drop: async (app) => void ended.push(`drop ${app}`) });
        // FAULT (`endLeft` skips the node's own services): red here.
        expect({ ended, standing }).toEqual({ ended: ["logout x-events", "drop x-events", "logout home", "drop home"], standing: [] });
    });
});
