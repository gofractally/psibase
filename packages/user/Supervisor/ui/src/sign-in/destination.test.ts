// THIS HOST IS NEVER THE APP ENTERED BECAUSE ANOTHER NAME'S HOST ANSWERED FROM IT (destination.ts `resolveAppOrigin`;
// gofractally/psibase#2801). Any account may have the node redirect its own host to any other, the supervisor's
// among them, and a link names the app a sign-in page is opened for. Asked `supervisor`: `supervisor`. Asked
// anything else: never `supervisor`, wherever that name's host answered from.
//
// AND WHO WRITES THE DESTINATION'S APP: the host that serves it (`takeServed`) and the tab's own record of the round
// (`takeRecorded`), each loaded and run here, and nothing else. "Nothing else" is two things that do not compile,
// held by the type check at the end of this file. What the switching page asks of the same answer is `servedAsAsked`.
// NOT HELD HERE: that the pages call these where they do. The switching page's call (switch.ts `start`) is held where
// that page is loaded, switch.test.ts. The sign-in page's (main.ts `resumeHandOver`, `begin`) by no test: none loads it.
import { beforeEach, describe, expect, it, vi } from "vitest";

import { type Destination, readDestination, resolveAppOrigin, servedAsAsked, takeRecorded, takeServed } from "./destination";
import { returnsTo } from "./enter";

const ROOT = "net.test:8443";
const at = (app: string) => `https://${app}.${ROOT}`;
/** The app a sign-in page takes the destination for, from the origin that serves it (destination.ts `takeServed`). */
const servedBy = (origin: string) => new URL(origin).host.split(".")[0];

/** THE NODE, PLAYED: where its answer for each asked host comes from, after its redirects; and every address it was asked at. */
let lands: Record<string, string>;
const asked: string[] = [];
beforeEach(() => {
    (window as unknown as { happyDOM: { setURL(url: string): void } }).happyDOM.setURL(`${at("supervisor")}/sign-in.html`);
    lands = {};
    asked.length = 0;
    vi.stubGlobal("fetch", async (url: string) => {
        asked.push(url);
        return { url: lands[new URL(url).origin] ?? url };
    });
});

/** The destination as a page reads it out of its address. */
const destinationOf = (address: string) => readDestination(new URLSearchParams(address));

describe("the host that serves an app, for a page that sends a visitor and a session there", () => {
    it("ASKED ANY OTHER NAME, WHOSE HOST ANSWERS FROM THIS ONE: the answer is the name that was asked, and the app is never `supervisor`", async () => {
        // (As a link gives it: the word `supervisor` itself is refused where the address is read; this name is not.)
        const { app } = destinationOf("app=evil1app&path=/");
        expect(app).toBe("evil1app");
        for (const landing of [`${at("supervisor")}/common/rootdomain`, `${at("supervisor")}/`, `${at("supervisor")}/sign-in.html?app=home`]) {
            lands[at("evil1app")] = landing;
            const origin = await resolveAppOrigin(app);
            expect(origin, landing).toBe(at("evil1app"));
            expect(servedBy(origin), landing).not.toBe("supervisor");
        }
        expect(asked).toEqual(Array(3).fill(`${at("evil1app")}/common/rootdomain`));
        // (The dock's own name is no exception.)
        lands[at("home")] = `${at("supervisor")}/common/rootdomain`;
        expect(await resolveAppOrigin("home")).toBe(at("home"));
    });

    it("ASKED `supervisor`: `supervisor`, its own origin (the host of this page; what a sign-in page ends this host's own session at)", async () => {
        expect(await resolveAppOrigin("supervisor")).toBe(at("supervisor"));
        expect(asked).toEqual([`${at("supervisor")}/common/rootdomain`]);
    });

    it("A NAME WHOSE HOST ANSWERS FROM ANOTHER APP'S HOST is followed to it, as before: an old name to the new one", async () => {
        lands[at("oldname")] = `${at("newname")}/common/rootdomain`;
        expect(await resolveAppOrigin("oldname")).toBe(at("newname"));
        expect(servedBy(await resolveAppOrigin("oldname"))).toBe("newname");
        // (A host whose name only begins as this one's does is another app's.)
        lands[at("oldname")] = `${at("supervisor2")}/common/rootdomain`;
        expect(await resolveAppOrigin("oldname")).toBe(at("supervisor2"));
    });
});

