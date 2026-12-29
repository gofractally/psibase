// THE FIRST STEP OF CREATE OFFERS THE SETS THE NODE'S PACKAGE LIST NAMES (gofractally/psibase#2395).
//
// The page knows three sets a network is made from: DevDefault ("Development"), ProdDefault
// ("Production") and PrivDefault ("Private"). Which of them a node can boot is said by the node's
// package list (`/packages/index.json`), and a list is not always the base's: a network's own
// list names what that network is made from (psinet's names ProdDefault alone).
//
// THE FAULT: the page drew its template cards only where the list named BOTH DevDefault and
// ProdDefault (and then all three cards, whatever the list said of PrivDefault). On a list that
// names one of them it drew the heading "Boot template" and nothing under it; Continue did
// nothing; no chain could be made from the page. (Met on psinet's package set, 2026-12-28.)
//
// WHAT IS RUN: the page's own decision (src/hooks/use-templated-packages.ts, `offeredTemplates`
// and `noTemplateWords`) on the chain's packages of a list (src/lib/chain-packages.ts), and its
// selection for a template so offered.
//
// WHAT IS READ INSTEAD OF RUN: the page's component and its cards cannot be loaded here (they are
// drawn by the browser's libraries), so that they draw what the decision says, and fix no set's
// name themselves, is held by their sources, in the last test. The walk of the admin page
// (e2e/production-walk.mjs) is what sees the cards in a browser.
//
// yarn test (from packages/local/XAdmin/ui)
import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { register } from "node:module";
import test from "node:test";

const read = (path) => readFileSync(new URL(path, import.meta.url), "utf8");

// (The files name their neighbours as the bundler finds them; the wasm's resolver is a stand-in
// of this file's.)
register(
    `data:text/javascript,${encodeURIComponent(`
        const src = new URL("../src/", ${JSON.stringify(import.meta.url)}).href;
        const stand = (source) => ({ url: "data:text/javascript," + encodeURIComponent(source), shortCircuit: true });
        const STAND_INS = {
            "@/types": "export const PackageInfo = undefined, PackageMeta = undefined, PackageRef = undefined;",
            "@/lib/get-required-packages": "export const getRequiredPackages = (index, names) => globalThis.templateStandIns.resolve(index, names);",
        };
        export async function resolve(specifier, context, next) {
            if (!(context.parentURL ?? "").startsWith(src)) return next(specifier, context);
            if (specifier in STAND_INS) return stand(STAND_INS[specifier]);
            if (specifier.startsWith("@/")) return next(src + specifier.slice(2) + ".ts", context);
            const near = specifier.startsWith("./") || specifier.startsWith("../");
            if (near && !/[.](ts|mjs|js|json)$/.test(specifier)) return next(specifier + ".ts", context);
            return next(specifier, context);
        }
    `)}`,
);

// The wasm's resolver: what is named, and all it depends on.
globalThis.templateStandIns = {
    resolve: (index, names) => {
        const found = new Map();
        const add = (name) => {
            const pack = index.find((each) => each.name === name);
            assert.ok(pack, `${name}: in the list`);
            if (found.has(name)) return;
            found.set(name, pack);
            pack.depends.forEach((each) => add(each.name));
        };
        names.forEach(add);
        return [...found.values()];
    },
};

const { getDefaultSelectedPackages, noTemplateWords, offeredTemplates } = await import("../src/hooks/use-templated-packages.ts");
const { chainPackages } = await import("../src/lib/chain-packages.ts");

const entry = (name, scope, depends = []) => ({
    name,
    version: "0.29.0",
    description: "",
    depends: depends.map((each) => ({ name: each, version: "^0.29.0" })),
    accounts: [],
    file: `${name}.psi`,
    sha256: "",
    ipfs: "",
    scope,
});
/** A node's list: these sets (each names the same two packages), two packages of a chain, and the node's own. */
const listWith = (...sets) => [
    ...sets.map((set) => entry(set, "network", ["Accounts", "Transact"])),
    entry("Accounts", "network"),
    entry("Transact", "network"),
    entry("XAdmin", "local"),
    entry("XDefault", "local", ["XAdmin"]),
];
/** What the page gives its decision: the chain's packages of the list (src/pages/create-page.tsx). */
const offered = (list) => offeredTemplates(chainPackages(list));
const words = (list) => noTemplateWords(chainPackages(list));

