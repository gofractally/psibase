// WHETHER A HOST IS CONNECTED (host-link.ts): what the supervisor says on the dock's own channels, the page's own
// host being the one behind the channel to the dock's own plugin; and what a value's place shows meanwhile.
import { describe, expect, it } from "vitest";

import { accountReason, hostLink, networkWords, placeShows } from "./host-link";

describe("the host's own word on the dock's channel to its own plugin", () => {
    it("NOT CONNECTED is a host that was live and now says `stale` or `not live`; connected again when it says `live`. Each change is said once", () => {
        for (const gone of ["stale", "not live"]) {
            const link = hostLink("home");
            expect(link.down).toBe(false);
            expect([link.said("home", "starting"), link.said("home", "live"), link.down]).toEqual([undefined, undefined, false]);
            expect([link.said("home", gone), link.down]).toEqual(["lost", true]);
            // (Said again, as the host does each time it could not connect: nothing changed.)
            expect([link.said("home", gone), link.down]).toEqual([undefined, true]);
            expect([link.said("home", "live"), link.down]).toEqual(["back", false]);
            expect([link.said("home", "live"), link.down]).toEqual([undefined, false]);
        }
    });
    it("A HOST THAT WAS NOT LIVE says nothing of the network: its plugin could not start, and that is the app's own failure. `starting` is a host that has not been live yet", () => {
        const link = hostLink("home");
        expect([link.said("home", "starting"), link.said("home", "stale"), link.said("home", "not live"), link.down]).toEqual([undefined, undefined, undefined, false]);
        // (It was live; another host is started for the channel, and THAT one cannot start.)
        link.said("home", "live");
        expect([link.said("home", "starting"), link.said("home", "stale"), link.down]).toEqual([undefined, undefined, false]);
    });
    it("a host that is not connected stays so while another is started in its place, until one says `live`", () => {
        const link = hostLink("home");
        link.said("home", "live");
        link.said("home", "stale");
        expect([link.said("home", "starting"), link.said("home", "stale"), link.down]).toEqual([undefined, undefined, true]);
        expect([link.said("home", "live"), link.down]).toEqual(["back", false]);
    });
    it("A HOST IS ITS SESSION: a `stale` of ANOTHER session (the channel was moved to a host that could not start: a role that cannot be entered) says nothing of the network; the same session's does", () => {
        const link = hostLink("home");
        link.said("home", "live", 4);
        expect([link.said("home", "stale", 9), link.down]).toEqual([undefined, false]);
        // (Nor is the host that could not start one that was live: said again, still nothing.)
        expect([link.said("home", "not live", 9), link.down]).toEqual([undefined, false]);
        expect([link.said("home", "live", 4), link.said("home", "stale", 4), link.down]).toEqual([undefined, "lost", true]);
        // (Not connected, and the channel is moved meanwhile: still not connected, until a host says `live`.)
        expect([link.said("home", "stale", 11), link.down]).toEqual([undefined, true]);
        expect([link.said("home", "live", 11), link.down]).toEqual(["back", false]);
        // (A state that names no session is the host's that was live.)
        expect([link.said("home", "stale"), link.down]).toEqual(["lost", true]);
    });
    it("a word that is no state of a host changes nothing", () => {
        const link = hostLink("home");
        link.said("home", "live");
        expect([link.said("home", "gone"), link.said("home", ""), link.down]).toEqual([undefined, undefined, false]);
    });
});

describe("the host behind the dock's channel to ANOTHER app's plugin", () => {
    it("says nothing of the page's own host: one app's plugin that cannot start, or whose host is lost, is never `no network`", () => {
        const link = hostLink("home");
        link.said("home", "live");
        expect([link.said("vserver", "stale"), link.said("tokens", "live"), link.said("tokens", "not live"), link.down]).toEqual([undefined, undefined, "lost", false]);
        // (And another app's `live` does not make a page's host that is not connected a connected one.)
        link.said("home", "stale");
        expect([link.said("tokens", "live"), link.down]).toEqual(["back", true]);
    });
    it("WHAT AN APP ANSWERS IS OUT OF REACH (`dark`) while its own host was live and is not, or the page's is not: that app's alone, each back by its own `live`", () => {
        const link = hostLink("home");
        for (const app of ["home", "vserver", "tokens"]) link.said(app, "live");
        // (The hosts are told one after the other: an app's may hear it before the page's own does.)
        link.said("vserver", "stale");
        expect([link.dark("vserver"), link.dark("tokens"), link.dark("appstore"), link.down]).toEqual([true, false, false, false]);
        link.said("home", "stale");
        expect([link.dark("vserver"), link.dark("tokens"), link.dark("appstore"), link.down]).toEqual([true, true, true, true]);
        link.said("home", "live");
        expect([link.dark("vserver"), link.dark("tokens"), link.down]).toEqual([true, false, false]);
        expect([link.said("vserver", "live"), link.dark("vserver")]).toEqual(["back", false]);
        // An app whose plugin could not start (never live) is not out of reach by the network: its failure shows.
        expect([link.said("appstore", "stale"), link.dark("appstore")]).toEqual([undefined, false]);
    });
});

describe("the sign of `no network`: plain words, only while the page's own host is not connected", () => {
    it("NOT CONNECTED: `No network`", () => {
        expect(networkWords(true)).toBe("No network");
    });
    it("CONNECTED: nothing is said", () => {
        expect(networkWords(false)).toBe("");
    });
});

describe("the account button's short reason (accountReason)", () => {
    const KEYS = "A published key is not this device's: chat. Open to see.";
    it("no notice, connected: none", () => {
        expect(accountReason("", false)).toBe("");
    });
    it("no notice, not connected: `No network`", () => {
        expect(accountReason("", true)).toBe("No network");
    });
    it("a notice of the account's keys, connected: the notice alone", () => {
        expect(accountReason(KEYS, false)).toBe(KEYS);
    });
    it("BOTH: the notice of the keys stands first, and both are said", () => {
        expect(accountReason(KEYS, true)).toBe(`${KEYS} No network`);
    });
});

describe("what a value's place shows (placeShows)", () => {
    it("CONNECTED: a watch that failed shows its reason and `Try again` there; one that did not, the value", () => {
        expect([placeShows("the plugin could not start", false), placeShows(undefined, false)]).toEqual(["cant", "value"]);
        // (A failure with no words is a failure still.)
        expect(placeShows("", false)).toBe("cant");
    });
    it("NOT CONNECTED: the value as last seen, whatever its watch said meanwhile; never a reason for each row", () => {
        expect([placeShows("the host is not live", true), placeShows(undefined, true)]).toEqual(["value", "value"]);
    });
});
