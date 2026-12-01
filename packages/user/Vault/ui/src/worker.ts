// The vault's core, in a worker of the vault's own origin (gofractally/
// psibase#2334, section 11). The unlocked secret is read from the vault's
// store and used here and nowhere else: not in the frame's page, which
// only passes messages, and not in anything Supervisor or an app can
// reach. Nothing but the frame can talk to this worker.
import { type Op, answer } from "./answer";
import { VaultError } from "./core";

interface Ask {
    id: string;
    service: string;
    account: string;
    request: Op;
}

self.onmessage = (event: MessageEvent<Ask>) => {
    const { id, service, account, request } = event.data;
    answer(service, account, request).then(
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
