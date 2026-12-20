// Nifty, on the nft app's client plugin: see page.ts.
//
// It runs in a frame of the network's home page (the dock). Opened at nft's
// own address, the tab is handed to Home with Nifty open at the same place
// (`onlyInHome`), as every app does; nothing is drawn here then. The page
// draws no sign-in of its own: who is signed in is Home's to show and to
// change.
import { onlyInHome } from "@psibase/common-lib";

import { hooks } from "./hooks-live";
import "./nifty.css";
import { mount } from "./page";

if (!onlyInHome()) mount(document, hooks);
