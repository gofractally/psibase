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
