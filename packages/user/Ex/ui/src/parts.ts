// THE PLACES THAT ARE NOT A MARKET'S PAGE: the landing page, the docs, and the list of all markets. On a network each
// is FETCHED WHEN IT IS FIRST OPENED: nothing of them is in what a market's page loads. The page asks for them as
// `#parts`; the mock, which is one file, has them in it (parts-mock.ts).
import { lazy } from "react";

export const Landing = lazy(() => import("./landing/landing"));
export const Docs = lazy(() => import("./docs/docs"));
export const MarketsHome = lazy(() => import("./components/markets").then((m) => ({ default: m.MarketsHome })));
