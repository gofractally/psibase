// THE ACCOUNT PAGE'S FIRST SCRIPT (index.html loads this, and this loads main.js).
//
// THE ACCOUNT PAGE IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one hand-over every app
// makes): at the top of its tab this page hands the tab to Home, open at the same place, and does nothing else.
// The page itself (main.js, and what it imports: the hooks, the plugin's reads) is not even loaded then: nothing
// is drawn, no supervisor is made, nobody is asked.
//
// (A file of its own because main.js is also the page of a shared account, packages/system/MultiAuth/ui/site, which
// loads it as it is.)
import { onlyInHome } from "/common/common-lib.js";

if (!onlyInHome()) void import("/main.js");