describe("THE DESTINATION'S APP IS WRITTEN FROM THE HOST THAT SERVES IT (`takeServed`): the sign-in page's one reading of where the app is served today", () => {
    it("A NAME WHOSE HOST THE NODE ANSWERS FROM ANOTHER APP'S: the app is that app's, by the node's own answer, and the name is answered for the page to show", async () => {
        lands[at("oldname")] = `${at("newname")}/common/rootdomain`;
        const destination = destinationOf("app=oldname&path=/inbox");
        const served = await takeServed(destination);
        // FAULT (the served name written and not answered, so the page goes on showing the name as given): red here.
        expect(served).toBe("newname");
        // FAULT (the served name answered and not written, so the account is signed in to a name that only redirects): red here.
        expect(destination).toEqual({ app: "newname", path: "/inbox", explicit: true });
    });

    it("A NAME WHOSE HOST ANSWERS FROM THIS ONE stays the name asked: the answer is `resolveAppOrigin`'s and no other reading of where the host landed", async () => {
        lands[at("evil1app")] = `${at("supervisor")}/sign-in.html?app=home`;
        const destination = destinationOf("app=evil1app&path=/");
        const served = await takeServed(destination);
        // FAULT (the host the answer landed at taken as it is, and not as `resolveAppOrigin` reads it): red here, `supervisor` twice.
        expect({ served, app: destination.app }).toEqual({ served: "evil1app", app: "evil1app" });
    });

    it("AN ANSWER WHOSE HOST HAS NO APP'S NAME: nothing is written and nothing answered", async () => {
        const destination = destinationOf("app=shop&path=/");
        // (Handed in: `resolveAppOrigin` answers a host of this network or the name asked. The name's form is asked all the same.)
        const served = await takeServed(destination, async () => "https://1shop.net.test:8443");
        // FAULT (the name's form not asked of what is written): red here, `1shop` twice.
        expect({ served, app: destination.app }).toEqual({ served: undefined, app: "shop" });
    });

    it("A DESTINATION THE PAGE DOES NOT ACT FOR (the address named one of the node's own services): the node is not asked and nothing is written", async () => {
        const destination = destinationOf("app=x-events&path=/");
        lands[at("home")] = `${at("newname")}/common/rootdomain`;
        const served = await takeServed(destination);
        // FAULT (`explicit` not asked): red here: the node is asked about `home`, and `newname` is written and answered.
        expect({ served, app: destination.app, asked }).toEqual({ served: undefined, app: "home", asked: [] });
    });
});

const BACK = `${at("supervisor")}/sign-in.html?app=tokens&path=%2F`;
const AT = 1_800_000_000_000;
/** The tab's record of a round, as the sign-in page keeps it before the visitor leaves for the vault's own page (last-step.ts `HandOver`): kept for BACK, at AT. */
const record = (over: Record<string, unknown> = {}) => ({ app: "tokens", back: BACK, at: AT, action: `${at("tokens")}/common/accept-session`, ...over });

describe("THE DESTINATION'S APP IS WRITTEN FROM THE TAB'S OWN RECORD OF THE ROUND (`takeRecorded`), once `returnsTo` accepted that record", () => {
    it("THE NAME THE RECORD HAS FOR THE APP is the destination's: the name the round signed the account in under, which is not always the address's", () => {
        const destination = destinationOf("app=tokens&path=/");
        const kept = record({ app: "newname" });
        // (The page's own order, main.ts `resumeHandOver`: the record is asked about first.)
        if (!returnsTo(kept, BACK, AT + 5000)) throw new Error("the record was not accepted");
        takeRecorded(destination, kept);
        // FAULT (the record's name not written): red here, `tokens`.
        expect(destination).toEqual({ app: "newname", path: "/", explicit: true });
    });

    it("A RECORD WHOSE NAME FOR THE APP IS NO APP'S NAME (no text, or a text in no name's form) leaves the destination as the address gave it", () => {
        for (const app of [7, "", "Shop!", undefined]) {
            const destination = destinationOf("app=tokens&path=/");
            const kept = record({ app });
            if (!returnsTo(kept, BACK, AT + 5000)) throw new Error(`the record was not accepted: ${String(app)}`);
            takeRecorded(destination, kept);
            // FAULT (the name's form not asked of what is written): red here at "" and at "Shop!". FAULT (anything the record has written, a text or not): red here at 7.
            expect(destination.app, String(app)).toBe("tokens");
        }
    });
});

describe("WHETHER AN APP IS SERVED UNDER THE NAME IT WAS ASKED BY (`servedAsAsked`): the switching page switches no app under another name", () => {
    it("SERVED UNDER ITS OWN NAME: its origin, which is where the switching page posts", async () => {
        // FAULT (nothing answered for any name): red here.
        expect(await servedAsAsked("shop")).toBe(at("shop"));
    });

    it("A NAME WHOSE HOST ANSWERS FROM ANOTHER APP'S: nothing; the round is the sign-in page's, which follows the name", async () => {
        lands[at("oldname")] = `${at("newname")}/common/rootdomain`;
        // FAULT (the origin answered whatever name serves it): red here, the other app's origin. FAULT (nothing answered, and the node not asked): red here, nothing asked.
        expect({ serves: await servedAsAsked("oldname"), asked }).toEqual({ serves: undefined, asked: [`${at("oldname")}/common/rootdomain`] });
    });
});

// THE TWO THINGS THAT DO NOT COMPILE. Held by the forced type check, which reads this file (the package's `typecheck`):
// each marked line below is an error, and a marked line that stops being one is itself an error there (an unused
// `@ts-expect-error`). NEVER RUN: a test run checks no types, and run, the lines would do what they must not.
const _doesNotCompile = (destination: Destination): void => {
    // @ts-expect-error A MEMBER OF A DESTINATION IS WRITTEN BY NOTHING BUT destination.ts. FAULT (`readonly` taken off `app`): the type check is red at this line.
    destination.app = "other";
    // @ts-expect-error A RECORD `returnsTo` WAS NOT ASKED ABOUT IS NOT TAKEN. FAULT (the mark taken out of `takeRecorded`'s parameter): the type check is red at this line.
    takeRecorded(destination, record());
};
