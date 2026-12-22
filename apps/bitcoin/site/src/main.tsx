// THE BITCOIN APP IS USED IN HOME, NEVER AT ITS OWN ADDRESS
// (gofractally/psibase#2892). This file is all a browser loads first, and
// it does one thing: where the page is the top of its tab at the app's own
// address, common-lib's `onlyInHome` sends the tab to Home with this app
// open at the same place, and nothing more happens: the page itself
// (start.tsx: the router, the layout, the plugin, the vault) is not even
// fetched, so nothing is drawn, asked or framed there. In Home's frame, and
// on a host with no network above it (a developer's own server), the page
// starts.
import { onlyInHome } from "@psibase/common-lib";

if (!onlyInHome()) void import("./start").then((page) => page.start());
