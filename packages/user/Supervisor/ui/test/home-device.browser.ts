// This entry is built only for the local WebRTC regression. It deliberately
// imports neither Contacts UI nor plugin. Two separate IDB handles mimic the
// shared worker and the transport in Supervisor's frame.
import { homeDevices } from "../src/host/device-home";
import { createSharedTables } from "../src/host/shared-sync";
import { indexedDbBackend } from "../src/host/tables";
import { sharedTables, validateSharedRow } from "../src/host/device-policy";
import { askTicket } from "../src/host/intro-ticket";
import { deviceLine } from "../../../Home/ui/src/device-status";
import { stateOf, openWith, lockVault } from "../../../Vault/ui/src/session";
import { answer } from "../../../Vault/ui/src/answer";
import { accountNumber } from "../../../Vault/ui/src/derive";
import { rootFrom, vaultSecretOf, vaultWrapKey } from "../../../Vault/ui/src/passkey/account-keys";

const chain = "07".repeat(32);
const key = "626F620000";
const bob =
    "14000000140000001700000024000000B39B306B00000000626F62426F622066726F6D20776F726B416C69636527732070726976617465206E6F7465";
export async function start(user: string, secret: number) {
    const network = new Uint8Array(32).fill(7);
    const root = rootFrom(network, new Uint8Array(64).fill(secret));
    const n = accountNumber(user);
    await stateOf(user);
    await openWith(
        user,
        vaultWrapKey(network, root, n),
        new Uint8Array(16).fill(secret),
        false,
        false,
        false,
        vaultSecretOf(network, root, n),
    );
    const store = createSharedTables({
        chain,
        user,
        backend: indexedDbBackend(chain, user),
        shared: sharedTables,
        validate: validateSharedRow,
    });
    const events: string[] = [];
    const transport = homeDevices({
        chain,
        user,
        ticket: async () => {
            const ticket = await askTicket(location.origin + "/ticket", "fixture-" + user);
            if (!ticket) throw Error("no ticket");
            return { ticket, socket: location.origin.replace("http", "ws") + "/socket" };
        },
        async seal(op, account, app, name, data) {
            try {
                const request = op === "ks/open" ? { op, account, app, name, sealed: data } : { op, account, app, name, data };
                return { ok: true, value: await answer("host", account, request) };
            } catch (e) {
                return { ok: false, code: (e as { code?: string }).code };
            }
        },
        report({ phase, peers }) {
            const el = document.getElementById("status")!;
            events.push(phase);
            el.dataset.phase = phase;
            el.dataset.peers = String(peers);
            el.replaceChildren(deviceLine({ user, peers, phase }));
        },
    });
    return {
        // A second application's sealed archive uses only a versioned table name.
        // The stored ciphertext has to open under the receiving Vault's mail key.
        async archive() {
            const box = (await answer("host", user, {
                op: "ks/seal",
                account: user,
                app: "mail",
                name: "test-letter",
                data: "616263",
            })) as { sealed: string };
            return store.tables.apply("mail", [
                { table: "shared/v1/Letters", key: "01", value: box.sealed, check: false, expect: null },
            ]);
        },
        async letter(app = "mail") {
            const sealed = await store.tables.get(app, "shared/v1/Letters", "01");
            if (!sealed) return null;
            const record = (await answer("host", user, {
                op: "ks/open",
                account: user,
                app: "mail",
                name: "test-letter",
                sealed: sealed.toLowerCase(),
            })) as { data: string };
            return record.data;
        },
        events,
        read: async (table = "Contact") => (await store.tables.get("contacts", table, key))?.toUpperCase() === bob,
        write: (present: boolean, table = "Contact") =>
            store.tables.apply("contacts", [{ table, key, value: present ? bob : null, check: false, expect: null }]),
        async lock() {
            await lockVault(user);
            window.dispatchEvent(new Event("focus"));
        },
        stop() {
            transport.close();
            store.close();
        },
    };
}
