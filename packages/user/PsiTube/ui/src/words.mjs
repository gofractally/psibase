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

/**
 * REACHING A HOST (DESIGN.md, 10.2). A video's bytes are at a host; this app
 * contacts one only after the person said yes to Home, which asks in its
 * own bar and only after a press. Nothing is asked of the host before.
 */
export const REACH = {
    kept: (domain) => `This video is kept at ${domain}.`,
    will_keep: (domain) => `The video will be kept at ${domain}.`,
    not_yet: "PsiTube has not been allowed to contact that host for your account. Nothing has been asked of it. When you press the button, Home asks you.",
    // A HOST THAT IS NEITHER ONE OF THE PERSON'S OWN NOR A PRODUCER'S (DESIGN.md, 10.2): what saying yes means, said
    // BEFORE the button. (Own hosts and producers' hosts are reached with no question: the dock answers yes for them.)
    other: "This host is not one of yours and is not run by a producer of this network. If you allow it, it sees your network address and your account, and you pay it for what you watch from it.",
    allow: (domain) => `Allow PsiTube to contact ${domain}`,
    // (Home does not say why to the page: the page says what Home's rules are.)
    no: "Home did not allow it, and nothing was asked of the host. Home asks only about a host that is on your own list of hosts, and does not ask again after you said no; your list and your answers are in Home, under Hosts.",
    no_dock: "A host is contacted through Home. Open PsiTube in Home to watch.",
    nowhere: "This video is kept at no host that can be reached now.",
};

/** The screen that publishes a video already prepared (DESIGN.md, 7.3). */
export const PUBLISH = {
    name: "Publish a video",
    lead: "Choose the files of a video that is already prepared: its manifest, its init and its segments. This browser does not prepare video yet.",
    files: "The prepared video's files",
    title: "Title",
    host: "Keep it at",
    no_hosts: "You have no host to keep a video at. Choose one in Home, under Hosts.",
    who: "Who can watch",
    signed_in: "Anyone signed in",
    only_me: "Only you, for now",
    pays: "You pay the host for keeping the video. Each viewer pays the host for what they watch from it.",
    pays_me: "You pay the host for keeping the video, and for what you watch from it.",
    go: "Publish",
    storing: (done, total) => `Stored ${done} of ${total} files at the host`,
    adopting: "Telling the host to keep them…",
    publishing: "Publishing…",
    too_big: (name) => `${name} is larger than 1,040,000 bytes: a prepared video's files are each at most that.`,
    need: "Choose the files and give the video a title.",
    failed: (why) => `The video was not published: ${why}`,
};
/** The most bytes one block has (`psitube_core::MAX_BLOCK`). */
export const MAX_BLOCK = 1_040_000;
