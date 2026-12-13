# Listings of apps that are installed as packages

An app installed as a package has no app folder in the file store, so its
listing cannot ride in one (`../STORE.md`). Until packages carry a
listing, each folder here is a LISTING ONLY for one of the network's own
apps whose site is kept in the file store: `profile.json` and `appstore/`.

    psibase files upload ./tokens -S tokens --to /listing -a <node>
    psibase files list   ./tokens -S tokens --to /listing -a <node>

The row is true while that folder is unchanged and the account has a
site: an upgrade of the app's package, which changes its site, does not
take the app out of the store. `list` is sent again only when the listing
folder itself changes.

## Every folder here is checked against its package

`check-sites-in-files.cmake` (the test `appstore-listings-in-files`) holds
each folder to the package that installs its account, as that package is
built: it carries the account's site for the file store (`site/<account>/`)
and nothing of it for `sites`. A listing folder for a package whose pages
are still in `sites` could never be used, and nothing said so
(gofractally/psibase#2524).

`../live/own-apps-chain.sh` boots a chain, installs the store and lists
every folder here whose account is on it; `../ui/e2e/own-apps.mjs` is the
browser walk over it.
