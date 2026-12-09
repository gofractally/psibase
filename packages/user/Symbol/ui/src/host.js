// THE ONE PLACE this page touches its host: the client plugin, the account,
// and the hand-over to another app's page. Everything here is common-lib's
// (packages/user/Supervisor/DOCK-APPS.md); the page adds no message code of
// its own, so the same page runs in a frame of the dock and on its own host.
import * as lib from '/common/common-lib.js';
import { needFrom } from './view.js';

/** This app's client plugin. A page reaches its own plugin and no other. */
export const plugin = lib.clientPlugin();
/** Who is signed in, and the rounds that change it (the dock's, in the dock). */
export const account = lib.account;

/**
 * A call that failed because the person must decide something in ANOTHER
 * app's own page (a payment: the wallet's): `{ app, sentence, hop }`, or
 * null for any other failure. In the dock this never happens: the dock
 * shows that app's page on top and the call is answered afterwards.
 *
 * The library's `needsUser` where it has one. Until then (DOCK-APPS.md 5,
 * "coming") the same answer is read here from the failure as the plugin
 * passed it on: `needs-user: <app> <id>: <that app's sentence>`. The hop is
 * that app's approval page, by the fixed address every owning app serves.
 */
export function needsUser(error) {
  if (typeof lib.needsUser === 'function') return lib.needsUser(error);
  return needFrom(error?.message, account.current);
}

/** On the person's press: on to the page where they decide. */
export function proceed(need) {
  if (typeof plugin.proceed === 'function') return plugin.proceed(need);
  globalThis.location.assign(need.hop);
}
