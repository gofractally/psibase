// HOME · THE CHAIN'S TIME, OR NOT KNOWN: the one place in Home that says it.
//
// WHO SAYS IT. No page is passed a block's time: the supervisor hands it to client plugins only, with each update of a
// subscription (`host::Update.time`, seconds since 1970; doc client-plugins.md, "An update says when its block was").
// Home's own client plugin follows the chain's head for it (client-plugin/src/lib.rs) and says it to Home's own page
// and to nobody else: `chain_time` answers the time of the newest block it was told of (none: it was told none), and
// its event `chain_time_changed` says each later one.
//
// WHAT IS SAID HERE (`chainClock`): that time, or NOT_KNOWN until one was said. NOTHING ELSE IS A TIME: not the
// device's clock, and not a guess from a block's number. While it is not known Home follows no app's badge and shows
// no count and no alert (badges.ts): a notice cannot be placed in time, so nothing of any app is said.
//   - IT GOES ON AND NEVER BACK. A time that is not later than the one known is not taken; and "none" after a time
//     (the plugin's stream ended, its host lost the network) takes nothing back: the chain was at least that far.
//   - NO TIMER AND NO POLLING. The plugin is asked ONCE each time Home's own host comes to say it is live (its first
//     word of it, another session of it, connected again after it said it was not: `hostSaid`, by the Carrier's word
//     that comes after what was asked of the session before was ended), while somebody wants the time
//     (`want`): the plugin there follows the head from the question on. Every other time comes by the plugin's event,
//     a block at a time, heard for as long as somebody wants the time. Wanted again after a while it was not: asked
//     again, once (what the plugin said meanwhile was not heard).
//   - A QUESTION THAT FAILS IS "NOT KNOWN YET", silently: a plugin with no such method, a host that could not start.
//     Nothing is shown, logged or asked again for it.
//
// A NODE AT ITS LIMIT, OR A CONNECTION THAT IS LOST (`hostLost`): Home's own host was connected to the network and
// says it is not any more (host-link.ts: the one judgment of it, which the fuel bar goes by). The supervisor tells the
// plugin of no block then, so no time comes by itself (`followed` says so). THE TIME IS THEN READ AT A MOMENT, BY ONE
// ORDINARY REQUEST OF THE NODE'S HEAD (`head`), AND AT NOTHING ELSE:
//   - A MOMENT (`moment`) is the page's to name (badges.ts: the page's start for whoever is signed in, an app brought
//     forward, the list of alerts opened, another account in use). NEVER A CLOCK: nothing here waits, and a request
//     that fails is not made again; nothing is known by it, as before it.
//   - ONE REQUEST AT A TIME: a moment while one is under way waits for that one, and no second is made.
//   - WHILE THE HOST IS CONNECTED A MOMENT REQUESTS NOTHING: the plugin's road is the one. A moment that comes before
//     the plugin has said any time (the page's start) is OWED: it is served by the plugin's first time, or, where the
//     host says first that it is not connected, by the one request then.
//   - What the request says is taken as what the plugin says is: later than the time known, or not at all.

/** Home's question of its own client plugin: the time of the newest block it was told of, in seconds; none: it was told none. */
export const CHAIN_TIME = "chain_time";
/** The plugin's event to Home's page: a later block's time (`time`, in seconds). */
export const CHAIN_TIME_CHANGED = "chain_time_changed";
/** The chain's time is not known: nothing has said one. */
export const NOT_KNOWN = "not known";
export type ChainTime = number | typeof NOT_KNOWN;

/** What was said of the time, held to the form: whole seconds, above 0, within 32 bits. Anything else says no time. */
export const timeSaid = (said: unknown): ChainTime => (typeof said === "number" && Number.isInteger(said) && said > 0 && said <= 0xffff_ffff ? said : NOT_KNOWN);

export type ChainClockDeps = {
    /** Home's question `chain_time` of its own client plugin (carry.ts `ask`). Rejects where it cannot be asked, or the plugin has no such method. */
    ask(): Promise<unknown>;
    /** The plugin's event `chain_time_changed`, heard from here on: handed the event's record. Returns the stop. */
    hear(handler: (record: unknown) => void): () => void;
    /** THE HEAD'S TIME BY ONE ORDINARY REQUEST OF THE NODE, in seconds (hooks-live.ts: `/common/tapos/head` at Home's own origin, read by the tree's one reader of it). Rejects where it could not be read. */
    head(): Promise<unknown>;
};

