# Www: the network's landing page

ONE page, the same for everyone. Someone signed in gets it with their own
mark and "Open Home" in place of a visitor's "Log in" and "Sign up"
(`ui/src/account-part.ts`); their apps are in Home, not here. The page is
static: it asks its own host who the session is for (`/common/whoami`, a
name) and nothing else of the network.

`www` is an account with a public site, as any app is: the page (`ui/`) is
kept in Files (`site-store = "files"`, the folder `site` of the account's
files in `ipfs`), with its policy as the file `site-settings/_csp`, and the
host of the network's name is redirected to it (Branding's `setNetworkName`).
The service (`service/`) answers which apps are installed and, for everything
else, the folder; the client side is described in `client-plugin/README.md`.

The page's documents are stored Brotli-compressed, as every file of a site
in Files is where that saves 5% (Ipfs/SITES.md). So a client that does not
take Brotli gets 406 for the page (Files' rule); browsers are unaffected.
`/robots.txt` is short enough to be stored as it is and is answered to any
client.
