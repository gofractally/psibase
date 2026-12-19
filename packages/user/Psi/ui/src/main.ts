// The psi page, on the psi app's client plugin: see page.ts.
//
// It runs in a frame of the network's home page (the dock). Opened at psi's
// own address, the tab is handed to Home with psi open at the same place
// (`onlyInHome`), as every app does; nothing is drawn here then.
import { dock, onlyInHome } from "@psibase/common-lib";

import { mount } from "./page";
import { connect } from "./plugin";
import "./psi.css";

if (!onlyInHome()) {
    // Back, or a link from another app: the dock names a place of this page.
    dock.onRoute((path) => {
        const to = new URL(path, location.origin);
        if (to.hash !== location.hash) location.hash = to.hash;
    });
    mount(document, {
        plugin: connect(),
        now: () => Math.floor(Date.now() / 1000),
        // What the clock moves is redrawn only while the page is shown to the person.
        every: (ms, work) => dock.every(ms, work),
    });
}
