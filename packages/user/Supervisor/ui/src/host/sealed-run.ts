import { appNamePattern } from "../../../../../shared-ui/lib/account-form.ts";
import { type AppKeySaid, VAULT_APART, VAULT_LOCKED, answeredBytes, sameBytes } from "./app-keys";
import { bytesOfCall, hexOfBytes } from "./call-bytes";
import { failure } from "./failure";

/** As the runtime has them (rust/psibase_client_plugin/src/host.rs `sealed_run_fault`). */
export const MAX_SEALED_RECORDS = 4096;
export const MAX_SEALED_INPUT = 4 * 1024 * 1024;
/** As the vault has them (packages/user/Vault/ui/src/sealed/module.ts `MAX_MODULE`, `MAX_LIBRARIES`). */
export const MAX_SEALED_MODULE = 8 * 1024 * 1024;
export const MAX_SEALED_LIBRARIES = 4;

const MODULE = /^[a-z0-9][a-z0-9._-]{0,63}$/;
const METHOD = /^[a-z][a-z0-9_]{0,63}$/;
/** A module's hash AS A NAME: the text a plugin's argument and a module's import name it by (64 of 0-9 and a-f). */
const HASH = /^[0-9a-f]{64}$/;

export const sealedModulePath = (module: string) => `/client/sealed/${module}.wasm`;

/** What the vault's frame is asked, as its message carries it: the module's hash (32), the records and the arguments are bytes. */
export type SealedRunRequest = { op: "ks/sealed-run"; app: string; hash: Uint8Array; module?: Uint8Array; libraries?: Uint8Array[]; method: string; records: Uint8Array[]; args: Uint8Array };
/** What a plugin's call asks: its records and arguments made bytes at once (./call-bytes.ts). */
export type SealedRunAsked = { module: string; method: string; records: Uint8Array[]; args: Uint8Array; shared?: { package: string; hash: string } };
/** What the plugin is answered: the result and the sealed records as hex, made where the call is answered. */
export type SealedAnswer = { declined: number; result: string; sealed: string[] };
type Door = (request: SealedRunRequest) => Promise<AppKeySaid>;

const call = (asked: SealedRunAsked) => (asked.shared ? "sealed_run_shared" : "sealed_run");
const named = (asked: SealedRunAsked) => (asked.shared ? `${asked.shared.package}'s ${asked.module}` : asked.module);

export const sealedRunAsked = (args: unknown, shared = false): SealedRunAsked | string => {
    const { package: from, hash, module, method, records, args: given } = (args ?? {}) as Record<string, unknown>;
    if (shared && (typeof from !== "string" || !appNamePattern.test(from))) return "the package is not an app's name";
    if (shared && (typeof hash !== "string" || !HASH.test(hash))) return "the hash is the SHA-256 of the module's bytes: 64 of 0-9 and a-f";
    if (typeof module !== "string" || !MODULE.test(module)) return "the module's name is 1 to 64 of a-z, 0-9, '.', '_' and '-', and starts with a letter or a digit";
    if (typeof method !== "string" || !METHOD.test(method)) return "a method is 1 to 64 of a-z, 0-9 and '_', and starts with a letter";
    if (!Array.isArray(records) || records.length > MAX_SEALED_RECORDS) return `at most ${MAX_SEALED_RECORDS} records at a time`;
    const sealed = records.map(bytesOfCall);
    const beside = bytesOfCall(given ?? "");
    if (beside === undefined || sealed.some((record) => record === undefined)) return "the records and the arguments are bytes";
    if (sealed.reduce((sum, record) => sum + record!.length, beside.length) > MAX_SEALED_INPUT) return `the records and the arguments are at most ${MAX_SEALED_INPUT} bytes together`;
    return { module, method, records: sealed as Uint8Array[], args: beside, ...(shared ? { shared: { package: from as string, hash: hash as string } } : {}) };
};

type Library = { package: string; module: string; hash: string };
/** Safety: a library is fetched only where the vault names it as a module's import can: an app's name, a module's name, a whole hash. */
const libraryNeeded = (detail: Record<string, unknown> | undefined): Library | undefined => {
    const { package: from, module, hash } = detail ?? {};
    return typeof from === "string" && appNamePattern.test(from) && typeof module === "string" && MODULE.test(module) && typeof hash === "string" && HASH.test(hash) ? { package: from, module, hash } : undefined;
};

