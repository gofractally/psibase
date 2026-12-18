// The Accounts page: see page.ts. Which hooks it has is the build's choice.
import { hooks } from "#hooks";

import { mount } from "./page";
import { placeAddress, placeEvent, placeNamed, placeOfPath } from "./place";

// The address names an account and its tab (place.ts): a link to one works, and it comes back on a reload.
const start = () => {
    const how = hooks.home.addressing;
    const first = placeNamed(window.location, how);
    const page = mount(document.getElementById("page")!, hooks, first.tab, first.account, (place) => placeAddress(how, place));
    window.addEventListener(placeEvent(how), () => {
        const next = placeNamed(window.location, how);
        page.show(next.account, next.tab);
    });
    // (Home names another place of the page: shown here, in this same document.)
    hooks.home.onPlace((path) => {
        const next = placeOfPath(path);
        page.show(next.account, next.tab);
    });
};
// AN APP IS USED IN HOME. At its own address the tab goes to Home, and nothing of the page runs.
if (!hooks.home.leaving()) start();
