// THE SERVICE OF A NAMESPACE A PLUGIN IMPORTS IS READ FROM ITS SERVICE'S MAP BY THE NAMESPACE, a word from the
// plugin's file. ONLY AN ENTRY OF THE MAP'S OWN IS AN ANSWER, also for a namespace every object has a member of
// (`constructor`, `toString`, `hasOwnProperty`, `__proto__`): a map that does not name it has no service for it,
// in the reader's own words, and a map that names it gives the service it names. With no map a namespace is its
// own service.
import { describe, expect, it } from "vitest";

import { getPluginService } from "./loader";

/** Four names every object has a member of, and one that none has. */
const NAMES = ["constructor", "toString", "hasOwnProperty", "__proto__", "shop"] as const;

describe("the service of a namespace, read from a service's map (`getPluginService`)", () => {
    it.each(NAMES)("a map that does not name the namespace %s has no service for it", (namespace) => {
        // FAULT CAUGHT: a member every object has is handed back as the namespace's service.
        expect(() => getPluginService({ tokens: "tokens" }, namespace)).toThrow(`Cannot find service for ${namespace}`);
    });

    it.each(NAMES)("a map that names the namespace %s gives the service it names", (namespace) => {
        // (An entry of the map's own under that name, whatever the name.)
        const map = Object.fromEntries([
            ["tokens", "tokens"],
            [namespace, "bob"],
        ]);
        // FAULT CAUGHT: an entry of the map's own is not found, or the namespace is handed back in place of what the map names.
        expect(getPluginService(map, namespace)).toBe("bob");
    });

    it.each(NAMES)("with no map the namespace %s is its own service", (namespace) => {
        // FAULT CAUGHT: a service that has no map has no service for any namespace.
        expect(getPluginService(null, namespace)).toBe(namespace);
    });
});
