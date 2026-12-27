// THE WAYS OUT OF THE MANAGE STEP (ways-out.ts): which are shown, for which app the page was opened. The dock is
// the one app whose way back is the way home; no other name has that. Every assertion names the fault that turns it
// red (FAULT).
import { describe, expect, it } from "vitest";

import { waysOut } from "./ways-out";

const NET = "net.example";

describe("the ways out of the manage step", () => {
    it("OPENED FOR THE DOCK: ONE WAY OUT, Home, which leads back to the dock", () => {
        // FAULT (another name than the dock's given the one way): red here, two ways.
        expect(waysOut("home", NET, false)).toEqual([{ label: "Home (net.example)", to: "app" }]);
    });

    it("OPENED FOR ANY OTHER APP, `www` among them: Return to it, then Home", () => {
        // FAULT (the two the other way round): red here at `shop`. FAULT (`www` given the dock's one way): red here at `www`.
        for (const app of ["shop", "www"])
            expect(waysOut(app, NET, false), app).toEqual([
                { label: `Return to ${app}`, to: "app" },
                { label: "Home (net.example)", to: "home" },
            ]);
    });

    it("IN THE DOCK'S FRAME: none, whichever app (the dock's bar is the way back and the way home)", () => {
        // FAULT (the frame not asked): red here.
        for (const app of ["shop", "home"]) expect(waysOut(app, NET, true), app).toEqual([]);
    });
});
