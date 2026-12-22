// THE FIRST SCRIPT OF UNION VOTE'S PAGES (index.html loads this, and this loads main.js).
//
// UNION VOTE IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one hand-over every app
// makes): at the top of its tab this page hands the tab to Home, open at the same place, and does nothing else.
// The page itself (main.js, and what it imports: the reads, the plugin) is not even loaded then: nothing is drawn,
// no supervisor is made, nobody is asked.
//
// (A file of its own so that main.js stays as it is for the branch that rewrites it.)
import { onlyInHome } from "/common/common-lib.js";

if (!onlyInHome()) void import("/main.js");
