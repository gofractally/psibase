// What the package and its page say of themselves, held together: the store's listing, the site's policy, the
// document, the build's list of the site's files, and that nothing from the log is ever put on the page as markup.
//   node --test tests/site.test.cjs tests/ways.test.cjs      (from packages/user/Activity)
const test = require("node:test");
const assert = require("node:assert/strict");
const { existsSync, readFileSync, readdirSync, statSync } = require("node:fs");
const { join } = require("node:path");
const at = (...path) => join(__dirname, "..", ...path);
const read = (...path) => readFileSync(at(...path), "utf8");
const filesOf = (folder) => readdirSync(at(folder)).flatMap((name) => (statSync(at(folder, name)).isDirectory() ? filesOf(join(folder, name)) : [join(folder, name)]));
const cmake = readFileSync(at("..", "..", "..", "CMakeLists.txt"), "utf8");
const block = cmake.slice(cmake.indexOf("OUTPUT ${SERVICE_DIR}/Activity.psi"), cmake.indexOf("OUTPUT ${SERVICE_DIR}/Home.psi"));

test("the package lists itself, at install and at boot, in the words of its listing", () => {
    const profile = JSON.parse(read("listing", "profile.json"));
    const listed = { sender: "activity", service: "appstore", method: "listIfReady", data: { folder: "/site", name: profile.name, line: profile.summary, category: profile.category } };
    const install = JSON.parse(read("postinstall.json"));
    assert.deepEqual(install, [{ sender: "activity", service: "http", method: "setPublic", data: { isPublic: true } }, listed]);
    assert.deepEqual(JSON.parse(read("postboot.json")), [listed]);
    // What the store draws: the description and the icon ride in the site.
    for (const file of [["listing", "appstore", "listing.md"], ["listing", "appstore", "img", "icon.svg"]]) assert.ok(existsSync(at(...file)), file.join("/"));
    // (The store takes a line of at most 80 characters and an icon it can show at any size.)
    assert.ok(profile.summary.length <= 80, String(profile.summary.length));
    assert.match(read("listing", "appstore", "img", "icon.svg"), /^<svg [^>]*viewBox="0 0 120 120"/);
});

