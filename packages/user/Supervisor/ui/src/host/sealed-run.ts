import { type AppKeySaid, VAULT_APART, VAULT_LOCKED, hexOf } from "./app-keys";
import { failure } from "./failure";

/** As the runtime has them (rust/psibase_client_plugin/src/host.rs `sealed_run_fault`). */
export const MAX_SEALED_RECORDS = 4096;
export const MAX_SEALED_INPUT = 4 * 1024 * 1024;
/** As the vault has it (packages/user/Vault/ui/src/sealed/module.ts `MAX_MODULE`). */
export const MAX_SEALED_MODULE = 8 * 1024 * 1024;

const MODULE = /^[a-z0-9][a-z0-9._-]{0,63}$/;
const METHOD = /^[a-z][a-z0-9_]{0,63}$/;
const HEX = /^(?:[0-9a-f]{2})*$/;

export const sealedModulePath = (module: string) => `/client/sealed/${module}.wasm`;

export type SealedRunRequest = { op: "ks/sealed-run"; app: string; hash: string; module?: Uint8Array; method: string; records: string[]; args: string };
export type SealedRunAsked = { module: string; method: string; records: string[]; args: string };
export type SealedAnswer = { declined: number; result: string; sealed: string[] };
type Door = (request: SealedRunRequest) => Promise<AppKeySaid>;

export const sealedRunAsked = (args: unknown): SealedRunAsked | string => {
    const { module, method, records, args: given } = (args ?? {}) as { module?: unknown; method?: unknown; records?: unknown; args?: unknown };
    if (typeof module !== "string" || !MODULE.test(module)) return "the module's name is 1 to 64 of a-z, 0-9, '.', '_' and '-', and starts with a letter or a digit";
    if (typeof method !== "string" || !METHOD.test(method)) return "a method is 1 to 64 of a-z, 0-9 and '_', and starts with a letter";
    if (!Array.isArray(records) || records.length > MAX_SEALED_RECORDS) return `at most ${MAX_SEALED_RECORDS} records at a time`;
    const sealed = records.map(hexOf);
    const beside = hexOf(given ?? "");
    if (beside === undefined || sealed.some((record) => record === undefined)) return "the records and the arguments are bytes";
    if (sealed.reduce((sum, record) => sum + record!.length / 2, beside.length / 2) > MAX_SEALED_INPUT) return `the records and the arguments are at most ${MAX_SEALED_INPUT} bytes together`;
    return { module, method, records: sealed as string[], args: beside };
};

const hexList = (value: unknown): value is string[] => Array.isArray(value) && value.every((item) => typeof item === "string" && HEX.test(item));

export const sealedRunAnswer = (asked: SealedRunAsked, said: AppKeySaid): SealedAnswer => {
    if (said.ok) {
        const { result, sealed } = (said.value ?? {}) as { result?: unknown; sealed?: unknown };
        if (typeof result === "string" && HEX.test(result) && hexList(sealed)) return { declined: 0, result, sealed };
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
                    throw new Error(failure("host", "sealed_run: the module refused without a code of its own"));
                }
                case "not-sealed-here":
                    throw new Error(failure("host", `sealed_run: record ${Number(said.detail.index)} was not sealed by ${asked.module} for this app and account, or was changed`));
                case "module-refused":
                    throw new Error(failure("host", `sealed_run: ${asked.module} is not a sealed module: ${about}`));
                case "module-failed":
                    throw new Error(failure("host", `sealed_run: ${asked.module} failed: ${about}`));
                default:
                    throw new Error(failure("host", "the vault refused the request as malformed"));
            }
        default:
            throw new Error(failure("host", "the vault could not be asked"));
    }
};

const hashOf = async (bytes: Uint8Array) => Array.from(new Uint8Array(await crypto.subtle.digest("SHA-256", bytes as BufferSource)), (b) => b.toString(16).padStart(2, "0")).join("");

/**
 * Safety: a plugin's sealed module is a file of the plugin's own app's site, by the broker's stamp for the app, and
 * the vault is told that app and the hash of the bytes that were fetched: the app is in the key, so one app's plugin
 * opens nothing another app sealed, and the vault checks the hash against the bytes itself.
 */
export class SealedModules {
    private readonly fetched = new Map<string, Promise<{ hash: string; bytes: Uint8Array }>>();

    constructor(private readonly fetchModule: (app: string, module: string) => Promise<Uint8Array | undefined>) {}

    private of(app: string, module: string) {
        const key = `${app}/${module}`;
        let loading = this.fetched.get(key);
        if (!loading) {
            loading = this.fetchModule(app, module).then(async (bytes) => {
                if (!bytes) throw new Error(failure("host", `sealed_run: ${app} has no sealed module ${module} on its site (${sealedModulePath(module)})`));
                if (bytes.length === 0 || bytes.length > MAX_SEALED_MODULE) throw new Error(failure("host", `sealed_run: a sealed module is at most ${MAX_SEALED_MODULE} bytes`));
                return { hash: await hashOf(bytes), bytes };
            });
            this.fetched.set(key, loading);
            loading.catch(() => this.fetched.get(key) === loading && this.fetched.delete(key));
        }
        return loading;
    }

    forget(app: string) {
        for (const key of [...this.fetched.keys()]) if (key.startsWith(`${app}/`)) this.fetched.delete(key);
    }

    async run(app: string, asked: SealedRunAsked, door: Door): Promise<SealedAnswer> {
        const { hash, bytes } = await this.of(app, asked.module);
        const request: SealedRunRequest = { op: "ks/sealed-run", app, hash, method: asked.method, records: asked.records, args: asked.args };
        let said = await door(request);
        if (!said.ok && said.code === "invalid-input" && said.detail?.reason === "module-needed") said = await door({ ...request, module: bytes });
        return sealedRunAnswer(asked, said);
    }
}
