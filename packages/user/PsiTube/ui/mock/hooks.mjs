// DUMMY HOOKS: the page against memory, with no node, no plugin, no vault
// and no video. What the address says decides what they answer, so that
// every state of the page can be looked at:
//   ?account=alice   who is signed in ("" or absent: nobody)
//   ?framed=1        as inside the dock (also true when the page really is in a frame)
//   ?rtc=0           a browser that cannot share (no RTCPeerConnection)
//   ?gate=1          a node that asks for a sign-in before it answers a guest more
//   ?instant=1       the player reports a whole video at once (for pictures)
//   ?unsaved=1       the files cannot be written now
//   ?reach=no        the dock has not allowed this app to contact the host; a press on the button is answered yes
//   ?reach=refuse    the same, and the dock answers no
//   ?reach=nodock    the page is not in the dock
//   ?kind=own|producer|other   whose host the video is kept at. THE DOCK ANSWERS YES WITH NO QUESTION for the
//                    account's own hosts and for a producer's (the owner's rule, DESIGN 10.2), whatever ?reach says;
//                    for another registered host ?reach decides. Absent: not known (?reach decides).
//   ?kept=0          the video is kept at no host that can be reached
//   ?hosts=0         the account has no host of its own
//   ?bad=1           the host does not take the files as one video
// WHAT THE PAGE DID is written down in `window.mock` for the page's walk: every call of a hook that would contact a
// host or put a question, in order, with whether a press of the person was live when it was made.
// THE SETTING IS REAL: common-lib's own `openSettings`, with a seal and a
// store that are memory of this tab (sessionStorage, so that a reload
// reads what was "written"). Nothing else is kept: as in the app, every load reads the file.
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
        // (A read of the account's files takes a moment: a page that did not wait for it would show.)
        await new Promise((done) => setTimeout(done, 40));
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

const did = (window.mock = { calls: [], published: [], kept: [], cut: null, most: 0 });
let storing = 0;
const note = (what) => did.calls.push({ what, pressed: navigator.userActivation?.isActive === true });
const reach = params.get("reach") ?? "yes";
let allowed = reach === "yes";
const HOSTS = [{ account: "hosta", domain: "files.hosta.example" }, { account: "hostb", domain: "keep.harbour.example" }];
let stored = [];

export const hooks = {
    account,
    framed: params.get("framed") === "1" || window.parent !== window,
    canShare: params.get("rtc") === "0" ? false : browserCanShare(globalThis),
    openSettings,
    seal: account ? seal : undefined,
    store: account ? store : undefined,
    latest: async () => ({ videos: params.get("gate") === "1" && account === "" ? [] : VIDEOS.filter(mayRead), signIn: params.get("gate") === "1" && account === "" }),
    video: async (id) => VIDEOS.find((video) => video.id === id && mayRead(video) && !(params.get("gate") === "1" && account === "")) ?? null,
    play: (...all) => (note("play"), play(...all)),
    kept: async () => (params.get("kept") === "0" ? null : { ...HOSTS[0], ...(params.get("kind") ? { kind: params.get("kind") } : {}) }),
    mayReach: async () => (reach === "nodock" ? null : allowed || ["own", "producer"].includes(params.get("kind"))),
    askReach: async (domain) => {
        note(`ask ${domain}`);
        if (reach === "refuse") return false;
        return (allowed = true);
    },
    myHosts: async () => (params.get("hosts") === "0" ? [] : HOSTS),
    keep: async (host, bytes) => {
        note(`keep ${host}`);
        stored.push(bytes.length);
        // (What the page hands over is kept for the walk to look at, and how many were being stored at once.)
        did.kept.push(bytes);
        // (?keepbad=3: the host does not take the third piece.)
        if (did.kept.length === Number(params.get("keepbad"))) throw new Error("the host has no room for it");
        did.most = Math.max(did.most, ++storing);
        await new Promise((done) => setTimeout(done, 20));
        storing--;
        return `id-${did.kept.length}`;
    },
    write: async (host, cut) => {
        note(`write ${host}`);
        did.cut = cut;
    },
    // (?cutter=stuck: a thread that never answers, in the cutter's place, given up after a second and a half.)
    // (?span=1: the app's setting turned on, as only this page for working on it can.)
    span: params.get("span") === "1",
    cutter: params.get("cutter") === "stuck" ? { worker: new URL("./stuck-worker.mjs", import.meta.url), quiet_ms: 1500 } : undefined,
    adopt: async (host, read) => {
        note(`adopt ${host} ${read}`);
        if (params.get("bad") === "1") throw new Error("one manifest is adopted with its blocks: 0 were stored");
        const blocks = stored.length;
        stored = [];
        if (did.cut) return { manifest: block(9), duration_ms: did.cut.segments.reduce((sum, s) => sum + s.duration_ms, 0), width: did.cut.width, height: did.cut.height, bytes: "7521747", blocks };
        return { manifest: block(9), duration_ms: 60_000, width: 640, height: 360, bytes: "7521747", blocks };
    },
    giveUp: async (host) => (note(`give up ${host}`), (stored = [])),
    publish: async (video) => {
        note("publish");
        did.published.push(video);
        VIDEOS.unshift({ ...video, id: "5", owner: account, thumbnail: "", description: "", published: 2_000_000_100 });
    },
    signIn: () => {
        params.set("account", "alice");
        location.search = params.toString();
    },
};
