// A CALL THAT COMES IN WHILE THIS PAGE IS NOT SHOWN RINGS IN THE DOCK (common-lib `dock.ring`; Home ui/src/ring.ts).
//
// Chat's page may be loaded behind (the dock woke it for what it held while Chat was closed) or open behind another
// app: its own incoming-call sheet is then seen by nobody. So for a call that rings in while the page is not shown,
// the dock is asked to ring: its own bar and sound, with the person's grant ("May ring you" in the dock's Settings).
// The dock is told ONLY the call's id, the account that calls and whether with video. That account is the one the
// plugin VERIFIED: a call line exists only after the offer's signature was checked under the caller's pinned key.
//
//   - "accept": the dock has brought Chat to the front; the call is accepted here WITH SOUND ONLY, whatever the
//     caller offered: Chat's own sheet lets the person choose "Audio only", the dock's bar has one Accept, and one
//     press in the dock must not send the person's camera. The camera is turned on by a press in Chat's own page.
//   - "decline": declined, as by the sheet's.
//   - "busy" (the dock is ringing for something else): asked again a little later, for as long as the call still
//     rings here and the page is not shown, so that the call rings when the other ring is over.
//   - anything else (the time was up, no grant, too many rings): nothing is done; the call goes on ringing in Chat
//     for as long as it does, and ends as it would have.
//   - The call stopped ringing for another reason (the caller gave up, another device answered), or the page came
//     to be shown (the sheet is what rings now): the dock is told to stop.
import type { Hex } from "@/plugin";

/** As much of the dock as this needs. */
export interface RingPort {
    /** Whether the page is shown to the person now (`dock.visible`). */
    visible(): boolean;
    start(ring: { id: string; from: string; kind: "voice" | "video" }): Promise<string>;
    stop(id: string): void;
}
/** As much of a call's line as this reads. */
export interface Rings {
    call: Hex;
    from: string;
    video: boolean;
    outgoing: boolean;
    state: string;
}

/** How long after the dock said "busy" it is asked again. */
export const BUSY_AGAIN_MS = 2000;

export const dockRinger = (deps: { port: RingPort; accept(call: Hex, video: boolean): unknown; decline(call: Hex): unknown; later?: (run: () => void, ms: number) => unknown }) => {
    const later = deps.later ?? ((run: () => void, ms: number) => setTimeout(run, ms));
    /** The calls as they were last told. */
    let latest: readonly Rings[] = [];
    /** The calls the dock was asked to ring for and has not answered. */
    const asked = new Set<Hex>();
    /** The calls the dock was asked about once: it is not asked twice for one call (its answer was the person's, or its own no). */
    const once = new Set<Hex>();
    const ringer = {
        /** The calls as they are now (told whenever they change, and whenever the page is shown or hidden). */
        see(calls: readonly Rings[]) {
            latest = calls;
            const ringing = new Map(calls.filter((c) => c.state === "ringing-in" && !c.outgoing).map((c) => [c.call, c]));
            const shown = deps.port.visible();
            for (const call of [...asked]) {
                if (ringing.has(call) && !shown) continue;
                asked.delete(call);
                deps.port.stop(call);
            }
            if (shown) return;
            for (const [call, line] of ringing) {
                if (once.has(call)) continue;
                once.add(call);
                asked.add(call);
                void deps.port.start({ id: call, from: line.from, kind: line.video ? "video" : "voice" }).then(
                    (answer) => {
                        const still = asked.delete(call);
                        if (answer === "accept") void deps.accept(call, false);
                        else if (answer === "decline" && still) void deps.decline(call);
                        else if (answer === "busy" && still) {
                            once.delete(call);
                            later(() => ringer.see(latest), BUSY_AGAIN_MS);
                        }
                    },
                    () => void asked.delete(call),
                );
            }
        },
    };
    return ringer;
};
