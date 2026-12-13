// NEW MAIL, SAID TO THE PERSON. The plugin decides WHETHER (the person's setting: all, what reaches the inbox,
// never; it says `arrived` only for those); this says HOW, on this device:
//
// - the page is shown: a line in the page (the toast);
// - the page is not shown and ChainMail has a tab or a window of its own (installed, or opened by its address) and
//   the person allowed it: a notice of the device's (the Notification API), which brings the page forward;
// - the page is not shown and it is in the dock's frame: nothing of its own. A browser gives a framed page of
//   another origin no notices; that is the dock's to offer (written down for the dock's owner).
//
// Several that arrive together (a first reading of the mailbox) are ONE notice that says how many.

export type Arrived = { from: string; subject: string; thread: string };

export type Notice = { title: string; body: string; thread: string };

/** What is said for what arrived together. */
export const noticeOf = (arrived: Arrived[]): Notice | undefined => {
    if (arrived.length === 0) return undefined;
    if (arrived.length === 1) return { title: `New mail from ${arrived[0].from}`, body: arrived[0].subject || "(no subject)", thread: arrived[0].thread };
    const senders = [...new Set(arrived.map((a) => a.from))];
    const who = senders.length <= 2 ? senders.join(" and ") : `${senders[0]}, ${senders[1]} and ${senders.length - 2} more`;
    return { title: `${arrived.length} new messages`, body: `From ${who}`, thread: "" };
};

/** Whether this device may show notices of its own, as the browser says: "no" where it has none to give. */
export type Leave = "granted" | "denied" | "default" | "no";

export interface Device {
    shown(): boolean;
    leave(): Leave;
    /** The device's notice; `open` when the person presses it. */
    show(notice: Notice, open: () => void): void;
}

export const browserDevice = (ownTab: boolean): Device => ({
    shown: () => document.visibilityState === "visible",
    leave: () => (ownTab && typeof Notification !== "undefined" ? Notification.permission : "no"),
    show: (notice, open) => {
        // (One notice at a time for ChainMail: a newer one takes the older one's place.)
        const made = new Notification(notice.title, { body: notice.body, tag: "chainmail" });
        made.onclick = () => (window.focus(), open(), made.close());
    },
});

/** Asks the person, once, by their own press. */
export const askLeave = async (): Promise<Leave> => (typeof Notification === "undefined" ? "no" : await Notification.requestPermission());

/**
 * Collects what arrives within `wait` ms and says it once: in the page (`say`) when it is shown, else by the
 * device where it may. Returns what the plugin's `arrived` is given to, and how to stop.
 */
export const makeTeller = (deps: { device: Device; say(words: string, thread: string): void; open(thread: string): void; wait?: number; later?: (work: () => void, ms: number) => unknown }) => {
    let held: Arrived[] = [];
    let waiting = false;
    const later = deps.later ?? ((work, ms) => setTimeout(work, ms));
    const tell = () => {
        waiting = false;
        const notice = noticeOf(held);
        held = [];
        if (!notice) return;
        if (deps.device.shown()) return deps.say(notice.thread ? `${notice.title}: ${notice.body}` : `${notice.title}. ${notice.body}`, notice.thread);
        if (deps.device.leave() === "granted") deps.device.show(notice, () => deps.open(notice.thread));
    };
    return (arrived: Arrived) => {
        held.push(arrived);
        if (waiting) return;
        waiting = true;
        later(tell, deps.wait ?? 600);
    };
};
