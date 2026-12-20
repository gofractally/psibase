// HOME · THE CHAIN'S TIME, OR NOT KNOWN: the one place in Home that says it.
//
// WHO SAYS IT. No page is passed a block's time: the supervisor hands it to client plugins only, with each update of a
// subscription (`host::Update.time`, seconds since 1970; doc client-plugins.md, "An update says when its block was").
// Home's own client plugin follows the chain's head for it (client-plugin/src/lib.rs) and says it to Home's own page
// and to nobody else: `chain_time` answers the time of the newest block it was told of (none: it was told none), and
// its event `chain_time_changed` says each later one.
//
// WHAT IS SAID HERE (`chainClock`): that time, or NOT_KNOWN until the plugin has said one. NOTHING ELSE IS A TIME: not
// the device's clock, and not a guess from a block's number. While it is not known Home follows no app's badge and
// shows no count and no alert (badges.ts): a notice cannot be placed in time, so nothing of any app is said.
//   - IT GOES ON AND NEVER BACK. A time that is not later than the one known is not taken; and "none" after a time
//     (the plugin's stream ended, its host lost the network) takes nothing back: the chain was at least that far.
//   - NO TIMER AND NO POLLING. The plugin is asked ONCE each time Home's own host comes to say it is live (its first
//     word of it, another session of it, connected again after it said it was not), while somebody wants the time
//     (`want`): the plugin there follows the head from the question on. Every other time comes by the plugin's event,
//     a block at a time, heard for as long as somebody wants the time. Wanted again after a while it was not: asked
//     again, once (what the plugin said meanwhile was not heard).
//   - A QUESTION THAT FAILS IS "NOT KNOWN YET", silently: a plugin with no such method, a host that could not start.
//     Nothing is shown, logged or asked again for it.

/** Home's question of its own client plugin: the time of the newest block it was told of, in seconds; none: it was told none. */
export const CHAIN_TIME = "chain_time";
/** The plugin's event to Home's page: a later block's time (`time`, in seconds). */
export const CHAIN_TIME_CHANGED = "chain_time_changed";
/** The chain's time is not known: the plugin has said none. */
export const NOT_KNOWN = "not known";
export type ChainTime = number | typeof NOT_KNOWN;

/** What the plugin said of the time, held to the form: whole seconds, above 0, within 32 bits. Anything else says no time. */
export const timeSaid = (said: unknown): ChainTime => (typeof said === "number" && Number.isInteger(said) && said > 0 && said <= 0xffff_ffff ? said : NOT_KNOWN);

export type ChainClockDeps = {
    /** Home's question `chain_time` of its own client plugin (carry.ts `ask`). Rejects where it cannot be asked, or the plugin has no such method. */
    ask(): Promise<unknown>;
    /** The plugin's event `chain_time_changed`, heard from here on: handed the event's record. Returns the stop. */
    hear(handler: (record: unknown) => void): () => void;
};

export const chainClock = (deps: ChainClockDeps) => {
    let time: ChainTime = NOT_KNOWN;
    /** Home's own host as it last said its state: the session that says it is live (`true`: it named none); undefined: it is not live. */
    let live: number | true | undefined;
    /** The plugin was asked since that host came to say so: once for each time it does. */
    let asked = false;
    let wanted = false;
    /** The way to stop hearing the plugin's event: it is heard while the time is wanted. */
    let unhear: (() => void) | undefined;
    const subs = new Set<(time: number) => void>();

    const take = (said: unknown) => {
        const told = timeSaid(said);
        if (told === NOT_KNOWN || (time !== NOT_KNOWN && told <= time)) return;
        time = told;
        for (const tell of [...subs]) tell(told);
    };
    const ask = () => {
        if (!wanted || live === undefined || asked) return;
        asked = true;
        deps.ask().then(take, () => undefined);
    };
    const heard = (record: unknown) => take(typeof record === "object" && record !== null ? (record as { time?: unknown }).time : undefined);

    return {
        /** THE CHAIN'S TIME, in seconds: of the newest block Home's plugin said; or NOT_KNOWN. */
        now: (): ChainTime => time,
        /** Whether somebody wants the time now (somebody is signed in, and the apps' badges are followed for them). */
        want(on: boolean) {
            if (on) unhear ??= deps.hear(heard);
            else {
                unhear?.();
                unhear = undefined;
                // (What the plugin says from here on is not heard: it is asked when the time is wanted again.)
                asked = false;
            }
            wanted = on;
            ask();
        },
        /** Home's own host said its state, on the dock's channel to its own plugin (carry.ts `hostState`). */
        hostSaid(status: string, session?: number) {
            const now = status === "live" ? (session ?? true) : undefined;
            // (It came to say it is live, as this session: the plugin there is asked, once.)
            if (now !== live) asked = false;
            live = now;
            ask();
        },
        /** The account changed: the host before is gone, and the next one is asked when it says it is live. */
        forget() {
            live = undefined;
        },
        /** Told each time the time known is a later one, with it. Returns the stop. */
        subscribe(tell: (time: number) => void) {
            subs.add(tell);
            return () => void subs.delete(tell);
        },
    };
};
export type ChainClock = ReturnType<typeof chainClock>;
