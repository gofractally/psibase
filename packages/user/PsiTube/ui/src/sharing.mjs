// THE SETTING `peer_sharing` AND WHAT FOLLOWS FROM IT. No drawing here.
//
// The setting is the person's, kept the way every app's settings are: a
// file in their own Files (`@<account>/apps/psitube/settings`), sealed by
// the vault with this app's own key, through common-lib `openSettings`.
// IT IS OFF UNTIL THE PERSON TURNS IT ON: absent, unreadable, or anything
// but the value `true` is off.
import { fromHost, fromViewers, paysForSent, whoPays } from "./words.mjs";

export const APP = "psitube";
export const SETTINGS_FILE = "settings";
export const DEFAULTS = Object.freeze({ peer_sharing: false });

/** What is taken of a settings document read from anywhere: only a real `true` turns sharing on. */
export const clean = (values) => (values && values.peer_sharing === true ? { peer_sharing: true } : {});

/**
 * The person's PsiTube settings. `openSettings`: common-lib's. `seal`,
 * `store`: the vault's two calls and the file (absent: nothing is kept).
 *
 * NOTHING IS KEPT IN THE BROWSER, in any store of the device: an app keeps
 * settings in the account's files and nowhere else.
 * The copy common-lib works from is this page's own memory, gone with the
 * page: every load reads the file, and until it has, the defaults stand
 * (sharing off).
 */
export const openPsiTubeSettings = ({ openSettings, account, seal, store }) => {
    let copy = null;
    return openSettings({ account, app: APP, name: SETTINGS_FILE, defaults: { ...DEFAULTS }, clean, cache: { read: () => copy, write: (text) => void (copy = text) }, seal, store });
};

/**
 * WHERE SHARING STANDS for this person in this browser:
 *   "unavailable"  the browser has no RTCPeerConnection: sharing is not offered at all;
 *   "guest"        nobody is signed in: a swarm pass names an account, so there is none to have;
 *   "off" / "on"   the person's setting.
 * The order matters: a setting that says on does nothing where sharing cannot be had.
 */
export const sharingState = ({ account, canShare, values }) => {
    if (!canShare) return "unavailable";
    if (!account) return "guest";
    return values?.peer_sharing === true ? "on" : "off";
};

/**
 * The sentence about paying, under the player. With sharing on and
 * something taken, it counts what the host sent; otherwise the general
 * sentence for this video and this person.
 */
export const paysLine = (state, counts, video, me) => {
    const played = Math.max(0, Math.trunc(counts?.played ?? 0));
    if (state !== "on" || played === 0) return whoPays(video, me);
    const peers = Math.min(played, Math.max(0, Math.trunc(counts.peers ?? 0)));
    return paysForSent(video, me, played - peers);
};

/** Whether the player may load the sharing library and ask for a swarm pass at all. */
export const mayShare = (state) => state === "on";

/** Whether the browser can share at all (rule P4): asked of the browser, never assumed. */
export const browserCanShare = (scope) => typeof scope?.RTCPeerConnection === "function";

/**
 * The line under the player. `counts`: `{ total, played, peers }`: the
 * video's segments, how many the player has taken so far, and how many of
 * those came from other viewers. Null: nothing was taken yet.
 */
export const sourceLine = (state, counts) => {
    const played = Math.max(0, Math.trunc(counts?.played ?? 0));
    if (played === 0) return null;
    const peers = Math.min(played, Math.max(0, Math.trunc(counts.peers ?? 0)));
    return state === "on" ? fromViewers(peers, played) : fromHost(played);
};
