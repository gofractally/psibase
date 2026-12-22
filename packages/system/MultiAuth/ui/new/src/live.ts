// THE REAL PAGE: the app's first page (app.ts) on what a node answers. It is app.ts, the same as the mock has, and
// nothing of its own but what a build decides:
//
//   AN ACCOUNT'S OWN PAGE is the site's first page with the account and the tab in its address (../../site): a row
//     of the list is a link there.
//
//   WHAT ACCOUNTS' IMAGES ARE DRAWN WITH: the robots' parts, which are the library's (`robotParts()`). They are a
//     large file, the page's own beside its script, fetched ONLY WHEN A VIEW THAT DRAWS AN IMAGE IS DRAWN and kept
//     from then on (the library asks once). Each image is its rim at once and has its robot when the parts are
//     here, in place: nothing moves. Parts that could not be fetched leave the rims and nothing is said; they are
//     asked for again when another view is drawn, and never on a clock.
//
//   WHAT THE IMAGE'S GUIDE MAY SAY: whether a picture of one's own is paid for on this network, as the hooks say it
//     (`images.paid`). ONLY A PLAIN YES IS A YES: hooks that do not say it mean that the guide does not speak of it.
import { robotParts } from "@psibase/common-lib";

import { type AppHooks, mountApp } from "./app";
import type { SharedHooks } from "./hooks";
import type { Mounted } from "./making";

/** What the real page asks of its hooks: the page's (app.ts), and what the network has of accounts' images. */
export type LiveHooks = AppHooks & Pick<SharedHooks, "images">;

/** An account's own page, at one of its tabs: the site's first page, which reads both from its address. */
export const accountPage = (name: string, tab: "people" | "waiting"): string => `/#/${name}/${tab}`;

export const mountLive = (page: HTMLElement, hooks: LiveHooks): Mounted => mountApp(page, hooks, () => ({ robots: robotParts(), paid: hooks.images?.paid === true }), { account: accountPage });
