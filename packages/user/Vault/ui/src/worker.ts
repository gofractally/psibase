// The vault's core, in a worker of the vault's own origin (gofractally/
// psibase#2334, section 11). The unlocked secret is read from the vault's
// store and used here and nowhere else: not in the frame's page, which
// only passes messages, and not in anything Supervisor or an app can
// reach. Nothing but the frame can talk to this worker.
import { type Op, answer } from "./answer";
import { VaultError } from "./core";
import { dropFallenApart } from "./enter/kept";
import { forPost, notPosted } from "./keystore-wire";
import { type Place, setPlace } from "./place";
import { setRunnerDoor } from "./sealed/runner-client";
import type { RunnerAsked } from "./sealed/wire";

interface Ask {
    id: string;
    service: string;
    account: string;
    request: Op;
    /** The accounts' present epochs, as the frame's page read them (enter/epoch.ts): a worker cannot. */
    epochs?: Record<string, number>;
}

const tell = (asked: RunnerAsked, transfer: Transferable[] = []) => self.postMessage(asked, { transfer });
setRunnerDoor({ make: (port) => tell({ runner: "make", port }, [port]), drop: () => tell({ runner: "drop" }) });

/**
 * THE ONE PLACE THE WORKER ANSWERS A REQUEST. The answer is walked whole first (keystore-wire.ts `forPost`): every
 * typed array in it, at any depth, leaves as a new array of exactly its own size. A browser copies the WHOLE buffer
 * a typed array is a window onto, and the frame's page is to hold no secret (frame.ts): an answer cut out of a
 * larger buffer would hand that page the rest of the buffer.
 *
 * AN ANSWER THAT IS NOT POSTED (the walk refuses it, or the browser refuses to copy it) IS ANSWERED `failed` BY ITS
 * ID, in words: no request is left with no answer.
 */
const reply = (id: string, said: Record<string, unknown>): void => {
    try {
        self.postMessage(forPost({ id, ...said }));
    } catch (e) {
        self.postMessage({ id, ok: false, code: "failed", message: notPosted(e) });
    }
};

self.onmessage = (event: MessageEvent<Ask | { place: Place; epochs?: Record<string, number> }>) => {
    // The frame's first word: where it is (a worker cannot look), and the accounts' present epochs. Whatever is
    // kept here and no longer stands goes now (enter/kept.ts).
    if ("place" in event.data) {
        setPlace(event.data.place);
        void dropFallenApart(event.data.epochs ?? {}).catch(() => undefined);
        return;
    }
    const { id, service, account, request, epochs } = event.data;
    answer(service, account, request, epochs ?? {}).then(
        (value) => reply(id, { ok: true, value }),
        (e) =>
            reply(id, {
                ok: false,
                code: e instanceof VaultError ? e.code : "failed",
                detail: e instanceof VaultError ? e.detail : undefined,
                message: e instanceof Error ? e.message : String(e),
            }),
    );
};
