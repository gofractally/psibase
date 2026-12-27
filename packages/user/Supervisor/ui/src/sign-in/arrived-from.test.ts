// THE PAGE A `refresh=1` ARRIVAL CAME FROM (arrived-from.ts). An address that names no app is the dock's address,
// exactly as `app=home&path=/` is (destination.ts), and so is one whose `app` is a text that is no name: this arrival
// reads it so too, and not as a visit from nowhere.
// Every assertion names the fault that turns it red (FAULT).
import { describe, expect, it } from "vitest";

import { arrivedFrom } from "./arrived-from";
import { APP_NAME, readDestination } from "./destination";

const from = (address: string) => arrivedFrom(new URLSearchParams(address), readDestination(new URLSearchParams(address)));

describe("the page a visitor was on when the tab was sent to the sign-in page for a key", () => {
    it("THE ADDRESS NAMES THE PAGE: its app and its path, and this host's own name is kept as it is given", () => {
        // FAULT (the destination taken whatever the address names): red here, at `supervisor` (the destination has the dock for it).
        expect(from("refresh=1&app=supervisor")).toEqual({ app: "supervisor", path: "/" });
        // FAULT (the path dropped where the address names an app): red here.
        expect(from("refresh=1&app=shop&path=/cart")).toEqual({ app: "shop", path: "/cart" });
    });

    it("NO APP IN THE ADDRESS: THE DOCK'S FRONT PAGE, as `app=home&path=/`", () => {
        // FAULT (no app left as no app, a visit from nowhere): red here.
        expect(from("refresh=1")).toEqual(from("refresh=1&app=home&path=/"));
        // FAULT (a path the link wrote kept beside an app it did not name): red here.
        expect(from("refresh=1&path=/x")).toEqual({ app: "home", path: "/" });
    });

    it("A TEXT THAT IS NO NAME IN THE ADDRESS: THE DOCK'S FRONT PAGE TOO, as the rest of the page reads it", () => {
        // FAULT (a text that is no name kept as it is given, the page of nobody): red here.
        expect(from("refresh=1&app=Shop%21&path=/cart")).toEqual({ app: "home", path: "/" });
    });

    // (main.ts `begin` and key-again.ts lean on this: they ask of no arrival whether there is a host to come back to.)
    it("WHATEVER THE ADDRESS, THE APP IS A NAME: there is always a host to send the visitor back to", () => {
        const addresses = ["refresh=1", "refresh=1&app=", "refresh=1&app=shop", "refresh=1&app=supervisor", "refresh=1&app=x-admin", "refresh=1&app=Shop%21", "refresh=1&app=1shop", "refresh=1&app=a.b"];
        // FAULT (an `app` that is given empty kept as it is given): red here, at `app=`.
        for (const address of addresses) expect(APP_NAME.test(from(address).app), address).toBe(true);
    });
});
