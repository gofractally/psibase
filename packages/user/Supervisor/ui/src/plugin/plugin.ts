import {
    QualifiedPluginId,
    assertTruthy,
    pluginString,
} from "@psibase/common-lib";

import { kebabToCamel, kebabToPascal } from "../case";
import { CompiledPlugin } from "../component-loading";
import {
    ServiceMap,
    compilePlugin,
    getPluginService,
} from "../component-loading/loader";
import { DownloadFailed } from "../errors";
import { HostInterface } from "../host-interface";
import { parser, wasmFromUrl } from "../utils";
import { getPrepared, preparedKey, putPrepared } from "./prepared-cache";
import { pluginUrl, takeBytes } from "./prefetch";
import { ComponentAPI } from "../wit-extraction";
import { InvalidCall, PluginDownloadFailed, PluginInvalid } from "./errors";

export class Plugin {
    private host: HostInterface;

    private componentAPI: ComponentAPI | undefined;
    private preparedKey: string | undefined;

    private bytes: Uint8Array | undefined;

    id: QualifiedPluginId;

    fetched: Promise<Uint8Array>;

    parsed: Promise<ComponentAPI>;

    services: Promise<ServiceMap | null>;

    // Resolves when the plugin is compiled (cheap — no Memory allocated).
    // After this, instantiate() can be called to allocate Memory.
    ready: Promise<void>;

    private compiledPlugin: CompiledPlugin | undefined;
    private pluginModule: any;

    private resources: Map<number, any> = new Map();
    private nextResourceHandle: number = 1;

    /**
     * Why this plugin could not be loaded (its file could not be fetched, or
     * was not a plugin); undefined while it is on its way and once it is
     * ready. Such a plugin is not started with the others
     * (`ServiceContext.instantiateAll`), and a call of it is answered with
     * this.
     */
    private failure: unknown;
    get failed(): boolean {
        return this.failure !== undefined;
    }

    /** Whether the plugin exports `method` of `intf`, from its own list of exports (nothing is called). False too for a plugin that was never had. */
    exports(intf: string, method: string): boolean {
        return !!this.componentAPI?.exportedFuncs.interfaces.find((i) => i.name === intf)?.funcs.some((f) => f.name === method);
    }

    private methodExists(intf: string | undefined, method: string) {
        if (!this.componentAPI) {
            // The file was never had: said as that, with the address tried.
            if (this.failure instanceof PluginDownloadFailed) throw this.failure;
            throw new PluginInvalid(this.id);
        }

        const { exportedFuncs } = this.componentAPI;

        if (intf !== undefined) {
            const foundInterface = exportedFuncs.interfaces.find(
                (i) => i.name === intf,
            );
            return foundInterface?.funcs.some((f) => f.name === method);
        }

        return exportedFuncs.funcs.some((f) => f.name === method);
    }

    private async doFetchPlugin(): Promise<Uint8Array> {
        const url = pluginUrl(this.id);
        try {
            this.bytes = (await takeBytes(url)) ?? (await wasmFromUrl(url, true));
            return this.bytes;
        } catch (e) {
            if (e instanceof DownloadFailed) {
                throw new PluginDownloadFailed(this.id, url);
            }
            throw e;
        }
    }

    private async doParse(): Promise<ComponentAPI> {
        const bin = await this.fetched;
        // What was worked out from these exact bytes before is on the
        // device; the parser is only loaded for a plugin not seen before.
        this.preparedKey = await preparedKey(bin);
        const kept = await getPrepared(this.preparedKey);
        if (kept?.api) {
            this.componentAPI = kept.api;
            return this.componentAPI;
        }
        const p = await parser();
        try {
            this.componentAPI = p.parse("comp", bin) as ComponentAPI;
        } catch (e) {
            console.error(`Error parsing plugin: ${pluginString(this.id)}`);
            throw e;
        }
        void putPrepared(this.preparedKey, { api: this.componentAPI });

        return this.componentAPI;
    }

