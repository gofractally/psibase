// THE ONE PLACE the wallet's pages know where they run and how another
// app is reached. A page runs either at the top of the wallet's own host
// or in a frame of the network's home page (the dock); nothing else in
// the wallet's pages builds another app's address or leaves the page.
//
// - Another app is reached by a PLAIN LINK (`appLink`): on the wallet's
//   own host the browser follows it; under the dock the library hands it
//   to the dock, which shows that app. A page never calls
//   `location.assign` with another app's address.
// - A page that must go back to where a request came from (`leaveTo`)
//   does so here, so that the day the host does it (the dock takes the
//   frame away; `host::dismiss_to`) is a change to this file alone.

/** The account of the app this page is of: the first label of its host. */
export const thisApp = (host: string = window.location.hostname) =>
    host.split(".")[0];

/** The network's host, without any app: "open.localhost:8080". */
export const rootHost = (host: string = window.location.host) =>
    host.split(".").slice(1).join(".");

/** Whether this page is shown in a frame (of the dock) and not at the top. */
export const framed = (win: Window = window) => {
    try {
        return win.self !== win.top;
    } catch {
        return true;
    }
};

/** The address of a page of another app of this network, for a plain link. */
export const appLink = (
    app: string,
    path = "/",
    from: string = window.location.href,
) => {
    const here = new URL(from);
    return `${here.protocol}//${app}.${rootHost(here.host)}/${path.replace(/^\/+/, "")}`;
};

/**
 * Leaves this page for an address a RECORD of the wallet's plugin gave
 * (where a request came from). Under the dock a framed page does not
 * navigate: its host takes the frame away when the plugin says the
 * request is decided, so this does nothing there.
 */
export const leaveTo = (address: string, win: Window = window) => {
    if (framed(win)) return;
    win.location.assign(address);
};

// ---- an account on another network ----

/**
 * A receiver on ANOTHER network, as a person writes one:
 * `bob@closed.localhost`. The name is an account name; the network is a
 * host (letters, digits, dots and hyphens, with an optional port).
 */
const ELSEWHERE =
    /^((?=.{1,24}@)[a-z0-9]+(?:-[a-z0-9]+)*)@([a-z0-9]([a-z0-9-]*[a-z0-9])?(\.[a-z0-9]([a-z0-9-]*[a-z0-9])?)*(:\d{1,5})?)$/;

export type Elsewhere = { name: string; network: string };

/** `bob@closed.localhost` as its two parts; null for anything else. */
export const elsewhere = (typed: string): Elsewhere | null => {
    const found = ELSEWHERE.exec(typed.trim().toLowerCase());
    return found ? { name: found[1], network: found[2] } : null;
};

/**
 * Whether `network` is this very network, so that `bob@<here>` is just
 * `bob`. (Ports are not compared: a person leaves them out.)
 */
export const isHere = (network: string, root: string = rootHost()) =>
    network.split(":")[0] === root.split(":")[0];

/**
 * THE HAND-OVER TO THE BRIDGE: a send to an account on another network
 * is the bridge's to do. The wallet's form gives it what the person
 * typed (who, which token, how much), and the bridge's own form opens
 * already filled.
 */
export const bridgeSendLink = (
    to: Elsewhere,
    token: number,
    amount: string,
    from: string = window.location.href,
) => {
    const query = new URLSearchParams({
        to: `${to.name}@${to.network}`,
        token: String(token),
        amount,
    });
    return appLink("bridge", `/?${query}`, from);
};
