import { PluginInterface } from "@shared/hooks/plugin-function";
import { Account } from "@shared/lib/schemas/account";

import { Authorized } from "./authorized-graphql-plugin";

/** A directory the command sees read-only beside its own folder. */
export type Mount = { path: string; root: string; size: bigint };

/** What to run: one WebAssembly (WASI) command over a directory. */
export type Job = {
    wasm: string;
    wasmSize: bigint;
    args: string[];
    env: string[];
    root: string;
    rootSize: bigint;
    keep: string[];
    memory: bigint;
    mounts: Mount[];
};

/** The most the user will be billed for a job. */
export type Budget = {
    maxRunMs: bigint;
    maxGrowth: bigint;
    maxGas: bigint | undefined;
    waitSeconds: number;
};

class Api extends PluginInterface {
    protected override readonly _intf = "api" as const;

    /** Makes a directory the current user's home. */
    get setHome() {
        return this._call<[root: string, size: bigint], void>("setHome");
    }

    /** Reserves a run of a job with a provider, within a budget. */
    get reserve() {
        return this._call<[provider: string, job: Job, budget: Budget], void>(
            "reserve",
        );
    }

    /** Gives up a job that expired without a result. */
    get cancel() {
        return this._call<[id: bigint], void>("cancel");
    }

    /** Drops a finished job and what it holds. */
    get release() {
        return this._call<[id: bigint], void>("release");
    }
}

export class Plugin {
    readonly authorized: Authorized;
    readonly api: Api;

    constructor(readonly service: Account) {
        this.authorized = new Authorized();
        this.api = new Api();

        const instances = [this.authorized, this.api] as PluginInterface[];

        for (const instance of instances) {
            Object.assign(instance, { _service: service });
        }
    }
}
