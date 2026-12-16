// "Add node admin"'s field, drawn (the markup a first draw gives, by the page's own bundler: no browser), and the
// check that the account exists, asked directly.
import assert from "node:assert/strict";
import os from "node:os";
import path from "node:path";
import { after, before, test } from "node:test";
import { fileURLToPath } from "node:url";
import { createElement } from "react";
import { renderToStaticMarkup } from "react-dom/server";
import { createServer } from "vite";

const ui = path.dirname(path.dirname(fileURLToPath(import.meta.url)));
const packages = path.resolve(ui, "../../..");
/** The library's words (common-lib quiet-field.ts `WORDS_A_MANAGER_READS`). */
const WORDS = /user|name|account|login|log-in|sign-?in|e-?mail|password|passkey/i;
let server;
let load;

before(async () => {
    server = await createServer({
        root: ui,
        configFile: false,
        logLevel: "error",
        appType: "custom",
        cacheDir: path.join(os.tmpdir(), "x-admin-field-test"),
        server: { middlewareMode: true, hmr: false, watch: null, ws: false },
        optimizeDeps: { noDiscovery: true, include: [] },
        esbuild: { jsx: "automatic" },
        resolve: {
            alias: [
                // What asks the node is stood in for; the rest is the page's own source.
                { find: /^@shared\/lib\/get-account$/, replacement: path.join(ui, "test/fixtures/quiet/get-account.ts") },
                { find: /^@shared\/components\/avatar$/, replacement: path.join(ui, "test/fixtures/quiet/avatar.tsx") },
                { find: /^@\//, replacement: `${ui}/src/` },
                { find: /^@shared\//, replacement: `${packages}/shared-ui/` },
                // The library, as far as this field goes: the file its index exports the quiet field from. (The whole
                // index starts the dock's and the account's rounds as it loads, which need a browser.)
                { find: /^@psibase\/common-lib$/, replacement: `${packages}/user/CommonApi/common/packages/common-lib/src/quiet-field.ts` },
            ],
        },
    });
    load = (file) => server.ssrLoadModule(file);
});
after(() => server?.close());

// THE FAULT: the field was the shared sign-in field, which gives its input a `name` with "account" in it: a
// password manager takes it for a sign-in's and lays its saved accounts over it.
test("the field is nobody's sign-in to a browser: no name, an example for a placeholder, the library's attributes", async () => {
    const { AdminField } = await load("/test/fixtures/quiet/admin-field.tsx");
    const html = renderToStaticMarkup(createElement(AdminField));
    const inputs = html.match(/<input\b[^>]*>/g) ?? [];
    assert.equal(inputs.length, 1, html);
    const said = Object.fromEntries(Array.from(inputs[0].matchAll(/([\w-]+)="([^"]*)"/g), ([, name, value]) => [name, value]));
    assert.equal("name" in said, false, inputs[0]);
    assert.equal(said.placeholder, "alice");
    assert.deepEqual([said.type, said.autoComplete ?? said.autocomplete, said["data-form-type"], said["data-1p-ignore"]], ["text", "off", "other", "true"]);
    for (const word of [said.id ?? "", said["aria-label"] ?? ""]) assert.doesNotMatch(word, WORDS);
});

// THE FAULT: the field made quiet without the checks it had: an account nobody has is made a node admin.
test("an account nobody has is still refused at Add, in the same words; one that exists is not", async () => {
    const { existingAccountChecks } = await load("/src/components/forms/field-account-quiet.tsx");
    const told = [];
    const checks = existingAccountChecks((state) => told.push(state));
    assert.equal(await checks.onSubmitAsync({ value: "nobody" }), "Account does not exist");
    assert.deepEqual(told.at(-1), { validating: false, missing: true });
    assert.equal(await checks.onSubmitAsync({ value: "alice" }), undefined);
    assert.deepEqual(told.at(-1), { validating: false, missing: false });
    // A moment after the last key the same is looked up, and only the mark beside the field changes.
    assert.equal(checks.onChangeAsyncDebounceMs, 500);
    assert.equal(await checks.onChangeAsync({ value: "nobody" }), undefined);
    assert.deepEqual(told.at(-1), { validating: false, missing: true });
});

test("the dialog's field is that field, with those checks", async () => {
    const { readFileSync } = await import("node:fs");
    const page = readFileSync(path.join(ui, "src/configuration/node-admins.tsx"), "utf8");
    assert.match(page, /<FieldAccountQuiet\s+form=\{addForm\}\s+fields="admin"\s+label="Account name"\s+words=\{ADMIN_WORDS\}\s+disabled=\{isPending\}\s*\/>/);
    assert.doesNotMatch(page, /FieldAccountExisting/);
    assert.match(readFileSync(path.join(ui, "src/components/forms/field-account-quiet.tsx"), "utf8"), /validators=\{existingAccountChecks\(/);
});
