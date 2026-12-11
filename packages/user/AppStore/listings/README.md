# Listings of apps that are installed as packages

An app installed as a package has no app folder in the file store, so its
listing cannot ride in one (`../STORE.md`). Until packages carry a
listing, each folder here is a LISTING ONLY for one of the network's own
apps whose site is kept in the file store: `profile.json` and `appstore/`.

    psibase files upload ./tokens -S tokens --to /listing -a <node>
    psibase files list   ./tokens -S tokens --to /listing -a <node>

The store ties the row to the site the account has when it is listed, so
it is sent again after the package is upgraded.
