import { QualifiedPluginId } from "@psibase/common-lib";

import { assert } from "@/utils";

import { Supervisor } from "../supervisor";
import { Plugin } from "./plugin";
import { PluginHost } from "./plugin-host";
import { componentArrived } from "../progress";
import { PluginNameRefused } from "./errors";
import { isPluginId } from "./plugin-name";
import { notePlugin } from "./prefetch";
import { LoadedPlugin, ServiceContext } from "./service-context";

export class Plugins {
    private supervisor: Supervisor;

    // A Map: a service's name is a word from outside, and a Map has an
    // entry only for a name that was put into it, where an object answers
    // some names with members of its own.
    private serviceContexts = new Map<string, ServiceContext>();

    private getServiceContext(service: string): ServiceContext {
        let context = this.serviceContexts.get(service);
        if (!context) {
            context = new ServiceContext(
                service,
                new PluginHost(this.supervisor),
            );
            this.serviceContexts.set(service, context);
        }
        return context;
    }

    // `note`: told of each plugin as it is first loaded. A page's own set
    // notes them as what its app needs (prefetch.ts); a set that prepares
    // another app's plugins ahead (Supervisor.prepareFor) keeps its own list.
    // `arrived`: told when a plugin's file is here. A page's own set
    // reports it to the page that waits (progress.ts); a set that prepares
    // ahead, which nobody waits for, reports nothing.
    constructor(
        supervisor: Supervisor,
        private note: (plugin: QualifiedPluginId) => void = notePlugin,
        private arrived: () => void = componentArrived,
    ) {
        this.supervisor = supervisor;
    }

    // A PLUGIN'S ID IS HELD TO ITS FORM AT THE SET'S TWO DOORS, `getPlugin` and `getAssertPlugin`, BEFORE ANYTHING IS
    // MADE OF IT (plugin-name.ts). The two are the only ways to a service's context, and so to all that is asked
    // of a host for a plugin: the context asks the dependency service about the service by its name, and makes
    // the plugin, which asks for its file at the address made of both names. An id that is refused makes no
    // context and no plugin: no host is asked anything, nothing of it stays in this set or is noted, and whoever
    // asked is told (`PluginNameRefused`), as for a plugin whose file is not had.
    //
    // WHO PASSES, by search for the callers of the two. `getPlugin`: the loader's walk (plugin-loader.ts), by
    // which a page's call, its `getJson` and `preloadPlugins`, a plugin's import, the auth services of the
    // connected accounts and what is prepared ahead for another app (`Supervisor.prepareFor`, a set of its own)
    // come here; and what follows a preload (`getJson`, the roles' two looks). `getAssertPlugin`: `Supervisor.call`
    // and `callResource`, which is every call of a plugin, one plugin's of another and `callDyn` too.
    // (`find` only reads: it makes nothing, and a name that was never let in has no entry.)
    private held(plugin: QualifiedPluginId): void {
        if (!isPluginId(plugin)) throw new PluginNameRefused(plugin);
    }

    public getPlugin(plugin: QualifiedPluginId): LoadedPlugin {
        this.held(plugin);
        const loaded = this.getServiceContext(plugin.service).loadPlugin(plugin.plugin);
        if (loaded.new) {
            this.note(plugin);
            void loaded.plugin.fetched.then(this.arrived, () => undefined);
        }
        return loaded;
    }

    /** The plugin if it was asked for before; nothing is made or loaded (unlike `getPlugin`). */
    public find(plugin: QualifiedPluginId): Plugin | undefined {
        return this.serviceContexts.get(plugin.service)?.find(plugin.plugin);
    }

    public getAssertPlugin(plugin: QualifiedPluginId): Plugin {
        this.held(plugin);
        const loaded = this.getServiceContext(plugin.service).loadPlugin(
            plugin.plugin,
        );
        assert(
            loaded.new === false,
            `Tried to call plugin ${plugin.service}:${plugin.plugin} before initialization`,
        );
        return loaded.plugin;
    }

    // Instantiates all plugins that have been loaded.
    // This is required before any plugin functions can be executed.
    //
    // Plugins are left instantiated - callers must explicitly dispose of them
    //   using `disposeAll` to properly clean up and free their memory.
    public async instantiateAll(): Promise<void> {
        await Promise.all(
            [...this.serviceContexts.values()].map((c) => c.instantiateAll()),
        );
    }

    // Dispose of *every* instantiated wasm. `compiledPlugin` references are
    //   preserved on each Plugin, so bfcache restore can re-instantiate
    //   without re-fetching or re-compiling.
    //
    // This allows the gc to reclaim memory associated with the instantiated
    //   plugins.
    public disposeAll(): string[] {
        return [...this.serviceContexts.values()].flatMap((c) =>
            c.disposeAll(),
        );
    }
}
