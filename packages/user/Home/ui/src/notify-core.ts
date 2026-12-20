// HOME · THE SYSTEM'S OWN NOTIFICATIONS FOR WHAT THE APPS TELL, and the one switch for them ("Notifications").
//
// A NOTICE THAT IS NEW (an app's follower hands it as `announced`: badges.ts `announce`) WHILE HOME'S WINDOW IS OUT OF
// SIGHT is raised as the system's own notification:
//   - THE TITLE IS THE APP'S LISTED NAME, which Home sets; the body is the notice's title and its text, the app's own
//     words, which a notification shows as plain text.
//   - ONE FOR EACH (account, app, notice), NEVER TWICE: the follower hands a notice on once, and what was raised here
//     is remembered as well; the notification's tag is the three, so the system itself holds one.
//   - A PRESS ON IT brings Home's window forward and opens the notice's place, as a press on its row of the list does
//     (where the account it was raised for is still the one signed in; otherwise the window alone comes forward).
//   - NOTHING IS RAISED WHILE THE WINDOW IS IN SIGHT: the bell's number says it there.
//
// THE BROWSER'S PERMISSION IS ASKED ONLY BY A PRESS (`notifyPress`): the switch "Notifications" in Home's settings, and
// the row at the top of the list of alerts while the person was never asked. What the switch shows (`notifyState`):
//   "none"     this browser has no such notifications: there is no switch and no row
//   "ask"      the person was never asked: the switch is off, and a press asks the browser
//   "on"       allowed, and not switched off here
//   "off"      allowed in the browser, switched off here by the person (kept on this device): a press turns it on
//   "refused"  the person refused the browser's question: the switch is off and cannot be pressed; only the browser's
//              own settings can change that
// NO SERVER PUSH, and nothing while the browser is closed: what is raised comes from a page that is open.
//
// Nothing here touches a page: the browser's `Notification`, whether the window is hidden, and what a press opens are
// handed in.

/** A notification that was raised, as far as Home touches it. */
export type Raised = { onclick: ((this: never, event: never) => unknown) | null; close?: () => void };
/** The browser's `Notification`, as far as Home uses it. */
export type Device = { readonly permission: string; requestPermission(): Promise<string>; new (title: string, options: { body: string; tag: string }): Raised };

export type NotifyState = "none" | "ask" | "on" | "off" | "refused";

/** What the switch shows: from the browser's own word, and whether the person switched Home's notifications off on this device. */
export const notifyState = (device: Pick<Device, "permission"> | undefined, switchedOff: boolean): NotifyState => {
    if (!device) return "none";
    if (device.permission === "denied") return "refused";
    if (device.permission !== "granted") return "ask";
    return switchedOff ? "off" : "on";
};

/** Where a device keeps that the person switched Home's notifications off (nothing is kept while they are on). */
export const NOTIFY_KEY = "home.notify.v1";
export type NotifyKept = { off(): boolean; turn(on: boolean): void };
/** The switch as a device keeps it, in `storage`. A browser that keeps nothing: it is on for as long as the browser allows. */
export const keptNotify = (storage: Pick<Storage, "getItem" | "setItem" | "removeItem">): NotifyKept => ({
    off() {
        try {
            return storage.getItem(NOTIFY_KEY) === "off";
        } catch {
            return false;
        }
    },
    turn(on) {
        try {
            if (on) storage.removeItem(NOTIFY_KEY);
            else storage.setItem(NOTIFY_KEY, "off");
        } catch {
            // (Nothing is kept.)
        }
    },
});

/**
 * THE SWITCH WAS PRESSED. Never asked: the browser asks the person, now, in the press itself (the one place the
 * permission is asked for); allowed, it is on. On: switched off here. Off: on again. Refused, or no notifications in
 * this browser: a press changes nothing. Resolves when the browser has its answer; what the switch shows then is
 * `notifyState` again.
 */
export const notifyPress = async (device: Device | undefined, kept: NotifyKept): Promise<void> => {
    const state = notifyState(device, kept.off());
    if (state === "on") return kept.turn(false);
    if (state === "off") return kept.turn(true);
    if (state !== "ask" || !device) return;
    try {
        // (Asked for before anything is awaited: a browser lets a page ask only in the press's own turn.)
        const answer = await device.requestPermission();
        // (Allowed now: on, whatever was kept from a time the browser allowed it before.)
        if (answer === "granted") kept.turn(true);
    } catch {
        // (A browser that will not ask: nothing changed.)
    }
};

/** The most notices remembered as raised: beyond it the oldest are forgotten (the follower hands none of them on again). */
export const RAISED_MOST = 512;

export type NotifierDeps = {
    /** The browser's `Notification`, where it has one. */
    device(): Device | undefined;
    /** The person switched Home's notifications off on this device. */
    switchedOff(): boolean;
    /** Home's window is out of sight (`document.visibilityState` is "hidden"). */
    hidden(): boolean;
    /** Who is signed in, in the one text an account has however it is spelled (its number); "": nobody. */
    who(): string;
    /** The app's listed name, as Home draws it. */
    name(app: string): string;
    /** Home's window is brought forward. */
    focus(): void;
    /** The notice `id` of `app` is opened, as a press on its row of the list opens it. */
    open(app: string, id: string): void;
};

/** What a notification says under its app's name: the notice's title, and under it its text. */
export const bodyOf = (notice: { title: string; text: string }): string => [notice.title, notice.text].filter((line) => line !== "").join("\n");

export const notifier = (deps: NotifierDeps) => {
    const raised = new Set<string>();
    return {
        /** THE NOTICES OF `app` THAT ARE NEW, newest first (badges.ts `announce`): each is raised where the window is out of sight and the switch is on. */
        announce(app: string, notices: readonly { id: bigint; title: string; text: string }[]): void {
            if (!deps.hidden()) return;
            const device = deps.device();
            const who = deps.who();
            if (!device || who === "" || notifyState(device, deps.switchedOff()) !== "on") return;
            // (The oldest first: the newest is raised last, and is the one on top.)
            for (const notice of [...notices].reverse()) {
                const of = `${who} ${app} ${notice.id}`;
                if (raised.has(of)) continue;
                raised.add(of);
                if (raised.size > RAISED_MOST) raised.delete(raised.values().next().value as string);
                try {
                    const made = new device(deps.name(app), { body: bodyOf(notice), tag: `badge ${of}` });
                    made.onclick = () => {
                        deps.focus();
                        if (deps.who() === who) deps.open(app, String(notice.id));
                        made.close?.();
                    };
                } catch {
                    // (A browser that raises them only through its service worker: nothing is raised.)
                }
            }
        },
    };
};
export type Notifier = ReturnType<typeof notifier>;
