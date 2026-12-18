import { PluginInterface } from "@shared/hooks/plugin-function";
import { Account } from "@shared/lib/schemas/account";
import { InstalledPackageMeta } from "@shared/lib/schemas/installed-package";

import type { TokenInfo } from "./tokens";
import type { BillingConfig } from "./virtual-server";

export type PackageSource = {
    url?: string;
    account?: string;
};

export type PackagePreference = "best" | "compatible" | "current";

export type PackageInstallOp = {
    old?: unknown;
    new?: ArrayBuffer;
};

class Packaging extends PluginInterface {
    protected override readonly _intf = "packaging" as const;

    get getSources() {
        return this._call<[owner: string], PackageSource[]>("getSources");
    }

    /**
     * Each installed package, the account that installed it, and the IPFS handle (36 bytes) of the package file it
     * was installed from.
     */
    get getInstalledPackages() {
        return this._call<
            [],
            { meta: InstalledPackageMeta; owner: string; handle: Uint8Array }[]
        >("getInstalledPackages");
    }

    /**
     * Resolves the operations needed to satisfy `request` against an already
     * fetched package index. The UI fetches the index itself because package
     * repositories may live on other chains or plain HTTP servers that plugins
     * cannot reach.
     */
    get resolvePackages() {
        return this._call<
            [
                index: unknown[],
                request: string[],
                requestPref: PackagePreference,
                nonRequestPref: PackagePreference,
            ],
            unknown[]
        >("resolvePackages");
    }

    /**
     * The transactions that install already-fetched packages: `[uploads, installs]`. Each is bytes, passed as it
     * is to `uploadPackageData` or `proposeInstall`, one call for each.
     */
    get buildInstall() {
        return this._call<
            [owner: string, ops: PackageInstallOp[]],
            [uploads: Uint8Array[], installs: Uint8Array[]]
        >("buildInstall");
    }

    /** Sends one upload transaction of `buildInstall` as the person signed in. */
    get uploadPackageData() {
        return this._call<[tx: Uint8Array]>("uploadPackageData");
    }

    /** Proposes one install transaction of `buildInstall`. */
    get proposeInstall() {
        return this._call<[tx: Uint8Array]>("proposeInstall");
    }
}

class Staged extends PluginInterface {
    protected override readonly _intf = "staged" as const;

    get accept() {
        return this._call<[id: number]>("accept");
    }

    get reject() {
        return this._call<[id: number]>("reject");
    }

    get execute() {
        return this._call<[id: number]>("execute");
    }

    get remove() {
        return this._call<[id: number]>("remove");
    }

    get graphql() {
        return this._call<[query: string], string>("graphql");
    }
}

class Producers extends PluginInterface {
    protected override readonly _intf = "producers" as const;

    get registerCandidate() {
        return this._call<
            [endpoint: string, claim: unknown, proof: Uint8Array]
        >("registerCandidate");
    }

    get addProducer() {
        return this._call<[name: string]>("addProducer");
    }

    get removeProducer() {
        return this._call<[name: string]>("removeProducer");
    }

    get unregisterCandidate() {
        return this._call<[]>("unregisterCandidate");
    }

    get graphql() {
        return this._call<[query: string], string>("graphql");
    }
}

class VirtualServer extends PluginInterface {
    protected override readonly _intf = "virtual-server" as const;

    get getBillingConfig() {
        return this._call<[], BillingConfig>("getBillingConfig");
    }

    get graphql() {
        return this._call<[query: string], string>("graphql");
    }
}

class Tokens extends PluginInterface {
    protected override readonly _intf = "tokens" as const;

    get getToken() {
        return this._call<[tokenId: number], TokenInfo | undefined>(
            "getToken",
        );
    }
}

class Sites extends PluginInterface {
    protected override readonly _intf = "sites" as const;

    get graphql() {
        return this._call<[query: string], string>("graphql");
    }
}

class Transact extends PluginInterface {
    protected override readonly _intf = "transact" as const;

    get graphql() {
        return this._call<[query: string], string>("graphql");
    }
}

class Accounts extends PluginInterface {
    protected override readonly _intf = "accounts" as const;

    get freeze() {
        return this._call<[accounts: string[], memo: string | undefined]>(
            "freeze",
        );
    }

    get unfreeze() {
        return this._call<[accounts: string[], memo: string | undefined]>(
            "unfreeze",
        );
    }

    get graphql() {
        return this._call<[query: string], string>("graphql");
    }
}

export class Plugin {
    readonly packaging: Packaging;
    readonly staged: Staged;
    readonly producers: Producers;
    readonly virtualServer: VirtualServer;
    readonly sites: Sites;
    readonly transact: Transact;
    readonly tokens: Tokens;
    readonly accounts: Accounts;

    constructor(readonly service: Account) {
        this.packaging = new Packaging();
        this.staged = new Staged();
        this.producers = new Producers();
        this.virtualServer = new VirtualServer();
        this.sites = new Sites();
        this.transact = new Transact();
        this.tokens = new Tokens();
        this.accounts = new Accounts();

        const instances = [
            this.packaging,
            this.staged,
            this.producers,
            this.virtualServer,
            this.sites,
            this.transact,
            this.tokens,
            this.accounts,
        ] as PluginInterface[];

        for (const instance of instances) {
            Object.assign(instance, { _service: service });
        }
    }
}
