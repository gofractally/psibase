// Run the same browser suites under Vitest in a Psibase workspace. Test-only
// substitutions are declared by the app in tests/pside.json. Never load this
// plugin in the production build.
import { readFileSync } from "node:fs";
import { dirname, relative, resolve } from "node:path";

type Plan = {
    imports?: Record<string, string>;
    mount?: Record<string, string>;
    preamble?: Record<string, string>;
};

export function psiDeTests(ui: string) {
    const root = dirname(ui);
    const plan: Plan = JSON.parse(readFileSync(resolve(root, "tests/pside.json"), "utf8"));
    const runner = resolve(ui, ".pside-spec.ts");
    const react = resolve(ui, ".pside-act.ts");
    const server = resolve(ui, ".pside-static.ts");
    return {
        name: "pside-vitest",
        enforce: "pre" as const,
        resolveId(name: string, from?: string) {
            if (!from || !from.startsWith(root + "/")) return;
            const target = plan.imports?.[name];
            if (typeof target === "string") return resolve(root, target);
            if (!name.startsWith(".")) return;
            const file = resolve(dirname(from), name).replace(/\.ts$/, "");
            if (file === resolve(root, "tests/spec")) return runner;
            if (file === resolve(root, "tests/act")) return react;
            if (file === resolve(root, "tests/vendor/static.js") || file === resolve(root, "tests/vendor/static.mjs")) return server;
        },
        load(id: string) {
            if (id === runner) return 'import * as api from "vitest"; export const suite = () => api;';
            if (id === server) return 'export { renderToStaticMarkup } from "react-dom/server";';
            if (id === react) return 'export { act } from "react"; export function click(el: HTMLElement) { el.click(); }';
            if (id.startsWith(root + "/") && id.endsWith("?bytes")) {
                const bytes = readFileSync(id.slice(0, -6));
                return "export default new Uint8Array([" + bytes.join(",") + "]);";
            }
        },
        transform(source: string, id: string) {
            if (id.includes("?")) return;
            const key = relative(root, id);
            const preamble = plan.preamble?.[key];
            const mount = plan.mount?.[key];
            if (!preamble && !mount) return;
            if (mount) {
                if (!/^[A-Za-z_$][\w$]*$/.test(mount)) throw Error("Invalid mount name");
                // Keep static imports at module scope and run the page entry for
                // each fresh test session, as in the PsiDE test frame.
                const imports = [...source.matchAll(/^import\s+(?:[^;]*?\s+from\s+)?["'][^"']+["'];/gm)];
                const last = imports[imports.length - 1];
                const start = last ? last.index! + last[0].length : 0;
                source = source.slice(0, start) + "\nexport function " + mount + "() {\n" + source.slice(start) + "\n}";
            }
            return (preamble ?? "") + "\n" + source;
        },
    };
}
