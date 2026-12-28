// THE ONE RULE FOR A PLUGIN'S NAME, AND FOR A PLUGIN'S ID (`<service>:<plugin>`).
//
// A plugin's file is `/<plugin>.wasm` at the host of its service (prefetch.ts `pluginUrl`), and the dependency
// service is asked about the service by its name (service-context.ts `getServiceMap`). Both names are words from
// outside: a page's message, a plugin's import, a list an app's build wrote, what the device kept. So each is held
// to its form BEFORE an address or a question is made of it:
//   - the SERVICE is an account's name, by the tree's shared rule (packages/shared-ui/lib/account-form.ts
//     `isAccountName`). It may begin with a digit: a service is an account.
//   - the PLUGIN's own name is 1 to 32 of a-z, 0-9 and the hyphen, and does not begin with a hyphen. It is not an
//     account's name.
// No pattern for a plugin's name is written beside this one. Who holds a name to it: the set of plugins at its two
// doors (plugins.ts), the list of what an app needed last time (prefetch.ts `warm`), and the list an app's build
// wrote (warm.ts `readList`, for the plugin's own name; its service is an app's name there).
import type { QualifiedPluginId } from "@psibase/common-lib";

import { isAccountName } from "../../../../../shared-ui/lib/account-form.ts";

const PLUGIN_NAME = /^[a-z0-9][a-z0-9-]{0,31}$/;

/** Whether `name` is a plugin's own name. Text only: what is no text is no name, whatever it would read as. */
export const isPluginName = (name: unknown): name is string => typeof name === "string" && PLUGIN_NAME.test(name);

/**
 * Whether `id` names a plugin: its service an account's name, its plugin a plugin's own name. (The shared rule
 * itself takes text only: a service that is no text is no account's name.)
 */
export const isPluginId = (id: { service: unknown; plugin: unknown }): id is QualifiedPluginId => isAccountName(id.service as string) && isPluginName(id.plugin);
