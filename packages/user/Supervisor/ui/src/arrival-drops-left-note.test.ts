// AN ARRIVAL AT AN APP DROPS THE NOTE THAT THE APP WAS LEFT (gofractally/psibase#3409).
//
// The note that an app was left stands until the app's session was ended (left-list.ts), which may be a later
// sign-in page's doing. An account made on the vault's own page on the way into the app enters it by no sign-in page:
// the supervisor's arriving frame sets the app host's session and keeps the arrival (arrived-list.ts `keepArrival`).
// That session is newer than the note. The next sign-in page settles the arrival, and then took the app up: the app
// was left in the record again and the arrival's session ended, a log-out nobody asked for.
//
// The frame's part is played by the function it calls; the sign-in page's by the two it calls as it starts, in its
// order: the arrivals settled, then the notes taken up into the record the arrivals were written to.
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { keepArrival, settleArrivals } from "./arrived-list";
import { noteLeft, takeLeft, takeUpLeft } from "./left-list";

const DEVICE = "psibase.accounts.v1";
const later = () => Math.floor(Date.now() / 1000) + 100;
const proof = () => ({ key: "3036", exp: later(), sig: "00" });
type Kept = { accounts: { name: string }[]; apps: Record<string, string>; current?: string };
const kept = () => JSON.parse(window.localStorage.getItem(DEVICE) ?? "null") as Kept | null;

/** A sign-in page starts: the arrivals are settled, then the notes are taken up into the same record. The apps whose sessions it then ends, and who the record has each app entered as. */
const aSignInPageStarts = async () => {
    await settleArrivals("https://transact.example/guest-login");
    const ended = takeUpLeft({
        entered: (account) => Object.entries(kept()?.apps ?? {}).flatMap(([app, as]) => (as === account ? [app] : [])),
        leave: (app) => window.localStorage.setItem(DEVICE, JSON.stringify({ ...kept(), apps: { ...kept()?.apps, [app]: "" } })),
        mark: () => undefined,
    });
    return { ended, apps: kept()?.apps };
};

beforeEach(() => {
    window.localStorage.clear();
    document.cookie = "ARRIVED=; Path=/; Max-Age=0";
    takeLeft();
    // (The node: a guest's session for the arrival's guest login.)
    vi.stubGlobal("fetch", vi.fn(async () => ({ ok: true, json: async () => ({ access_token: "token-of-the-guest", guest: "g", exp: later() }) })));
});
afterEach(() => vi.unstubAllGlobals());

describe("an app stands noted as left, and an account arrives at it (`keepArrival`)", () => {
    it("KEPT APART, under the app's page: the sign-in page that then starts has the app entered as the arrival and does not end its session; another app that stands noted is ended as before", async () => {
        noteLeft("chat");
        noteLeft("files");
        keepArrival({ app: "chat", account: "carol", credentialId: "cred", proof: proof() }, true, false);
        expect(await aSignInPageStarts()).toEqual({ ended: ["files"], apps: { chat: "carol", files: "" } });
    });

    it("NOT KEPT APART (the frame's storage is the sign-in pages'): the same", async () => {
        noteLeft("chat");
        noteLeft("files");
        keepArrival({ app: "chat", account: "carol", credentialId: "cred" }, false, false, { token: "t", guest: "g", exp: later(), publicKey: "3036" });
        expect(await aSignInPageStarts()).toEqual({ ended: ["files"], apps: { chat: "carol", files: "" } });
    });

    it("AN ARRIVAL AT ONE OF THE NODE'S OWN SERVICES IS NO ARRIVAL: nothing is kept of it, and the note that the service was left stands", async () => {
        noteLeft("x-admin");
        keepArrival({ app: "x-admin", account: "carol", credentialId: "cred", proof: proof() }, true, false);
        expect(await aSignInPageStarts()).toEqual({ ended: ["x-admin"], apps: { "x-admin": "" } });
    });
});