export const chainClock = (deps: ChainClockDeps) => {
    let time: ChainTime = NOT_KNOWN;
    /** Home's own host said it is live, the last time it said what it is. */
    let live = false;
    /** The plugin was asked since that host came to say so: once for each time it does. */
    let asked = false;
    let wanted = false;
    /** The way to stop hearing the plugin's event: it is heard while the time is wanted. */
    let unhear: (() => void) | undefined;
    /** Home's own host was connected to the network and says it is not any more: no block's time comes by itself. */
    let lost = false;
    /** The plugin said a time since that host was last said to be connected, or not (and since the account was another). */
    let told = false;
    /** The moment that came while the host was connected and the plugin had said no time yet: whoever waits for it. */
    let owed: { served: Promise<boolean>; serve(read: boolean): void } | undefined;
    /** The one request of the node's head that is under way. */
    let reading: Promise<boolean> | undefined;
    const subs = new Set<(time: number) => void>();
    const roads = new Set<() => void>();

    const take = (said: unknown) => {
        const now = timeSaid(said);
        if (now === NOT_KNOWN || (time !== NOT_KNOWN && now <= time)) return;
        time = now;
        for (const tell of [...subs]) tell(now);
    };
    /** The moment that waited is over: served by the request (`read`), or with nothing requested. */
    const serve = (read: boolean) => {
        const waits = owed;
        owed = undefined;
        waits?.serve(read);
    };
    /** What the plugin said: its answer, or its event's time. */
    const plugin = (said: unknown) => {
        if (timeSaid(said) !== NOT_KNOWN) {
            told = true;
            // (The plugin's road serves the moment that waited: nothing is requested for it.)
            serve(false);
        }
        take(said);
    };
    const ask = () => {
        if (!wanted || !live || asked) return;
        asked = true;
        deps.ask().then(plugin, () => undefined);
    };
    const heard = (record: unknown) => plugin(typeof record === "object" && record !== null ? (record as { time?: unknown }).time : undefined);
    /**
     * THE ONE REQUEST OF THE NODE'S HEAD: made unless one is under way, which is waited for instead. Whether a time
     * was read by it for somebody who wants it, on a host that still says it is not connected.
     */
    const read = (): Promise<boolean> => {
        if (reading) return reading;
        let request: Promise<unknown>;
        try {
            request = deps.head();
        } catch {
            return Promise.resolve(false);
        }
        const mine = request.then(
            (said) => {
                reading = undefined;
                if (!wanted) return false;
                take(said);
                return lost && timeSaid(said) !== NOT_KNOWN;
            },
            () => {
                // (It failed: nothing is known by it, and nothing asks again.)
                reading = undefined;
                return false;
            },
        );
        reading = mine;
        return mine;
    };

    return {
        /** THE CHAIN'S TIME, in seconds: of the newest block that was said; or NOT_KNOWN. */
        now: (): ChainTime => time,
        /** WHETHER A LATER TIME COMES BY ITSELF: Home's own host does not say it is not connected. False: the time is as of the last moment. */
        followed: (): boolean => !lost,
        /** Whether somebody wants the time now (somebody is signed in, and the apps' badges are followed for them). */
        want(on: boolean) {
            if (on) unhear ??= deps.hear(heard);
            else {
                unhear?.();
                unhear = undefined;
                // (What the plugin says from here on is not heard: it is asked when the time is wanted again.)
                asked = false;
                // (And nobody waits for a moment of theirs.)
                serve(false);
            }
            wanted = on;
            ask();
        },
        /**
         * Home's own host said what it is, on the dock's channel to its own plugin (carry.ts `hostRuns`): whether it is
         * live, and whether it is another session than the one before.
         */
        hostSaid(isLive: boolean, another: boolean) {
            // (It came to say it is live, or it is another session: the plugin there is asked, once.)
            if (!live || another) asked = false;
            live = isLive;
            ask();
        },
        /**
         * WHETHER HOME'S OWN HOST IS NOT CONNECTED ANY MORE (host-link.ts `said`: "lost", and "back"). Lost: no time
         * comes by itself from here on, and the moment that waited is served by the one request now. Back: the
         * plugin's road is the one again, and a moment requests nothing.
         */
        hostLost(now: boolean) {
            if (lost === now) return;
            lost = now;
            told = false;
            for (const tell of [...roads]) tell();
            // (A moment waits only where the host was connected: lost now, it is served by the one request. Connected
            // again none waits: while the host was not, each moment was served by a request of its own.)
            if (!owed) return;
            const waits = owed;
            owed = undefined;
            void read().then(waits.serve);
        },
        /**
         * A MOMENT: where no time comes by itself, the node's head is read once for it. Answers whether a time was
         * read for it that way (so that whoever asked may ask the apps again: no event of theirs comes either). While
         * the host is connected nothing is requested, and the answer is no.
         */
        moment(): Promise<boolean> {
            if (!wanted) return Promise.resolve(false);
            if (lost) return read();
            if (told) return Promise.resolve(false);
            if (!owed) {
                let serve!: (read: boolean) => void;
                const served = new Promise<boolean>((done) => (serve = done));
                owed = { served, serve };
            }
            return owed.served;
        },
        /** The account changed: the host before is gone, and the next one is asked when it says it is live. */
        forget() {
            live = false;
            told = false;
            serve(false);
        },
        /** Told each time the time known is a later one, with it. Returns the stop. */
        subscribe(tell: (time: number) => void) {
            subs.add(tell);
            return () => void subs.delete(tell);
        },
        /** Told each time `followed` is another. Returns the stop. */
        onRoad(tell: () => void) {
            roads.add(tell);
            return () => void roads.delete(tell);
        },
    };
};
export type ChainClock = ReturnType<typeof chainClock>;
