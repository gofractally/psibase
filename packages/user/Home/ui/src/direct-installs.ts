import { accountNumberFromString, MAX_ACCOUNT_NAME_LENGTH } from "../../../../shared-ui/lib/account-codec";
import { appNamePattern } from "../../../../shared-ui/lib/account-form";
import type { Carrier } from "./carry";
import type { DockApp } from "./store";

const prefix = "#settings/apps/install/";
const vaultName = "direct-installs-v1";
const maximum = 128;
type Bridge = Pick<Carrier, "askHome" | "sealBytes">;

export const directAccount = (name: string) =>
    appNamePattern.test(name) && !["home", "supervisor", "appstore"].includes(name) && accountNumberFromString(name) !== 0n;

export const directAt = (hash: string) => {
    const name = hash.slice(prefix.length);
    return hash.startsWith(prefix) && directAccount(name) ? name : undefined;
};

export function directLink(origin: string, app: string) {
    if (!directAccount(app)) throw new Error("Invalid app account");
    return new URL("/" + prefix + app, origin).href;
}

export function withDirect(listed: DockApp[], accounts: readonly string[]): DockApp[] {
    const present = new Set(listed.map(({ app }) => app));
    return [...listed, ...accounts.filter(app => !present.has(app)).map(app => ({ app, name: "@" + app, about: "Added by account" }))];
}

export type Installs = { accounts: readonly string[]; sealed: Uint8Array };
const valid = (accounts: readonly string[]) => {
    if (accounts.length > maximum || new Set(accounts).size !== accounts.length || !accounts.every(directAccount))
        throw new Error("Invalid list of app accounts");
};

const codecs = async () => {
    const { bytes, bool, boundedList, boundedUtf8, tuple, utf8 } = await import("../../../../../external/psio/js/src/types");
    return {
        read: tuple(utf8),
        write: tuple(utf8, bytes, bytes),
        list: boundedList(boundedUtf8(MAX_ACCOUNT_NAME_LENGTH), maximum),
        bytes, bool,
    };
};

export async function readInstalls(bridge: Bridge, account: string): Promise<Installs> {
    const schema = await codecs();
    const sealed = schema.bytes.decode(await bridge.askHome("direct_installs", schema.read.encode([account])));
    if (sealed.byteLength > 8192) throw new Error("Invalid sealed apps");
    const accounts = sealed.length ? schema.list.decode(await bridge.sealBytes("unseal", vaultName, sealed, account)) : [];
    valid(accounts);
    return { accounts, sealed };
}

export async function updateInstalls(bridge: Bridge, account: string, previous: Installs, app: string, add: boolean, current: () => boolean): Promise<Installs | undefined> {
    if (!directAccount(app) || previous.accounts.includes(app) === add) throw new Error("Invalid change");
    const accounts = add ? [...previous.accounts, app] : previous.accounts.filter(name => name !== app);
    valid(accounts);
    const schema = await codecs();
    if (!current()) return;
    const sealed = await bridge.sealBytes("seal", vaultName, schema.list.encode(accounts), account);
    if (!current()) return;
    const body = schema.write.encode([account, previous.sealed, sealed]);
    const applied = schema.bool.decode(await bridge.askHome("save_direct_installs", body));
    if (applied && current()) return { accounts, sealed };
}