test("the build makes the package from this folder, for the account `activity`, and names every file of the site", () => {
    assert.ok(block.length > 0 && block.length < 4000, "the Activity block of the top-level CMakeLists.txt");
    assert.match(block, /^\s*NAME Activity$/m);
    assert.match(block, /^\s*SERVICE activity$/m);
    assert.match(block, /SITE GLOB \$\{ACTIVITY_DIR\}\/site\/\*\s+\/$/m);
    for (const [from, to] of [["site-settings/_csp", "/_csp"], ["listing/profile.json", "/profile.json"], ["listing/appstore", "/appstore"]]) assert.ok(block.includes(`SITE \${ACTIVITY_DIR}/${from} ${to}\n`), from);
    for (const script of ["POSTINSTALL ${ACTIVITY_DIR}/postinstall.json", "POSTBOOT ${ACTIVITY_DIR}/postboot.json"]) assert.ok(block.includes(script), script);
    // A site kept in Files is put there through `ipfs`, and the package lists itself in the store.
    for (const needs of ["Ipfs", "AppStore", "Supervisor", "CommonApi", "HttpServer"]) assert.ok(block.includes(`"${needs}(^\${PSIBASE_VERSION}.0)"`), needs);
    // A folder taken whole is copied when the package is made: a file not named would not make it again.
    const depends = block.slice(block.indexOf("DEPENDS ${ACTIVITY_DIR}"));
    const named = [...depends.matchAll(/\$\{ACTIVITY_DIR\}\/(\S+)/g)].map((m) => m[1]).sort();
    assert.deepEqual(named, filesOf("site").concat(filesOf(join("listing", "appstore"))).sort());
    // ONE FILE OF THE SITE IS BUILT (ui/): the reader of an action's arguments. It is served beside the plain files
    // under a name none of them has, the package waits for its build, and the build is one of the yarn project's.
    assert.ok(block.includes("SITE ${ACTIVITY_DIR}/ui/dist/arguments.js /js/arguments.js\n"));
    assert.match(depends, /\$\{Activity_js_DEP\}\s*\)/);
    assert.ok(!filesOf("site").includes(join("site", "js", "arguments.js")));
    const pages = readFileSync(at("..", "..", "..", "web-apps.cmake"), "utf8");
    assert.match(pages, /add_page_build\(Activity_js \$\{CMAKE_CURRENT_SOURCE_DIR\}\/packages\/user\/Activity\/ui\s+BYPRODUCTS \$\{CMAKE_CURRENT_SOURCE_DIR\}\/packages\/user\/Activity\/ui\/dist\/arguments\.js\s+DEPENDS \$\{YARN_INSTALL_STAMP\} CommonApiCommonLib_js\s+COMMAND yarn build\s+\)/);
    assert.ok(pages.includes("set(Activity_js_DEP Activity_js ${CMAKE_CURRENT_SOURCE_DIR}/packages/user/Activity/ui/dist/arguments.js)"));
    assert.ok(JSON.parse(readFileSync(at("..", "..", "..", "package.json"), "utf8")).workspaces.packages.includes("packages/user/Activity/ui"));
    assert.match(read("ui", "vite.config.mts"), /input: \{ arguments: path\.resolve\(appDirectory, "src\/arguments\.ts"\) \},\s+preserveEntrySignatures: "strict",\s+output: \{ format: "es", entryFileNames: "\[name\]\.js" \}/);
    assert.match(read("ui", "src", "arguments.ts"), /^export \{ readArgumentsJson \} from "@shared\/lib\/action-arguments";$/m);
    // It is among the packages the build makes, installs and indexes.
    assert.match(cmake, /^write_package_index\(package-index[^)]*\bActivity\b/m);
    assert.ok(cmake.includes("${SERVICE_DIR}/Activity.psi\n          ${SERVICE_DIR}/Home.psi"));
});

test("it is in every default set that has Home, and in no other", () => {
    // (Each default set is a package whose PACKAGE_DEPENDS names its packages. The Accounts page shows a person "Your
    // activity" wherever it is shown in Home, and that press ends at a page that is not there on a network without
    // this package: so the sets with Home have it, and everything the package itself needs is in each of them.)
    const sets = Object.fromEntries([...cmake.matchAll(/^\s+NAME (DevDefault|ProdDefault|PrivDefault|Minimal|TestDefault)\n(?:(?!psibase_package\()[^])*?PACKAGE_DEPENDS ([^)]*)\)/gm)].map((m) => [m[1], m[2].split(/\s+/).filter(Boolean)]));
    assert.deepEqual(Object.keys(sets), ["DevDefault", "ProdDefault", "PrivDefault", "Minimal", "TestDefault"]);
    const needs = [...block.matchAll(/"(\w+)\(\^\$\{PSIBASE_VERSION\}\.0\)"/g)].map((m) => m[1]);
    assert.deepEqual(needs, ["HttpServer", "Ipfs", "Accounts", "CommonApi", "Supervisor", "Www", "AppStore"]);
    for (const [name, packages] of Object.entries(sets)) {
        assert.equal(packages.includes("Activity"), packages.includes("Home"), name);
        if (packages.includes("Activity")) for (const need of needs) assert.ok(packages.includes(need), `${name}: ${need}`);
    }
    assert.deepEqual(Object.keys(sets).filter((name) => sets[name].includes("Activity")), ["DevDefault", "ProdDefault", "PrivDefault"]);
});

