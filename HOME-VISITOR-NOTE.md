# A visitor, Home and the App Store: three things found (2026-12-13)

Not part of any commit. Found while making the App Store public
(branch `claude/appstore-public`), on a DevDefault chain with the identity
gate on, in a headless browser with no cookies.

## 1. Home's welcome has no way to the store

A visitor at `home.<network>/` sees "Welcome. Sign in to open your apps."
and a "Sign in" button. `home.<network>/@appstore/` and
`home.<network>/@appstore/app/tokens` show the same welcome: no frame of
the store is made. The store itself is browsable at
`appstore.<network>/` (its page, the categories, an app's page with its
icon), but nothing on Home's first screen leads there. A "Browse the App
Store" on the welcome is a change in Home.

## 2. `/proxy/` refuses nobody's requests, so Home should frame the store's own page

With no cookies:

- `home.<network>/proxy/appstore/listing/tokens/icon` answers 401
- `home.<network>/proxy/appstore/graphql` answers 401 `{"error":"sign-in required"}`

The http service refuses every `/proxy/...` to somebody with no session,
whatever the app behind it (`servedSignedOut` in
`packages/system/HttpServer/src/HttpServer.cpp`); the store being public
does not change that. The dock asks for listing pictures that way
(`pictureOf` in `packages/user/Home/ui/src/store.ts`), so a dock drawn for
a visitor would have no pictures.

What is served to a visitor is the store's own host. So for a visitor Home
should frame the store's own page (`appstore.<network>/`), which answers
its queries and pictures itself, rather than draw the store's cards in the
dock through `/proxy/`. Not tried: whether the store's page loads inside
Home's frame for a visitor (the document is served; the page's content
policy names the dock as a frame's parent).

## 3. A fresh chain's store is empty

The store lists an app only after that app's own account uploaded its
listing folder and sent `list`
(`packages/user/AppStore/listings/README.md`):

    psibase files upload packages/user/AppStore/listings/tokens -S tokens --to /listing
    psibase files list   packages/user/AppStore/listings/tokens -S tokens --to /listing

On a new chain the upload fails with "tokens has no fuel": the app's
account needs fuel first. On the test chain I gave each account fuel from
the producer and listed tokens, appstore and contacts; ipfs and profiles
uploaded but printed no "listed" line, and I did not find out why.

On ProdDefault those accounts are the producers', so funding and listing
them needs transactions signed with the producers' authority, which the
production walk has no way to make yet. Until somebody does that at boot,
a visitor who opens the store sees the categories and no app.
