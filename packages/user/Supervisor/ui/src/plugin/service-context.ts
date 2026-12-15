import {
    guestFetchOptions,
    isSignInRequired,
    requestSignIn,
} from "../guest-session";
import { pluginString, postGraphQLGetJson, siblingUrl } from "@psibase/common-lib";

import { ServiceMap } from "../component-loading/loader";
import { HostInterface } from "../host-interface";
import { Plugin } from "./plugin";
import { takeMap } from "./prefetch";

export interface LoadedPlugin {
    plugin: Plugin;
    new: boolean;
}

type ServiceUiDeps = {
    data: {
        depsFor: {
            deps: {
                name: string;
                service: string;
            }[];
        };
    };
};

export async function getServiceMap(service: string): Promise<ServiceMap | null> {
    const url = siblingUrl(null, "dyn-ld", `/graphql`);
    const query = `query { depsFor(service: "${service}") { deps { name service }}}`;
    const result = await postGraphQLGetJson<ServiceUiDeps>(
        url,
        query,
        guestFetchOptions(url),
    ).catch((e) => {
        if (isSignInRequired(e)) requestSignIn();
        throw e;
    });
    // An answer WITHOUT `data` (the dependency service refused the question, or does not
    // know the name: `{ errors }`) is "no map", as an answer whose `depsFor` is null is:
    // read as it was, it threw a TypeError here, and the plugin it was for then stayed
    // half-made in the supervisor's set (missing-plugin.test.ts).
    if (result?.data?.depsFor) {
        const map = new Object() as ServiceMap;
        for (const { name, service } of result.data.depsFor.deps) {
            map[name] = service;
        }
        return map;
    } else {
        return null;
    }
}

// A service can serve multiple plugins, but each plugin does not have a meaninful identity
//   outside of the service that serves the plugin. This class is given a single host interface
//   from the supervisor, and facilitates loading that interface into each plugin served by the
//   service.
export class ServiceContext {
    private service: string;
    private plugins: Plugin[] = [];
    private hostInterface: HostInterface;
    private services: Promise<ServiceMap | null>;

    constructor(service: string, hostInterface: HostInterface) {
        this.service = service;
        this.hostInterface = hostInterface;
        // Already asked for at start-up if this app used the service before.
        const early = takeMap(service) as Promise<ServiceMap | null | undefined> | undefined;
        this.services = early
            ? early.then((map) => (map === undefined ? getServiceMap(service) : map))
            : getServiceMap(service);
    }

    loadPlugin(plugin: string): LoadedPlugin {
        let p: Plugin | undefined = this.plugins.find(
            (p) => p.id.service == this.service && p.id.plugin == plugin,
        );
        if (p) {
            return { plugin: p, new: false };
        }

        p = new Plugin(
            { service: this.service, plugin },
            this.hostInterface,
            this.services,
        );
        this.plugins.push(p);
        return { plugin: p, new: true };
    }

    /** The plugin of that name if it was asked for before; nothing is made or loaded. */
    find(plugin: string): Plugin | undefined {
        return this.plugins.find((p) => p.id.plugin === plugin);
    }

    hasLoaded(plugin: Plugin): boolean {
        return this.plugins.some(
            (p) =>
                p.id.plugin === plugin.id.plugin &&
                p.id.service === plugin.id.service,
        );
    }

    // A plugin that COULD NOT BE LOADED (its file was not there, or was not a plugin) is
    // left out: it stays in this set for as long as the supervisor lives, and started with
    // the others it failed every entry after it, whichever plugin that entry called
    // ("Plugin either invalid or called before ready." for every call of a page:
    // missing-plugin.test.ts). Whoever calls THAT plugin is told, by the call itself
    // (`Plugin.call`), which plugin and which address. Nothing else is skipped: a plugin
    // that is still on its way fails here as before.
    async instantiateAll(): Promise<void> {
        await Promise.all(this.plugins.filter((p) => !p.failed).map((p) => p.instantiate()));
    }

    disposeAll(): string[] {
        const disposed: string[] = [];
        for (const plugin of this.plugins) {
            if (plugin.dispose()) {
                disposed.push(pluginString(plugin.id));
            }
        }
        return disposed;
    }
}
