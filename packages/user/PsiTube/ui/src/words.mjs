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

/** The page's own controls under a video it had to turn itself (turn.mjs). */
export const PLAYER = { play: "Play", pause: "Pause", sound_off: "Mute", sound_on: "Unmute", full: "Full screen", leave_full: "Leave full screen", place: "Place in the video" };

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
    lead: "Choose a video file. PsiTube publishes its own pictures and sound as they are, cut into pieces at the video's own key frames: nothing is converted, so the file must be H.264 video (with AAC sound, or none) in an MP4 or MOV file.",
    kind_file: "A video file (MP4 or MOV)",
    kind_prepared: "A video already prepared (its manifest, its init and its segments)",
    file: "The video file",
    files: "The prepared video's files",
    reading: "Reading the file…",
    cutting: (done, total) => `Prepared and stored ${done} of ${total} pieces at the host`,
    left_out: (what) => `Left out of the video: ${what}.`,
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
const megabytes = (bytes) => (bytes / 1_000_000).toFixed(1);
const CODECS = [[/^hvc1|^hev1/, "H.265 (HEVC)"], [/^vp09/, "VP9"], [/^av01/, "AV1"], [/^avc[13]\.6e/, "10-bit H.264"], [/^avc[13]\.(7a|f4)/, "H.264 in a studio colour format"], [/^mp4a\.6b|^mp4a\.69|^\.mp3/, "MP3"], [/^opus$/i, "Opus"], [/^ac-3|^ec-3/, "Dolby Digital"], [/^mp4a\.40\.(5|29)$/, "HE-AAC"]];
const codec = (text) => CODECS.find(([like]) => like.test(text))?.[1] ?? text;
/**
 * WHY A VIDEO FILE IS NOT PUBLISHED AS IT IS (`cut.mjs` refuses with a code and numbers): what is wrong with the
 * file, and what the person can do. Nothing was stored when any of these is said.
 */
export const CUT = {
    not_mp4: () => "This is not an MP4 or MOV video file.",
    cut_short: () => "This file is incomplete: it ends before its video does. Copy or download it again, then choose it.",
    damaged: () => "This file's index is damaged, so it cannot be read safely. Export it again from the app that made it.",
    stopped: () => "Reading this file stopped making progress, so it was given up. The file is probably damaged: export it again from the app that made it.",
    fragmented: () => "This file is already in fragments, as a browser's recorder or a streaming site writes them. PsiTube cannot cut those yet. Export it as an ordinary MP4.",
    too_big: ({ bytes }) => `This file is ${(bytes / 1_073_741_824).toFixed(1)} GB. A video file can be at most 4 GB.`,
    too_long: () => "This video is too long for one upload (it would be more than 4,094 pieces, or has more than a million frames). Publish it in parts.",
    no_video: () => "This file has no video in it.",
    no_key_frame: () => "This video does not begin with a key frame, so it cannot be cut without converting it. Export it again from the app that made it.",
    many_videos: ({ count }) => `This file holds ${count} videos. Export the one you mean as its own file.`,
    video_codec: (about) => `Its video is ${codec(about.codec)}. PsiTube publishes H.264 video as it is and does not convert. Convert the file to H.264 (8-bit), then choose it. (On an iPhone, new recordings are H.264 with Settings › Camera › Formats › Most Compatible.)`,
    audio_codec: (about) => `Its sound is ${codec(about.codec)}. PsiTube publishes AAC sound as it is and does not convert. Convert the file's sound to AAC, then choose it.`,
    key_frames_heavy: ({ bytes, seconds }) => `Between two of its key frames (${seconds.toFixed(1)} s) this video has ${megabytes(bytes)} MB, and one piece PsiTube stores holds at most 1.0 MB. PsiTube does not convert. Export it at a lower quality (a lower bitrate, or a smaller size such as 720p), then choose it.`,
    picture_heavy: ({ bytes }) => `One picture of this video is ${megabytes(bytes)} MB, and one piece PsiTube stores holds at most 1.0 MB. PsiTube does not convert. Export it at a lower quality (a lower bitrate, or a smaller size such as 720p), then choose it.`,
    key_frames_far: ({ seconds, most }) => `Its key frames are ${Math.round(seconds)} seconds apart, and PsiTube needs one at least every ${most} seconds to cut it. Export it again with a key frame every few seconds.`,
};

/** The most bytes one block has (`psitube_core::MAX_BLOCK`). */
export const MAX_BLOCK = 1_040_000;