export const sealedRunAnswer = (asked: SealedRunAsked, said: AppKeySaid): SealedAnswer => {
    if (said.ok) {
        // (The vault's bytes, read by what they are; hex is made of them here, where the call is answered.)
        const { result, sealed } = (said.value ?? {}) as { result?: unknown; sealed?: unknown };
        const [made, records] = [answeredBytes(result), Array.isArray(sealed) ? sealed.map((record) => answeredBytes(record)) : undefined];
        if (made && records && records.every((record) => record !== undefined)) return { declined: 0, result: hexOfBytes(made), sealed: (records as Uint8Array[]).map(hexOfBytes) };
        throw new Error(failure("host", "the vault's answer was not understood"));
    }
    const about = typeof said.message === "string" ? said.message.slice(0, 200) : "";
    switch (said.code) {
        case "locked":
            throw new Error(failure(VAULT_LOCKED, "your vault is locked on this device: open it with your passkey"));
        case "not-here":
            if (said.detail?.partition === true) throw new Error(failure(VAULT_APART, "this browser keeps your vault apart from this page: what this app sealed cannot be opened here"));
            throw new Error(failure(VAULT_LOCKED, "your vault is not on this device: enter with your passkey"));
        case "no-secret":
            throw new Error(failure(VAULT_APART, "your keys are not set up on this page yet: sign out and sign in again to finish setting them up"));
        case "invalid-input":
            switch (said.detail?.reason) {
                case "module-declined": {
                    const code = said.detail.code;
                    if (typeof code === "number" && Number.isInteger(code) && code > 0 && code <= 0xffffffff) return { declined: code, result: "", sealed: [] };
                    throw new Error(failure("host", `${call(asked)}: the module refused without a code of its own`));
                }
                case "not-sealed-here":
                    throw new Error(failure("host", `${call(asked)}: record ${Number(said.detail.index)} was not sealed by ${named(asked)} for this app and account, or was changed`));
                case "library-needed": {
                    const library = libraryNeeded(said.detail);
                    if (!library) throw new Error(failure("host", "the vault's answer was not understood"));
                    throw new Error(failure("host", `${call(asked)}: ${named(asked)} calls the library ${library.module} of ${library.package}, which the vault did not take`));
                }
                case "module-refused":
                    throw new Error(failure("host", `${call(asked)}: ${named(asked)} is not a sealed module: ${about}`));
                case "module-failed":
                    throw new Error(failure("host", `${call(asked)}: ${named(asked)} failed: ${about}`));
                default:
                    throw new Error(failure("host", "the vault refused the request as malformed"));
            }
        default:
            throw new Error(failure("host", "the vault could not be asked"));
    }
};

/** The SHA-256 of a module's bytes: 32 bytes, as the vault's message carries it. */
const hashOf = async (bytes: Uint8Array) => new Uint8Array(await crypto.subtle.digest("SHA-256", bytes as BufferSource));
/** The 32 bytes a hash's name (`HASH`) stands for. */
const hashNamed = (name: string) => Uint8Array.from(name.match(/../g) ?? [], (byte) => parseInt(byte, 16));

type Fetched = { hash: Uint8Array; bytes: Uint8Array };

/**
 * Safety: a plugin's sealed module is a file of the plugin's own app's site, by the broker's stamp for the app, or a
 * file of another package's site that the plugin names by the hash of its bytes: such a file is handed on only if
 * what was fetched has that hash. The vault is told the asking app and the hash of the bytes: the app is in the key,
 * so one app's plugin opens nothing another app sealed, and the vault checks the hash against the bytes itself. A
 * library the module calls is fetched from the package the module's import names, and handed on by the same rule.
 */
export class SealedModules {
    private readonly fetched = new Map<string, Promise<Fetched>>();

    constructor(private readonly fetchModule: (app: string, module: string) => Promise<Uint8Array | undefined>) {}

    private of(site: string, module: string) {
        const key = `${site}/${module}`;
        let loading = this.fetched.get(key);
        if (!loading) {
            loading = this.fetchModule(site, module).then(async (bytes) => {
                if (!bytes) throw new Error(failure("host", `sealed_run: ${site} has no sealed module ${module} on its site (${sealedModulePath(module)})`));
                if (bytes.length === 0 || bytes.length > MAX_SEALED_MODULE) throw new Error(failure("host", `sealed_run: a sealed module is at most ${MAX_SEALED_MODULE} bytes`));
                return { hash: await hashOf(bytes), bytes };
            });
            this.fetched.set(key, loading);
            loading.catch(() => this.fetched.get(key) === loading && this.fetched.delete(key));
        }
        return loading;
    }

    /**
     * Safety: the file of `site` is answered only if its bytes have `hash`; one kept from before that is another
     * build is fetched once more first. `hash`: the name (`HASH`); the bytes it stands for are compared with the
     * hash of what was fetched.
     */
    private async named(site: string, module: string, hash: string): Promise<Fetched> {
        const key = `${site}/${module}`;
        const kept = this.fetched.has(key);
        const wanted = hashNamed(hash);
        let got = await this.of(site, module);
        if (!sameBytes(got.hash, wanted) && kept) {
            this.fetched.delete(key);
            got = await this.of(site, module);
        }
        if (!sameBytes(got.hash, wanted)) throw new Error(failure("host", `sealed_run: ${site}'s sealed module ${module} is not the build that is named: its site has ${hexOfBytes(got.hash)}, and ${hash} is named`));
        return got;
    }

    forget(app: string) {
        for (const key of [...this.fetched.keys()]) if (key.startsWith(`${app}/`)) this.fetched.delete(key);
    }

    async run(app: string, asked: SealedRunAsked, door: Door): Promise<SealedAnswer> {
        const { hash, bytes } = asked.shared ? await this.named(asked.shared.package, asked.module, asked.shared.hash) : await this.of(app, asked.module);
        const request: SealedRunRequest = { op: "ks/sealed-run", app, hash, method: asked.method, records: asked.records, args: asked.args };
        // (What was handed to the vault so far, each by its hash's NAME, as the vault names a library: the module's too.)
        const handed = new Set<string>();
        const own = hexOfBytes(hash);
        let said = await door(request);
        while (!said.ok && said.code === "invalid-input") {
            const library = said.detail?.reason === "library-needed" ? libraryNeeded(said.detail) : undefined;
            const lacked = said.detail?.reason === "module-needed" ? own : library?.hash;
            if (lacked === undefined || handed.has(lacked) || handed.size > MAX_SEALED_LIBRARIES) break;
            handed.add(lacked);
            said = await door(library ? { ...request, libraries: [(await this.named(library.package, library.module, library.hash)).bytes] } : { ...request, module: bytes });
        }
        return sealedRunAnswer(asked, said);
    }
}
