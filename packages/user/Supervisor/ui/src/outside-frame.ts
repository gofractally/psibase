// THE FRAME THAT CONTACTS HOSTS OUTSIDE THE NETWORK (gofractally/psibase#2456;
// ../../OUTSIDE-HOSTS.md). `/outside.html` is the one page of the
// supervisor's whose policy has `https:` in `connect-src`, and this file is
// all it runs. It is a child frame of `/host.html` (host/outside-client.ts),
// which hands it one request at a time.
//
// WHY A PAGE OF ITS OWN: `/host.html` also runs the legacy supervisor when a
// transaction is signed, and that gives its privileged plugins a synchronous
// request to any address the page's policy allows (plugin/plugin-host.ts,
// `sendRequest`). Opening `/host.html` to `https:` would have opened that
// too. Nothing but the lines below runs here.
//
// IT TRUSTS NOBODY'S WORD THAT A HOST IS ALLOWED: it reads the user's list
// itself (host/outside-store.ts; the same database, the same storage
// partition as its parent) and refuses what is not on it. So whoever frames
// this page reaches only what the user allowed, for the app and plugin the
// user allowed it for.
//
// IT ANSWERS ONLY ITS OWN PARENT, ONLY A PARENT OF ITS OWN ORIGIN: the port it is asked on is handed to that
// window and no other (host/outside.ts `serveOutside`, which also says why it is a port).
import { serveOutside } from "./host/outside";
import { idbOutside } from "./host/outside-store";

// (A statement of the script's first run, on purpose: host/outside.ts says what an engine does with a later one.)
serveOutside(window, idbOutside(indexedDB).has);
