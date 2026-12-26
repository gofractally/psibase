import { hasTests, previewPath } from "./test-runner.mjs";
import { byteCount } from "./files.mjs";
import { withBrowser, isolatedPage } from "./test-browser.mjs";
import { runPreview } from "./test-preview.mjs";
const help = [
    "Usage: pside test [DIR] [options]",
    "Run the Tests tab on the current directory or another PsiDE checkout.",
    "  --list                Discover browser cases and local chain scenarios",
    "  --suite NAME          Run an exact suite or chain script path",
    "  --case NAME           Run an exact case (add --suite for duplicate names)",
    "  --all                 Run the root project and nested test projects",
    "  --ui                  Run the separate UI or Home preview scenario",
    "  --browser ENGINE      chromium (default) or webkit",
    "  --json                Emit the Tests export as JSON (also --report json)",
    "  --help                Show this help",
    "",
    "Uses a disposable browser and the local SDK. No live node or login required.",
    "Exit codes: 0 passed or listed, 1 test failure, 2 configuration or runner error.",
].join("\n");
function parse(args) {
    const values = new Map();
    const paths = [];
    for (let i = 0; i < args.length; i++) {
        const word = args[i];
        if (word === "--") {
            paths.push(...args.slice(i + 1));
            break;
        }
        if (!word.startsWith("-")) {
            paths.push(word);
            continue;
        }
        const [key, inline] = word.split(/=(.*)/s);
        if (values.has(key))
            throw Error("Repeated option " + key);
        if (["--browser", "--report", "--suite", "--case"].includes(key)) {
            const value = inline ?? args[++i];
            if (!value || (inline === undefined && value.startsWith("--")))
                throw Error("Missing value for " + key);
            values.set(key, value);
        }
        else if (inline === undefined && ["--json", "--list", "--discover", "--all", "--ui"].includes(key))
            values.set(key, "1");
        else
            throw Error("Unknown option " + word + ". Use pside test --help.");
    }
    if (paths.length > 1 || paths[0] === "")
        throw Error("Choose one project directory.");
    const browser = values.get("--browser") ?? "chromium";
    if (browser !== "chromium" && browser !== "webkit")
        throw Error("Choose chromium or webkit.");
    if (!["json", "text"].includes(values.get("--report") || "text") ||
        (values.has("--json") && values.get("--report") === "text"))
        throw Error("Choose one report format, text or json.");
    const all = values.has("--all"), ui = values.has("--ui");
    const discover = values.has("--list") || values.has("--discover");
    const suite = values.get("--suite"), check = values.get("--case");
    if (ui && (all || suite || check || discover))
        throw Error("Run --ui separately from the project tests.");
    if ((all || discover) && (suite || check))
        throw Error("Select a suite or case in a single project without --list or --all.");
    return { dir: paths[0] ?? ".", browser, all, discover, ui, suite, check };
}
function name(files, fallback) {
    const manifest = JSON.parse(new TextDecoder().decode(files.get("pside.json")));
    if (!manifest || Array.isArray(manifest) || typeof manifest !== "object")
        throw Error("Invalid project manifest.");
    return typeof manifest.name === "string" && manifest.name.trim() ? manifest.name : fallback;
}
function* projects(tree, all) {
    if (!all || hasTests(tree))
        yield { files: tree, path: "." };
    if (!all)
        return;
    // Construct one tree at a time, keeping the root snapshot read-only.
    for (const key of [...tree.keys()].sort()) {
        if (!key.endsWith("/pside.json"))
            continue;
        const prefix = key.slice(0, -"pside.json".length);
        const files = new Map();
        for (const [p, v] of tree)
            if (p.startsWith(prefix))
                files.set(p.slice(prefix.length), v);
        if (hasTests(files))
            yield { files, path: prefix.slice(0, -1) };
    }
}
// Playwright serializes this function. All execution of project code goes
// through the editor's own compiler worker and opaque, sandboxed test frame.
async function runInPage({ tree, discover, suite, check }) {
    const runner = "./test-runner.mjs";
    const { testSession } = await import(runner);
    const files = new Map(tree.map(([path, value]) => [path, Uint8Array.from(atob(value), c => c.charCodeAt(0))]));
    const run = testSession();
    const options = { signal: new AbortController().signal, log: () => { } };
    if (!suite && !check)
        return run(files, { ...options, discover });
    const list = await run(files, { ...options, discover: true });
    const pairs = [];
    for (const s of list.suites) {
        if (suite && suite !== s.name)
            continue;
        for (const c of s.checks)
            if (!check || check === c.name)
                pairs.push([s.name, c.name]);
    }
    if (!pairs.length)
        throw Error("No test matches this selection. Use --list to see exact names.");
    if (check && !suite && pairs.length !== 1)
        throw Error("Multiple suites have that case. Add --suite.");
    return run(files, { ...options, filter: pairs });
}
const clean = (s) => s.replace(/[\x00-\x1f\x7f-\x9f\u202a-\u202e\u2066-\u2069]/g, " ").slice(0, 2400);
function text(project, r) {
    const lines = [clean(project)];
    for (const s of r.suites) {
        lines.push("  " + clean(s.name) + " · " + s.checks.length);
        for (const c of s.checks)
            if (r.discover || c.state === "failed" || c.state === "skipped")
                lines.push("    " + (r.discover ? "" : c.state + "  ") + clean(c.name) + (c.error ? " · " + clean(c.error) : ""));
    }
    lines.push((r.discover ? r.total + " discovered" :
        r.passed + " passed · " + r.failed + " failed · " + r.skipped + " skipped") +
        " · " + Math.round(r.wallMs) + " ms");
    return lines.join("\n");
}
export async function testCLI(args, host) {
    const switches = args.includes("--") ? args.slice(0, args.indexOf("--")) : args;
    const json = switches.includes("--json") || switches.includes("--report=json") ||
        switches.some((x, i) => x === "--report" && switches[i + 1] === "json");
    const output = (code, data, text) => ({ code, text: json ? JSON.stringify(data) : text, stderr: !json && code === 2 });
    try {
        if (switches.includes("--help") || switches.includes("-h"))
            return output(0, { usage: help }, help);
        const opts = parse(args);
        const tree = await host.read(opts.dir);
        if (byteCount(tree) > 33554432)
            throw Error("Project exceeds the editor's 32 MiB limit.");
        const fallback = opts.dir.split(/[\\/]/).filter(Boolean).at(-1) || "Workspace";
        const label = name(tree, fallback);
        if (opts.ui && !previewPath(tree))
            throw Error("No UI or Home preview script was found.");
        if (!opts.ui && !opts.all && !hasTests(tree))
            throw Error("No project tests found. Expected tests/pside.json or a chain scenario.");
        return await withBrowser(host, opts.browser, async (browser, origin) => {
            if (opts.ui) {
                const r = await isolatedPage(browser, origin, true, page => runPreview(page, origin, tree));
                return output(r.ok ? 0 : 1, { project: label, ...r }, clean(label + " · " + r.summary));
            }
            const rows = [];
            const messages = [];
            let passed = 0, failed = 0, skipped = 0, ready = 0, errors = 0;
            for (const { files, path } of projects(tree, opts.all)) {
                let project = path;
                try {
                    project = name(files, path === "." ? label : path);
                    host.progress(clean(project) + " · " + opts.browser);
                    const input = { tree: [...files].map(([p, b]) => [p, host.encode(b)]),
                        discover: opts.discover, suite: opts.suite, check: opts.check };
                    const r = await isolatedPage(browser, origin, false, (page) => page.evaluate(runInPage, input));
                    if (!r.total)
                        throw Error("No matching tests.");
                    if (!opts.all)
                        return output(r.failed ? 1 : 0, { project, ...r }, text(project, r));
                    rows.push({ project, path, ...r });
                    messages.push(text(project, r));
                    passed += r.passed;
                    failed += r.failed;
                    skipped += r.skipped;
                    ready += r.ready;
                }
                catch (err) {
                    if (!opts.all)
                        throw err;
                    const error = clean(err instanceof Error ? err.message : String(err));
                    rows.push({ project, path, error });
                    messages.push(clean(project) + " · " + error);
                    errors++;
                }
            }
            if (!rows.length)
                throw Error("No testable project found.");
            const total = passed + failed + skipped + ready;
            messages.push(rows.length + " projects · " + (opts.discover ? ready + " discovered" :
                passed + " passed · " + failed + " failed · " + skipped + " skipped") + " · " + errors + " errors");
            return output(errors ? 2 : failed ? 1 : 0, { projects: rows, total, passed, failed, skipped, ready, errors }, messages.join("\n\n"));
        });
    }
    catch (err) {
        const error = clean(err instanceof Error ? err.message : String(err));
        return output(2, { error }, "PsiDE · " + error);
    }
}
