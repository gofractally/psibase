// The vault's core, in a worker of the vault's own origin (gofractally/
// psibase#2334, section 11). The unlocked secret is read from the vault's
// store and used here and nowhere else: not in the frame's page, which
// only passes messages, and not in anything Supervisor or an app can
// reach. Nothing but the frame can talk to this worker.
import { type Op, answer } from "./answer";
import { VaultError } from "./core";
import { dropFallenApart } from "./enter/kept";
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
        (value) => self.postMessage({ id, ok: true, value }),
        (e) =>
            self.postMessage({
                id,
                ok: false,
                code: e instanceof VaultError ? e.code : "failed",
                detail: e instanceof VaultError ? e.detail : undefined,
                message: e instanceof Error ? e.message : String(e),
            }),
    );
};
