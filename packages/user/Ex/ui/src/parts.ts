// THE PLACES OF THE PAGE: the landing page, the docs, the list of all markets, and a market's page. On a network
// EACH IS FETCHED WHEN IT IS FIRST OPENED, and no place loads another's: the landing page waits for nothing of a
// market's page (the chart, the forms, the sheets), and a market's page for nothing of the landing page or the docs.
// The page asks for them as `#parts`; the mock, which is one file, has them in it (parts-mock.ts).
import { createElement } from "react";

import { late } from "./lib/late";
import { readPlace } from "./lib/place";

/** What stands where a place will be, until it has come. */
const WAIT = createElement("section", { className: "panel", id: "loading", "aria-busy": true });

export const Landing = late(() => import("./landing/landing").then((m) => m.default), WAIT);
export const Docs = late(() => import("./docs/docs").then((m) => m.default), WAIT);
export const MarketsHome = late(() => import("./components/markets").then((m) => m.MarketsHome), WAIT);
/** A market's page (trade.tsx). Until it has come: the page's empty frame, as while the list of markets has not come. */
export const Trade = late(() => import("./trade").then((m) => m.default), createElement("main", { id: "app" }));
/** The New market sheet, where it is opened from a place that is not a market's page. */
export const NewMarket = late(() => import("./components/dialogs").then((m) => m.NewMarket));

// THE PLACE THE ADDRESS NAMES IS ASKED FOR AT ONCE: while this script is being run, before anything is drawn and
// before the plugin has answered anything. (A market's page shows nothing until the list of markets has come, and
// would not have been asked for before then.)
void { landing: Landing, docs: Docs, markets: MarketsHome, market: Trade }[readPlace().at].ask();