test("the site's policy: Home may frame the page, the page frames nothing and runs only its own files", () => {
    const policy = Object.fromEntries(
        read("site-settings", "_csp")
            .trim()
            .split(";")
            .filter(Boolean)
            .map((part) => [part.split(" ")[0], part.split(" ").slice(1)]),
    );
    assert.deepEqual(policy["frame-src"], ["'none'"]);
    assert.deepEqual(policy["frame-ancestors"], ["'self'", "home.{{root}}"]);
    assert.deepEqual(policy["script-src"], ["'self'"]);
    assert.deepEqual(policy["style-src"], ["'self'"]);
    assert.deepEqual(policy["connect-src"], ["'self'"]);
    assert.deepEqual(policy["object-src"], ["'none'"]);
    assert.deepEqual(policy["base-uri"], ["'none'"]);
    assert.deepEqual(policy["form-action"], ["'none'"]);
    assert.ok(!/unsafe|\*|https?:/.test(read("site-settings", "_csp")));
});

test("the document says host-only, and every file it names is in the site", () => {
    const html = read("site", "index.html");
    assert.match(html, /<meta name="psibase-plugins" content="host-only" \/>/);
    assert.match(html, /<meta name="referrer" content="no-referrer" \/>/);
    const named = [...html.matchAll(/(?:src|href)="([^"]+)"/g)].map((m) => m[1]);
    const own = named.filter((name) => !name.startsWith("/common/"));
    assert.deepEqual(named.filter((name) => name.startsWith("/common/")).sort(), ["/common/common-lib.js", "/common/preferences.js"]);
    for (const name of own) assert.ok(existsSync(at("site", name)), name);
    // And the other way: no file of the site is left out of the page (the icon is the store's too).
    assert.deepEqual(own.slice().sort(), filesOf("site").map((file) => file.replace(/^site\//, "")).filter((name) => name !== "index.html").sort());
    // The order the page needs: the decisions, the page, then the layer that tells the page it is there.
    const scripts = [...html.matchAll(/<script[^>]* src="(js\/[^"]+)"/g)].map((m) => m[1]);
    assert.deepEqual(scripts, ["js/ways.js", "js/app.js", "js/data.js"]);
    // The policy lets no script or style written into the document run: there is none.
    assert.ok(!/<script(?![^>]* src=)/.test(html));
    assert.ok(!/<style|\sstyle=|\son[a-z]+=/.test(html));
});

test("nothing from the log is put on the page as markup, and nothing is read on a timer", () => {
    for (const file of ["app.js", "data.js", "ways.js"]) {
        const source = read("site", "js", file);
        for (const way of ["innerHTML", "outerHTML", "insertAdjacentHTML", "document.write", "DOMParser", "createContextualFragment", "srcdoc", "eval(", "new Function", "setInterval"]) assert.ok(!source.includes(way), `${file}: ${way}`);
        // One file is loaded by script: the page's own reader of an action's arguments, by the data layer, by its name.
        assert.deepEqual(source.match(/\bimport\([^)]*\)/g) || [], file === "data.js" ? ['import("./arguments.js")'] : [], `${file}: import(`);
        // No style is written by script (the policy would refuse it), and nothing is sent or kept by this page but
        // what is said next.
        assert.ok(!/\.style\b|\bstyle:/.test(source), `${file}: a style`);
        assert.ok(!/sessionStorage|indexedDB|document\.cookie|fetch\(|XMLHttpRequest|WebSocket|postMessage/.test(source), `${file}: keeps or sends`);
    }
    // ONE THING IS KEPT BY THE PAGE ITSELF (issue 3176): the schema a service gave, by the data layer, under the
    // service's name. It is written in one place and read in one; the page and its decisions keep nothing.
    assert.deepEqual(read("site", "js", "data.js").match(/\blocalStorage\.[^\n]*/g), ["localStorage.getItem(`schema:${service}`));", "localStorage.setItem(`schema:${service}`, ways.schemaToKeep(text, Date.now()));"]);
    for (const file of ["app.js", "ways.js"]) assert.ok(!/localStorage/.test(read("site", "js", file)), file);
    // ONE THING IS ASKED OF THE NETWORK BY THE PAGE ITSELF: the schema a service publishes, by the data layer, through
    // the network's library, at the page's own address. The page and its decisions ask for nothing.
    assert.deepEqual(read("site", "js", "data.js").match(/\bgetText\([^\n]*/g), ["getText(proxyUrl(\"packages\", `/schema?service=${encodeURIComponent(service)}`)).then("]);
    for (const file of ["app.js", "ways.js"]) assert.ok(!/getText|proxyUrl|siblingUrl|postGraphQL/.test(read("site", "js", file)), file);
    const page = read("site", "js", "app.js");
    // Every link the page makes is a place in the page itself.
    const links = [...page.matchAll(/href: (`[^`]*`|"[^"]*")/g)].map((m) => m[1].slice(1, -1));
    assert.ok(links.length >= 5);
    for (const link of links) assert.ok(link.startsWith("#/"), link);
    // (And one more `href`: where the page reads the address of the link that was pressed, below.)
    assert.equal((page.match(/\bhref\b/g) || []).length, links.length + 1);
    // A PLACE IS GONE TO BY THE PAGE, never by a move of the frame (in WebKit a frame fires `load` for a move inside
    // one document, and Home covers a page whose frame loads twice: gofractally/psibase#2723): one listener for a
    // press anywhere on the page, which asks `ways.placeOf`, stops the browser's own following and writes the
    // address; and nothing else moves the page. (The page's other listener of a press closes an open "i".)
    assert.deepEqual(page.match(/document\.addEventListener\("click", \([a-z]+\) =>/g), ['document.addEventListener("click", (event) =>', 'document.addEventListener("click", (press) =>']);
    assert.ok(page.includes('document.addEventListener("click", (event) => !event.target.closest(".tip") && closeTips());'));
    assert.match(page, /const place = link && ways\.placeOf\(press, link\.getAttribute\("href"\), location\.hash\);\s+if \(!place\) return;\s+press\.preventDefault\(\);\s+if \(!place\.same\) history\.pushState\(null, "", place\.to\);\s+draw\(\);/);
    assert.match(page, /window\.addEventListener\("popstate", draw\);\s+window\.addEventListener\("hashchange", draw\);/);
    assert.ok(!/location\.(hash|href|pathname|search)\s*=[^=]|location\.(assign|replace|reload)\(|history\.(back|forward|go|replaceState)\(|\.click\(\)/.test(page), "the page moves itself another way");
    // Words are set as text, and attributes by `setAttribute`, in the one place elements are made.
    assert.equal((page.match(/createElement\(/g) || []).length, 1);
    assert.equal((page.match(/\.textContent = /g) || []).length, 1);
    // The one timer is the scroll to a part of the write-up.
    assert.equal((page.match(/setTimeout\(/g) || []).length, 1);
    assert.match(page, /setTimeout\(\(\) => \{\s+const target = at && document\.getElementById\(at\);/);
});

test("the preview is the page itself, with made-up rows in place of the data layer", () => {
    const tool = read("tools", "preview.sh");
    for (const file of ["site/style.css", "site/icon.svg", "site/js/ways.js", "site/js/app.js", "data/mock.js"]) assert.ok(tool.includes(`"$here/${file}"`), file);
    assert.ok(!/\brm\b/.test(tool), "the tool deletes nothing");
    // The made-up layer answers the same calls as the real one.
    const calls = (source) => [...source.slice(source.indexOf("window.ActivityData = {")).matchAll(/^\s{4,8}([a-z]+)\b[:,(]/gm)].map((m) => m[1]);
    const ALL = ["who", "rows", "row", "read", "today", "space", "keep", "level", "improve"];
    assert.deepEqual(calls(read("data", "mock.js")), ALL);
    assert.deepEqual(calls(read("site", "js", "data.js")), ALL);
    // And the page asks for nothing else.
    const page = read("site", "js", "app.js");
    assert.deepEqual([...new Set([...page.matchAll(/(?<![\/\w])data\.([a-z]+)\b/g)].map((m) => m[1]))].sort(), ALL.slice().sort());
    // And it is not part of the site.
    assert.ok(!filesOf("site").some((file) => /mock/.test(file)));
});
