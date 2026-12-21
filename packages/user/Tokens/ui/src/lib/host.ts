// THE ONE PLACE the wallet's pages know where they run and how another
// app is reached. On a network a page runs in a frame of the network's
// home page (the dock): opened at the wallet's own address it hands the
// tab to Home before anything else (`onlyInHome`, src/main.tsx). Only on
// a developer's own server, which has no Home, is it the tab's own page.
// Nothing else in the wallet's pages builds another app's address or
// leaves the page.
//
// - Another app is reached by a PLAIN LINK (`appLink`): under the dock the
//   library hands it to the dock, which shows that app; at the top of a
//   tab the browser follows it. A page never calls `location.assign` with
//   another app's address.
// - A page that ends on a result another app waits for (an invoice
//   paid, a permission allowed, a deposit made) has ONE PLAIN LINK back
//   to that app and moves nobody by itself: the same rule.
// - THE QUESTION'S SHEET (`/approve.html`) starts only in a frame, and
//   there it does not navigate: its host takes the frame away when the
//   plugin says the request is decided. At the top of a tab it starts
//   nothing (src/approve/main.ts), so `leaveTo`, its way out of a tab of
//   its own, runs nowhere now: it goes with the sheet's clean-up
//   (gofractally/psibase#2892).

// (By its file: the library's index needs a browser, and this module is
// also read by tests that have none.)
import { cidText } from "../../../../CommonApi/common/packages/common-lib/src/cid";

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
 * THE QUESTION'S SHEET leaves for an address a RECORD of the wallet's
 * plugin gave (where a request came from), and nothing else calls this.
 * Under the dock a framed page does not navigate: its host takes the
 * frame away when the plugin says the request is decided, so this does
 * nothing there. (And the sheet no longer starts at the top of a tab, so
 * nothing reaches the `assign` below: kept until the sheet's clean-up.)
 */
export const leaveTo = (address: string, win: Window = window) => {
    if (framed(win)) return;
    win.location.assign(address);
};

// ---- a token's icon, a file of the Files app ----

/** The app that keeps files (the content store), as its host names it. */
const FILES_APP = "ipfs";

/**
 * AN APP AS THE WALLET'S WORDS NAME IT TO A PERSON: the Files app by its
 * name ("Files": its account, `ipfs`, is a word no person was shown),
 * any other by its account (`@exchange`), which is what its host says.
 */
export const appCalled = (app: string) =>
    app === FILES_APP ? "Files" : `@${app}`;

/**
 * A TOKEN'S ICON AS THE PLUGIN WRITES IT (`TokenInfo.icon`: the 36 bytes of
 * the image's content id, in hex digits; empty for none), as the page
 * holds it: the content id's TEXT, which is the image's name in the Files
 * app. Empty: no icon (and what is not 36 bytes of hex is none: a token
 * is drawn with its lettered disc rather than not at all).
 */
export const iconOf = (written: string | readonly number[] | Uint8Array): string => {
    // (A live query's answer has the bytes themselves: nothing is hex on
    // the way. A call's answer writes them in hex.)
    if (typeof written !== "string") {
        const bytes = Uint8Array.from(written);
        return bytes.length === 36 ? cidText(bytes) : "";
    }
    if (!/^([0-9a-fA-F]{2}){36}$/.test(written)) return "";
    const bytes = Uint8Array.from(written.match(/../g)!, (pair) => parseInt(pair, 16));
    return cidText(bytes);
};

/**
 * WHERE AN ICON IS LOADED FROM. The image is a file of the Files app, named
 * by its content id: `https://ipfs.<network>/ipfs/<content id>`. A PAGE OF
 * THIS NETWORK ASKS FOR IT THROUGH ITS OWN HOST,
 * `/proxy/ipfs/ipfs/<content id>`: the node refuses what one app's page
 * asks of another app's host (403, "a page may not ask another app's host;
 * use /proxy/<service>/ on its own host"), a picture included, so an image
 * addressed at the Files host is never drawn on the wallet's page. The
 * address names the bytes themselves, so a replaced icon is another address
 * and nothing stale is ever shown from cache.
 */
export const iconAddress = (icon: string, from: string = window.location.href) =>
    `${new URL(from).origin}/proxy/${FILES_APP}/ipfs/${icon}`;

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
