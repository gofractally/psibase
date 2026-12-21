// The page of the account in use: see owner.ts. Which hooks it has is the build's choice.
import { onlyInHome } from "@psibase/common-lib";

import { hooks } from "#hooks";

import { mountOwner } from "./owner";

// THE PAGE OF THE ACCOUNT IN USE IS USED IN HOME, NEVER AT ITS OWN ADDRESS (common-lib `onlyInHome`, the one
// hand-over every app makes): at the top of its tab this page hands the tab to Home, open at the same place, and
// does nothing else: no plugin is made, nothing is drawn, nobody is asked.
const start = () => {
    mountOwner(document.getElementById("page")!, hooks);
};

if (!onlyInHome()) start();
