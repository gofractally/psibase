# Www: the network's landing page

ONE page, the same for everyone. Someone signed in gets it with their own
mark (the account's initial) and "Open Home" in place of a visitor's "Log in"
and "Sign up"; their apps are in Home, not here.

The page is static and has NO SESSION: it asks the network nothing about the
person, begins no round of signing in and frames nothing. Who is in front on
this device is read, by the script in the page's head and so before the first
picture, from the cookie of the network's domain that Home keeps for every
page (`psibase-preferences`, common-lib `preferences.ts`): its `now`, a name
(`Path=/; Domain=<network>; SameSite=Lax; Secure`, a year; a page can read it).
Home writes it as its account changes (`""` when the person signs out), and
the sign-in page writes `""` at "Sign out of this browser". Only a name that
is an account's is taken, as text; anything else is nobody. The cookie decides
nothing but which buttons the bar shows: "Open Home" is a plain link, and Home
does its own sign-in if it needs one.

OPEN: the landing design is always dark. The person's choice of Dark, Auto or
Light (the same cookie) is not honoured by this page's own drawing yet; a
light form of the design is its own task.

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