test("a list that names ONE of the sets (psinet's: ProdDefault alone): one card, Production's, and its set is the selection", () => {
    const list = listWith("ProdDefault");
    // (The fault: nothing offered, because DevDefault is not in the list.)
    assert.deepEqual(offered(list), ["prod"]);
    assert.equal(words(list), undefined);
    assert.deepEqual(getDefaultSelectedPackages("prod", chainPackages(list)).map((pack) => pack.name).sort(), ["Accounts", "ProdDefault", "Transact"]);
    // And so for each of the others alone.
    assert.deepEqual(offered(listWith("DevDefault")), ["dev"]);
    assert.deepEqual(offered(listWith("PrivDefault")), ["priv"]);
});

test("the base's list names all three: the three cards, in the order they have always had", () => {
    const list = listWith("PrivDefault", "DevDefault", "ProdDefault");
    assert.deepEqual(offered(list), ["dev", "prod", "priv"]);
    assert.equal(words(list), undefined);
});

test("a list that names two of the sets: those two, and no card for the set it does not name", () => {
    // (The fault: the Private card drawn all the same, and the page failing when it is pressed:
    // "Failed to find relevant package for PrivDefault".)
    assert.deepEqual(offered(listWith("DevDefault", "ProdDefault")), ["dev", "prod"]);
});

test("a list that names NONE of the sets: no card, and one sentence that says so, with what the list holds", () => {
    const list = [...listWith(), entry("Tokens", "network", ["Accounts"])];
    assert.deepEqual(offered(list), []);
    assert.equal(
        words(list),
        'This node\'s package list names none of the sets a network is made from here (DevDefault, ProdDefault, PrivDefault): it holds 3 packages for a chain, to be chosen under "Advanced" in the summary, after Continue.',
    );
    // One package is "1 package".
    assert.match(noTemplateWords([entry("Accounts", "network")]), /: it holds 1 package for a chain, to be chosen under "Advanced"/);
    // A list with nothing for a chain says that, and sends nobody on to choose among nothing.
    assert.equal(
        noTemplateWords([]),
        "This node's package list names none of the sets a network is made from here (DevDefault, ProdDefault, PrivDefault): it holds no package for a chain, so no network can be made from it.",
    );
});

test("a set that only the node's own packages name is not a set of a chain: it is not offered", () => {
    // (A node service handed to a boot fails it part-way: src/lib/chain-packages.ts.)
    const list = [...listWith(), entry("ProdDefault", "local")];
    assert.deepEqual(offered(list), []);
    assert.match(words(list), /^This node's package list names none of the sets/);
});

test("the page and its cards draw what that decision says, and fix no set's name themselves", () => {
    const page = read("../src/pages/create-page.tsx");
    const cards = read("../src/components/forms/chain-mode-form.tsx");
    const summary = read("../src/components/installation-summary.tsx");
    // The names of the sets are in one place (src/hooks/use-templated-packages.ts).
    for (const [file, source] of [
        ["create-page.tsx", page],
        ["chain-mode-form.tsx", cards],
        ["installation-summary.tsx", summary],
    ]) {
        assert.doesNotMatch(source, /(Dev|Prod|Priv)Default/, file);
    }
    // (The fault itself: `{devTemplate && prodTemplate && (<ChainTypeForm ...`.)
    assert.doesNotMatch(page, /devTemplate|prodTemplate/);
    assert.match(page, /offeredTemplates\(packages\)/);
    assert.match(page, /noTemplateWords\(packages\)/);
    assert.match(page, /<ChainTypeForm[^>]*\boffered=\{offered\}/);
    // Each card is drawn where its template is offered, and nowhere else.
    for (const template of ["dev", "prod", "priv"]) {
        assert.equal(cards.split(`offered.includes("${template}") && (`).length, 2, `the card of "${template}", in chain-mode-form.tsx`);
    }
    assert.equal(cards.split("<TemplateCard").length, 4, "three cards in chain-mode-form.tsx");
    // A Create with no template is not called a Production one in its summary.
    assert.doesNotMatch(page, /template \?\? "prod"/);
});
