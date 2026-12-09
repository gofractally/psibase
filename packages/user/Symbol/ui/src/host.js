// THE ONE PLACE this page touches its host: the client plugin, the account,
// and the hand-over to another app's page. Everything here is common-lib's
// (packages/user/Supervisor/DOCK-APPS.md); the page adds no message code of
// its own, so the same page runs in a frame of the dock and on its own host.
import * as lib from '/common/common-lib.js';

/** This app's client plugin. A page reaches its own plugin and no other. */
export const plugin = lib.clientPlugin();
/** Who is signed in, and the rounds that change it (the dock's, in the dock). */
export const account = lib.account;

/**
 * A call that failed because the person must decide something in ANOTHER
 * app's own page (a payment: the wallet's): `{ app, sentence, hop }`, or
 * null for any other failure. The library's (DOCK-APPS.md, 5): the page
 * reads no request's id and builds no address. In the dock this is never
 * non-null: the dock shows that app's page on top and the call is answered
 * afterwards.
 */
export const needsUser = error => lib.needsUser(error);

/** On the person's press: the library is told where to go, and goes. */
export const proceed = need => plugin.proceed(need);

/** The wallet's page of one token (where a token is named): a plain link's address, opened beside this page. */
export const walletToken = id => `${globalThis.location.protocol}//tokens.${globalThis.location.host.split('.').slice(1).join('.')}/token/${encodeURIComponent(id)}`;
