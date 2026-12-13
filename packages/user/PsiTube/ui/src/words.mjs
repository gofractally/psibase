// EVERY SENTENCE THE PAGE SAYS about sharing video between viewers and about
// who pays, in one place (DESIGN.md: rule R3, sections 3.4 and 5). The
// terminal view says the who-pays sentences in the same words
// (cli-view/src/lib.rs, `who_pays`).

export const SHARING_NAME = "Share video with other viewers";

/** What the opt-in screen says, in order. Nothing here depends on the video. */
export const OPT_IN = {
    off: "It is off. Every segment of a video comes from the host, and you pay the host for what you watch from it.",
    on: "It is on. Segments come from other viewers when they have them, and from the host when they do not.",
    does_title: "What turning it on does",
    does: [
        "Segments of a video come from other people watching it, when they have them. The host does not charge you for those.",
        "Your device gives the segments it has to other viewers while you watch. That uses your upload.",
        "When no viewer has a segment in time, it comes from the host as before, and you pay the host for it.",
    ],
    seen_title: "What other people can see",
    seen: [
        "Other viewers of the same video see your network address (your IP address) and can tell that you are watching that video.",
        "The network's tracker, which runs on the network's own nodes, sees your account and which video you are watching. No outside service is used.",
    ],
    checked: "Every segment from another viewer is checked against the video's own record before it is played. Another viewer cannot change what you see.",
    example_title: "While you watch, the player says where the segments came from, like this:",
    kept: "It stays off until you turn it on here, and you can turn it off again at any time. Your choice is kept in your own files, sealed, and follows your account to your other devices.",
    turn_on: "Turn on sharing",
    turn_off: "Turn off sharing",
    keep_off: "Keep it off",
    done: "Done",
    unavailable: "This browser cannot share video with other viewers. Every segment comes from the host.",
    guest: "Sign in to share video with other viewers.",
    not_saved: "Your choice holds on this device. It could not be written to your files yet, and will be the next time they can be reached.",
};

/** "14 of 30 segments came from other viewers". */
export const fromViewers = (peers, total) => `${peers} of ${total} ${total === 1 ? "segment" : "segments"} came from other viewers`;

/** With sharing off, or where it cannot be had: every segment is the host's. */
export const fromHost = (total) => (total === 1 ? "The 1 segment came from the host" : `All ${total} segments came from the host`);

/**
 * WHO MAY WATCH AND WHO PAYS THE HOST, for the account `me` looking at
 * `video`. THE HOST'S RULE (`wire::read::pays`): whoever is signed in pays
 * for what they read, at every level; the owner pays only for a public
 * video read by somebody who is not signed in (`me` is "").
 */
export const whoPays = (video, me) => {
    const mine = me !== "" && video.owner === me;
    if (video.read === 1) return mine ? "Anyone can watch this. You pay the host for views by people who are not signed in." : me !== "" ? "Anyone can watch this. You pay the host for what you watch from it." : "Anyone can watch this. The channel pays the host for what you watch.";
    if (video.read === 2) return mine ? "Anyone signed in can watch. Each viewer pays the host for what they take from it." : "You pay the host for what you watch from it.";
    return mine ? "Only the accounts you listed at the host can watch. Each pays the host for what they take." : "Only listed accounts can watch.";
};

/**
 * Who pays, UNDER A PLAY WITH SHARING ON: only what the host itself sent is
 * paid for, so the count is said ("You pay the host for the 16 it sent.").
 * `host`: how many of the segments taken so far the host sent.
 */
export const paysForSent = (video, me, host) => {
    const payer = video.read === 1 && me === "" ? "The channel pays" : "You pay";
    return host === 0 ? `The host sent none of them, so ${payer === "You pay" ? "you pay" : "the channel pays"} it nothing for them.` : `${payer} the host for the ${host} it sent.`;
};

export const SIGN_IN_TO_BROWSE = "Sign in to keep browsing";
export const SIGN_IN = "Sign in";
