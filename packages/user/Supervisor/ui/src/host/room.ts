// A START REFUSED FOR WANT OF A WASM MEMORY (gofractally/psibase#3153).
//
// One tab holds a bounded number of Wasm memories, whatever their size, over every context it runs (a page's
// frames, each worker): 124 or 125 in Chromium; none was met in WebKit with 4000. A memory nothing references any more
// still counts until the context that made it is collected, and a making that is refused collects ONLY ITS OWN
// context before it is tried again. So a host in a worker is refused while the tab is full of what its PAGE
// dropped (the instances of calls that are over), and collecting its own context frees nothing.
//
// What is done about it: the host, refused, has its pages make ONE memory of no page and drop it. At the ceiling
// that making is refused first, which collects the page's context, and then goes; below the ceiling it costs
// nothing. Then the start is tried again. For one start that is done at most `ROOM_ROUNDS` times: a memory
// somebody else lets go between the refusal and the page's making lets that making pass with nothing collected,
// which loses one round. What is refused after that is told as it always was, and the next ask starts anew.
//
// Nothing here waits by the clock.

/** How often room is made for one start. */
export const ROOM_ROUNDS = 2;

/**
 * Whether `e` is an engine's refusal of a memory, BY ITS KIND: that is all an engine gives. A start refused so is
 * a `RangeError` in Chromium, as is `new WebAssembly.Memory` there, and so are both in WebKit where a memory cannot
 * be had; the words are the engine's own and are not read. A module that does not link, one that traps, a file
 * that could not be had are of other kinds. The kind is not the refusal's alone (a start whose own code runs out
 * of stack is a `RangeError` too): such a start is tried again as well, `ROOM_ROUNDS` times at most, and then
 * fails as it came.
 */
export const refusedForRoom = (e: unknown): boolean => e instanceof RangeError;

/** One memory of no page, made and dropped: what a page does when its host asks it for room. */
export const makeOneMemory = (): void => {
    try {
        new WebAssembly.Memory({ initial: 0 });
    } catch {
        // (Refused though this context was collected for it: there is no room to make. The host's start says so.)
    }
};

/**
 * `start`; and, each time it was refused for want of a memory, `makeRoom` and `start` again: at most `ROOM_ROUNDS`
 * times. Every other failure, and the refusal that is left, is thrown as it came. No `makeRoom` (the host runs in
 * the page itself, where its own refusal has collected the page already): `start` once.
 */
export const startWithRoom = async <T>(start: () => Promise<T>, makeRoom?: () => Promise<void>): Promise<T> => {
    for (let round = 0; ; round++) {
        try {
            return await start();
        } catch (e) {
            if (!makeRoom || round >= ROOM_ROUNDS || !refusedForRoom(e)) throw e;
            // (Room that could not be asked for is no reason to tell the person something else than the refusal.)
            await makeRoom().catch(() => undefined);
        }
    }
};
