// DUMMY HOOKS: the page against memory, with no node, no plugin, no vault
// and no video. What the address says decides what they answer, so that
// every state of the page can be looked at:
//   ?account=alice   who is signed in ("" or absent: nobody)
//   ?framed=1        as inside the dock (also true when the page really is in a frame)
//   ?rtc=0           a browser that cannot share (no RTCPeerConnection)
//   ?gate=1          a node that asks for a sign-in before it answers a guest more
//   ?instant=1       the player reports a whole video at once (for pictures)
//   ?unsaved=1       the files cannot be written now
// THE SETTING IS REAL: common-lib's own `openSettings`, with a seal and a
// store that are memory of this tab (sessionStorage, so that a reload
// reads what was "written"), and the cache in localStorage as in the app.
import { openSettings } from "/common/common-lib.js";
import { browserCanShare } from "../src/sharing.mjs";

const params = new URLSearchParams(location.search);
const account = params.get("account") ?? "";
const block = (n) => `01551220${n.toString(16).padStart(2, "0").repeat(32)}`;
const VIDEOS = [
    { id: "4", owner: "bob", title: "Harbour at first light", read: 2, duration_ms: 60_000, width: 640, height: 360 },
    { id: "3", owner: "alice", title: "Notes for the listed few", read: 3, duration_ms: 754_000, width: 1280, height: 720 },
    { id: "2", owner: "alice", title: "Bread, start to finish", read: 2, duration_ms: 3_723_000, width: 1280, height: 720 },
    { id: "1", owner: "carol", title: "A public welcome", read: 1, duration_ms: 95_000, width: 640, height: 360 },
].map((video) => ({ ...video, manifest: block(Number(video.id)), thumbnail: "", description: "", hosts: ["hosta"], bytes: "7521747", published: 2_000_000_000 }));

/** Who is answered a record: the queries' own rule (query-service/src/lib.rs). */
const mayRead = (video) => (account === "" ? video.read === 1 : video.read !== 3 || video.owner === account);

const kept = (name) => `psitube-mock:${account}:${name}`;
/** A stand-in for the vault: NOT ENCRYPTION, only bytes that are not the document's own, so that a seal left out shows. */
const seal = {
    seal: async (plain) => Uint8Array.from(plain, (b) => b ^ 0x5a),
    open: async (sealed) => Uint8Array.from(sealed, (b) => b ^ 0x5a),
};
const store = {
    read: async () => {
        const text = sessionStorage.getItem(kept("file"));
        return text === null ? null : Uint8Array.from(atob(text), (c) => c.charCodeAt(0));
    },
    write: async (bytes) => {
        if (params.get("unsaved") === "1") throw new Error("the files cannot be reached");
        sessionStorage.setItem(kept("file"), btoa(String.fromCharCode(...bytes)));
    },
};

/** The dummy player: no video, no connection. It reports 30 segments; with sharing, 14 of them from viewers. */
const play = (video, { sharing, frame }, tell) => {
    const total = 30;
    const fromPeer = (n) => sharing && n >= 3 && n % 2 === 1; // 3, 5, … 29: 14 of 30
    let played = 0;
    let peers = 0;
    const step = () => {
        if (played === total) return clearInterval(timer);
        played++;
        if (fromPeer(played)) peers++;
        tell({ played, peers });
    };
    frame.dataset.sharing = sharing ? "on" : "off";
    const timer = params.get("instant") === "1" ? null : setInterval(step, 300);
    if (timer === null) while (played < total) step();
    return () => clearInterval(timer);
};

export const hooks = {
    account,
    framed: params.get("framed") === "1" || window.parent !== window,
    canShare: params.get("rtc") === "0" ? false : browserCanShare(globalThis),
    openSettings,
    seal: account ? seal : undefined,
    store: account ? store : undefined,
    cache: { read: () => localStorage.getItem(kept("cache")), write: (text) => localStorage.setItem(kept("cache"), text) },
    latest: async () => ({ videos: params.get("gate") === "1" && account === "" ? [] : VIDEOS.filter(mayRead), signIn: params.get("gate") === "1" && account === "" }),
    video: async (id) => VIDEOS.find((video) => video.id === id && mayRead(video) && !(params.get("gate") === "1" && account === "")) ?? null,
    play,
    signIn: () => {
        params.set("account", "alice");
        location.search = params.toString();
    },
};