    async getDependencies(): Promise<QualifiedPluginId[]> {
        let api: ComponentAPI | undefined;
        try {
            api = await this.parsed;
            const services = await this.services;
            return api.importedFuncs.interfaces
                .filter(
                    (intf) =>
                        intf.namespace !== "wasi" &&
                        intf.namespace !== "supervisor",
                )
                .map((intf) => ({
                    service: getPluginService(services, intf.namespace),
                    plugin: intf.package,
                }));
        } catch (e: any) {
            if (e instanceof PluginDownloadFailed) {
                return [];
            } else {
                console.error(
                    `Error fetching dependencies of plugin: ${pluginString(this.id)}`,
                );
                throw e;
            }
        }
    }

    private async doReady(): Promise<void> {
        const api = await this.parsed;
        const services = await this.services;
        const privileged = this.id.service === "host";
        this.compiledPlugin = await compilePlugin(
            this.id.service,
            privileged,
            this.bytes!,
            this.host,
            api,
            services,
            this.preparedKey,
        );
    }

    private get isInstantiated(): boolean {
        return this.pluginModule !== undefined;
    }

    constructor(
        id: QualifiedPluginId,
        host: HostInterface,
        services: Promise<ServiceMap | null>,
    ) {
        this.id = id;
        this.host = host;
        this.bytes = undefined;
        this.services = services;
        this.fetched = this.doFetchPlugin();
        this.parsed = this.doParse();
        this.ready = this.doReady();
        // (Whoever awaits `ready` or `parsed` is still told; this only keeps the reason.)
        this.ready.catch((e) => (this.failure = e ?? new PluginInvalid(this.id)));
        this.parsed.catch(() => undefined);
    }

    async instantiate(): Promise<void> {
        if (this.pluginModule) return;
        if (!this.compiledPlugin) throw new PluginInvalid(this.id);
        const { exports } = await this.compiledPlugin.instantiate();
        this.pluginModule = exports;
    }

    dispose(): boolean {
        if (!this.isInstantiated) return false;

        this.pluginModule = undefined;
        this.resources.clear();
        this.nextResourceHandle = 1;
        return true;
    }

    call(intf: string | undefined, method: string, params: any[]) {
        if (!this.methodExists(intf, method)) {
            assertTruthy(this.componentAPI, "Component API undefined");
            console.info(
                "[Debug info] Valid exports:",
                this.componentAPI.exportedFuncs,
            );
            throw new InvalidCall(this.id, intf, method);
        }

        if (!this.isInstantiated) {
            throw new PluginInvalid(this.id);
        }

        const jsMethod = kebabToCamel(method);
        const func =
            typeof intf === "undefined" || intf === ""
                ? this.pluginModule[jsMethod]
                : this.pluginModule[kebabToCamel(intf)][jsMethod];

        return func(...params);
    }

    resourceCall(
        intf: string | undefined,
        type: string,
        handle: number | undefined,
        method: string,
        params: any[],
    ) {
        if (!this.isInstantiated) {
            throw new PluginInvalid(this.id);
        }

        const jsType = kebabToPascal(type);
        const jsMethod = kebabToCamel(method);

        if (method === "constructor") {
            if (handle !== undefined) {
                throw new InvalidCall(
                    this.id,
                    intf,
                    `Handle is not allowed for ${type}.constructor`,
                );
            }
            const module = intf
                ? this.pluginModule[kebabToCamel(intf)]
                : this.pluginModule;
            const resourceClass = module?.[jsType];
            if (!resourceClass) {
                throw new InvalidCall(this.id, intf, `${type}.constructor`);
            }

            const resource = new resourceClass(...params);
            const resourceHandle = this.nextResourceHandle++;
            this.resources.set(resourceHandle, resource);

            return resourceHandle;
        }

        if (handle === undefined) {
            throw new InvalidCall(
                this.id,
                intf,
                `${type}.${method} call missing handle`,
            );
        }

        const resource = this.resources.get(handle);
        if (!resource) {
            throw new InvalidCall(
                this.id,
                intf,
                `${type}.${method} invalid handle`,
            );
        }

        if (typeof resource[jsMethod] !== "function") {
            throw new InvalidCall(
                this.id,
                intf,
                `${type}.${method} is not a function`,
            );
        }

        return resource[jsMethod](...params);
    }

    getJson(): string {
        assertTruthy(this.componentAPI, "Component API undefined");
        return this.componentAPI.debug;
    }
}
