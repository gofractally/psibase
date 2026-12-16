// The network's front page (the app `www`, served at www.<root>).
//
// `www` is a public app (gofractally/psibase#2329): it is served to someone who is not signed in, at the app's own
// expense. It is ONE page, the same for everyone, and static: no supervisor, no plugin, and one request (below).
// Someone signed in sees the same page with their mark and "Open Home" where a visitor has "Log in" and "Sign up"
// (account-part.ts).
//
// A page cannot read its session cookie, so it asks its own host who the session is for. The question is put by the
// inline script in index.html, before this file has been fetched, so that the answer and the scripts are on their
// way together (gofractally/psibase#2315). The answer is taken up, and every round of signing in begun, by the
// network's account module (gofractally/psibase#2390): this page has no copy of either.
import { account } from "@psibase/common-lib/account";

import { showAccount } from "./account-part";
import { landingPage } from "./landing";
import { signInForHome } from "./sign-in-home";

const ROOT = location.host.slice(location.host.indexOf(".") + 1);
const originOf = (app: string) => `${location.protocol}//${app}.${ROOT}`;

// The page's words and pictures are in index.html; this fills in where its links go, and landing.ts moves what moves
// on it.

// Sign in and sign up are one page: a name, then a passkey. It is the sign-in page FOR HOME: the person is in
// Home as their account afterwards (sign-in-home.ts). A plain link: this page starts no round of its own.
for (const a of document.querySelectorAll<HTMLAnchorElement>("[data-sign-in]")) a.href = signInForHome(location);
for (const a of document.querySelectorAll<HTMLAnchorElement>("[data-app-link]")) a.href = `${originOf(a.dataset.appLink!)}/`;
for (const el of document.querySelectorAll<HTMLElement>("[data-root]")) el.textContent = ROOT.replace(/:\d+$/, "");

landingPage();

void account.ready.then((signedInAs) => {
    showAccount(document, location, signedInAs);
    // Someone signed in on this browser who has no session here yet (they signed in at another app and came by the
    // network's name) is not a stranger: the account module has this app entered as them, with no question, once
    // per tab, and the page loads again with their mark.
    if (signedInAs === null) account.enterQuietly();
});
