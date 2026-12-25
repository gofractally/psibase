// WHAT WAS REFUSED AND HEARD BY NOBODY. A promise that fails with nobody to
// hear it is an "unhandled rejection": a browser writes it to its console,
// and a page must leave none, whatever the plugin refuses. A test that
// makes the plugin refuse something says that none was left.
import { MessageChannel } from "node:worker_threads";
import { afterEach, beforeEach } from "vitest";

/**
 * One turn of the process's own queue (not of the timers a test may have put its own in place of): the process says
 * what was left unanswered when the turn before it ended.
 */
const turn = () =>
    new Promise<void>((done) => {
        const { port1, port2 } = new MessageChannel();
        port1.once("message", () => {
            port1.close();
            done();
        });
        port2.postMessage(0);
    });

/** For a test file: what it returns says, when asked, every refusal that nobody heard since the test began. */
export const unanswered = () => {
    const left: string[] = [];
    const note = (reason: unknown) => void left.push(reason instanceof Error ? reason.message : String(reason));
    beforeEach(() => {
        left.length = 0;
        process.on("unhandledRejection", note);
    });
    afterEach(() => void process.off("unhandledRejection", note));
    return async () => {
        await turn();
        await turn();
        return [...left];
    };
};
