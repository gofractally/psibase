// WHICH APPS THE TERMINAL OFFERS: those of these names whose site serves a text screen (`/cli/cli.wasm`), as the
// supervisor's host answers (`views`: it asks each site, and starts no plugin to learn it).
//
// A FIXED LIST OF NAMES, STILL: an app that is installed and serves a text screen is not offered until its name is
// added here. The proper form has no names: the terminal would ask which accounts' sites serve `/cli/cli.wasm`,
// and nothing answers that today (the sites service says whether ONE named account has a file; the host's `views`
// is asked about names, 32 at most). It needs a query that lists them.

/** The names asked about, in the order they are offered. (clpsi's own list, rust/clpsi/src/apps.rs `candidates`, and the apps since: `psi`, `accounts`.) */
export const CANDIDATES: readonly string[] = ["www", "tokens", "bridge", "profiles", "vserver", "nft", "sites", "contacts", "ipfs", "invite", "psi", "accounts"];

/** How many names the host answers about in one question (Supervisor host.ts `views`). */
export const ASKED_AT_MOST = 32;
