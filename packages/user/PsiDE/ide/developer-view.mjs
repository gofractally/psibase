import { releaseMethods, releaseTypes } from "./developer-reader.mjs";
import { appAccount, displayFile, inspectRelease } from "./developer.mjs";
import { byteCount, safePath } from "./files.mjs";
import { commit } from "./git.mjs";
import { releaseRepository } from "./release-git.mjs";
const encode = new TextEncoder();
const utf8 = new TextDecoder("utf-8", { fatal: true });
const sections = ["docs", "methods", "types", "paths", "schemas", "metadata"];
const knownSection = (key) => sections.some(section => section === key);
function read(files, path) {
    const data = JSON.parse(utf8.decode(files.get(path)));
    if (!data || typeof data !== "object" || Array.isArray(data))
        throw Error("Invalid " + path);
    return Object.fromEntries(Object.entries(data));
}
function message(error) {
    return error instanceof Error ? error.message : String(error);
}
export function forkIssue(release) {
    const { source, project, account } = release;
    if (!source.size)
        return "No source snapshot was published for this release.";
    if (!project || !source.has("pside.json"))
        return "You can inspect these files. A local fork requires a PsiDE project manifest.";
    try {
        if (source.size > 4096 || byteCount(source) > 64 * 1024 * 1024)
            return "This snapshot exceeds the local project limit.";
        for (const path of source.keys()) {
            safePath(path);
            if (/\.(key|pem|p12|pfx)$/i.test(path))
                return "This snapshot contains a key file.";
        }
        const app = read(source, source.has("psibase.json") ? "psibase.json" : "release/psibase.json");
        if (app.account !== account)
            return "The snapshot targets another app account.";
        if (project.components && !Array.isArray(project.components))
            return "This project uses an unsupported component manifest.";
        if (project.selfHost && (project.selfHost.format !== 1 ||
            !["git", "github", "pside", "appstore"].includes(project.selfHost.app)))
            return "This project requires a different version of PsiDE.";
    }
    catch {
        return "This source is available for inspection but has an unsupported project layout.";
    }
    return "";
}
// Only rewrite known first-party identity checks in the corresponding recipe.
// In particular, @git and @github are *dependencies* of a forked PsiDE. Never
// rewrite those calls, SDK names, Git URLs, or any fixed companion allowlist.
function targetUI(files, role, previous, next) {
    const patch = (name, edits) => {
        const path = "ui/" + name;
        if (!files.has(path))
            return;
        const text = utf8.decode(files.get(path));
        const result = edits.reduce((data, [before, after]) => data.replaceAll(before, after), text);
        if (result !== text)
            files.set(path, encode.encode(result));
    };
    const host = [
        'hostname.startsWith("' + previous + '.")',
        'hostname.startsWith("' + next + '.")',
    ];
    const cut = (field) => [
        field + ".slice(" + (previous.length + 1) + ")",
        field + ".slice(" + (next.length + 1) + ")",
    ];
    const service = (prefix) => [prefix + '"' + previous + '"', prefix + '"' + next + '"'];
    if (role === "git") {
        for (const file of ["app.js", "app.ts", "install.mjs", "install.ts", "install.mts"])
            patch(file, [host, cut("home.hostname")]);
    }
    else if (role === "github") {
        for (const file of ["app.js", "app.ts", "catalog.js", "catalog.ts"])
            patch(file, [service("state.service !== "), service("state.service === ")]);
        for (const file of ["clone.js", "clone.ts"])
            patch(file, [["Local copy · " + previous + "/", "Local copy · " + next + "/"]]);
    }
    else if (role === "pside") {
        patch("ai-panel.mjs", [host, cut("location.host")]);
        patch("ai-capture.mjs", [
            host,
            ['location.origin.replace("https://' + previous + '.",', 'location.origin.replace("https://' + next + '.",'],
        ]);
        patch("offline-panel.mjs", [
            host,
            ["home.hostname.replace(/^" + previous + "\\./", "home.hostname.replace(/^" + next + "\\./"],
        ]);
        patch("store-read.mjs", [service("here === host(")]);
        // Git scopes a new repository under the caller's account. Rebind the
        // local receipt check, keeping @psibase/git and remote URLs untouched.
        for (const file of ["git-app.mjs", "git-app.mts"])
            patch(file, [
                service("service !== "),
                ['result?.name !== "' + previous + '/" + name', 'result?.name !== "' + next + '/" + name'],
                ["Leave out the " + previous + "/ prefix.", "Leave out the " + next + "/ prefix."],
            ]);
        patch("index.html", [
            ['<label>' + previous + '/<input id="git-create-name"', '<label>' + next + '/<input id="git-create-name"'],
        ]);
        patch("github-vault.mjs", [host, cut("origin.hostname"), service("state?.service === "), service("[page.location.origin, ")]);
    }
}
// The first commit is the untouched release. The fork changes only declared
// app accounts, never an upstream URL, SDK recipe or arbitrary source text.
export async function forkRelease(release, next) {
    const issue = forkIssue(release);
    if (issue)
        throw Error(issue);
    const { account, cid, source, manifest } = release;
    if (release.project?.selfHost?.app === "appstore")
        throw Error("Network publishing is tied to @appstore. Open the source in PsiDE to edit and test locally.");
    if (!appAccount(next) || next === account)
        throw Error("Choose a different account starting with a lowercase letter. Use up to 24 letters, numbers or hyphens.");
    const initial = manifest?.snapshot
        ? await releaseRepository(source, manifest)
        : await commit(source, null, "Import @" + account + " from the App Store\n\nRelease " + cid, "PsiDE Import");
    const files = new Map(source);
    const path = files.has("psibase.json") ? "psibase.json" : "release/psibase.json";
    const write = (path, value) => files.set(path, encode.encode(JSON.stringify(value, null, 2) + "\n"));
    const app = read(files, path);
    app.account = next;
    write(path, app);
    const project = read(files, "pside.json");
    let changed = false;
    for (const part of Array.isArray(project.components) ? project.components : []) {
        if (part?.account === account) {
            part.account = next;
            changed = true;
        }
    }
    if (changed)
        write("pside.json", project);
    targetUI(files, release.project?.selfHost?.app, account, next);
    const gitRepo = await commit(files, initial, "Fork @" + account + " as @" + next + "\n\nRelease " + cid);
    return { files, gitRepo };
}
function $(id, ctor = HTMLElement) {
    const el = document.getElementById(id);
    if (!(el instanceof ctor))
        throw Error("Missing explorer control " + id);
    return el;
}
function node(tag, value) {
    const el = document.createElement(tag);
    el.textContent = value;
    return el;
}
export function attachDeveloper({ network, open, readRelease = inspectRelease }) {
    const dialog = $("developer", HTMLDialogElement), importer = $("dev-import", HTMLDialogElement);
    const status = $("dev-status"), content = $("dev-content");
    const account = $("dev-account", HTMLInputElement), history = $("dev-history", HTMLSelectElement);
    let release, sequence = 0, busy = false;
    let markdown;
    const list = $("dev-list"), search = $("dev-search", HTMLInputElement);
    const path = $("dev-path"), body = $("dev-text"), original = $("dev-original");
    const labels = { docs: "guides", methods: "methods or types", types: "types or fields",
        paths: "source files", schemas: "schema files", metadata: "release files" };
    function renderMethod(item, current) {
        const title = node("h3", item.name);
        const tag = node("small", [item.section, item.scope].filter(Boolean).join("  ·  "));
        const sig = node("pre", item.signature);
        sig.className = "dev-signature";
        body.append(tag, title);
        if (item.description)
            markdown(body, item.description);
        body.append(sig);
        for (const [label, content] of [["Who can call", item.auth], ["Notifications", item.emits]]) {
            if (content) {
                body.append(node("h4", label));
                markdown(body, content);
            }
        }
        if (item.example)
            body.append(node("h4", "Example"), node("pre", item.example));
        if (!("parameters" in item))
            return;
        const fields = node("dl", "");
        fields.className = "dev-fields";
        function field(name, type, note) {
            const key = node("dt", name);
            const value = node("dd", "");
            value.append(node("code", type));
            if (note)
                markdown(value, note);
            fields.append(key, value);
        }
        body.append(node("h4", "Parameters"));
        if (!item.parameters.length)
            body.append(node("p", "No parameters."));
        else {
            for (const p of item.parameters)
                field(p.name, p.type, p.description);
            body.append(fields);
        }
        if (!item.section.endsWith("Events") && item.section !== "UI events") {
            body.append(node("h4", "Returns"));
            const result = item.result;
            body.append(!result || result === "()" || result === "void"
                ? node("p", "No return value.") : node("code", result));
            if (item.returns)
                markdown(body, item.returns);
        }
        const names = new Set(item.signature.match(/[a-zA-Z_]\w*/g));
        const kind = item.section === "Queries" ? "GraphQL types" :
            ["Client", "Live queries"].includes(item.section) ? "Client types" : "Types";
        const related = current.types.filter(row => row.section === kind && names.has(row.name) &&
            (kind !== "Types" || row.scope === item.scope)).slice(0, 12);
        if (related.length) {
            body.append(node("h4", "Referenced types"));
            for (const row of related) {
                const ref = node("button", row.name);
                ref.onclick = () => section("types", row);
                body.append(ref);
            }
        }
    }
    function section(name, selected) {
        if (!release)
            return;
        const current = release;
        for (const button of $("dev-views").querySelectorAll("button")) {
            const key = button.dataset.view;
            button.setAttribute("aria-pressed", String(key === name));
            if (knownSection(key))
                button.disabled = !current[key].length;
        }
        $("dev-browser").hidden = name === "git";
        $("dev-git").hidden = name !== "git";
        if (name === "git")
            return;
        const rows = current[name];
        const docs = name === "docs";
        const entry = selected ?? (name === "paths" ? "source/" + current.project?.entry : null);
        search.value = "";
        search.placeholder = "Find " + labels[name];
        search.setAttribute("aria-label", search.placeholder);
        const index = rows.map(item => {
            let label, detail = "", group = "", match;
            if (typeof item !== "string") {
                label = item.name;
                if (item.scope?.startsWith(current.account + "+"))
                    detail = "@" + item.scope;
                group = item.section;
                match = [item.name, item.section, item.scope, item.signature, item.description, "returns" in item ? item.returns : "", item.auth, item.emits, item.example,
                    ...("parameters" in item ? item.parameters.map(p => p.description) : [])].join(" ");
            }
            else {
                const short = item.replace(/^source\//, "");
                const slash = short.lastIndexOf("/");
                label = short.slice(slash + 1);
                detail = short.slice(0, Math.max(0, slash));
                match = short;
                if (docs && item.endsWith(".md")) {
                    const part = current.files.get(item)?.subarray(0, 32768);
                    const doc = part ? new TextDecoder().decode(part) : "";
                    const heading = doc.match(/^# +(.{1,96})$/m)?.[1];
                    if (heading) {
                        label = heading;
                        detail = short;
                    }
                    match += " " + doc;
                }
            }
            return { item, label, detail, group, match: match.toLowerCase() };
        });
        function select(row, button) {
            const item = row.item;
            list.querySelector('[aria-pressed="true"]')?.setAttribute("aria-pressed", "false");
            button.setAttribute("aria-pressed", "true");
            body.replaceChildren();
            original.hidden = true;
            body.className = "";
            path.textContent = typeof item !== "string" ? row.group + " / " + row.label : item;
            list.querySelector(".dev-toc")?.remove();
            if (typeof item !== "string") {
                body.className = "dev-prose dev-reference";
                renderMethod(item, current);
                original.hidden = false;
                original.textContent = "View schema";
                original.onclick = () => section("schemas", item.origin);
            }
            else {
                const value = displayFile(current.files.get(item), item);
                if (docs && /(?:\.mdx?|\/README)$/i.test(item)) {
                    body.className = "dev-prose";
                    markdown(body, value);
                    if (value.length > 32768)
                        body.append(node("p", "For the rest of this guide, open the original file."));
                    if (current.paths.includes(item)) {
                        original.hidden = false;
                        original.textContent = "View source";
                        original.onclick = () => section("paths", item);
                    }
                    const headings = body.querySelectorAll("h4,h5");
                    if (headings.length) {
                        const toc = node("div", "");
                        toc.className = "dev-toc";
                        for (const heading of headings) {
                            const link = node("button", heading.textContent);
                            link.onclick = () => {
                                body.scrollTop += heading.getBoundingClientRect().top - body.getBoundingClientRect().top - 16;
                                body.focus({ preventScroll: true });
                            };
                            toc.append(link);
                        }
                        button.after(toc);
                    }
                }
                else
                    body.textContent = value;
            }
            body.scrollTop = body.scrollLeft = 0;
        }
        function filter() {
            const terms = search.value.trim().toLowerCase().split(/\s+/);
            list.replaceChildren();
            list.scrollTop = 0;
            let first, preferred, group = "";
            let rendered = 0;
            for (const row of index) {
                if (!terms.every(term => row.match.includes(term)))
                    continue;
                if (++rendered > 500 && row.item !== entry)
                    continue;
                if (row.group !== group) {
                    group = row.group;
                    list.append(node("strong", group));
                }
                const button = node("button", row.label);
                if (row.detail)
                    button.append(node("small", row.detail));
                button.onclick = () => select(row, button);
                list.append(button);
                first ??= button;
                if (row.item === entry)
                    preferred = button;
            }
            if (!first) {
                list.append(node("p", "No matches"));
                path.textContent = "Search";
                original.hidden = true;
                body.className = "dev-prose";
                body.replaceChildren(node("p", "No matches in this section. Try a shorter search."));
                return;
            }
            if (rendered > 500)
                list.append(node("p", "Filter to see more matches."));
            const current = preferred || first;
            current.click();
            list.scrollTop = Math.max(0, current.getBoundingClientRect().top - list.getBoundingClientRect().top - 38);
        }
        search.oninput = filter;
        filter();
    }
    const show = (data) => {
        const current = release = { ...data, methods: releaseMethods(data), types: releaseTypes(data) };
        const issue = forkIssue(data);
        status.textContent = issue || "@" + data.account + " · " + data.source.size + (data.source.size === 1 ? " source file · " : " source files · ") +
            data.schemas.length + (data.schemas.length === 1 ? " schema" : " schemas") + " · Rebuild with Verify to check the release.";
        $("dev-fork", HTMLButtonElement).disabled = !!issue;
        $("dev-cid").textContent = data.cid;
        history.replaceChildren(...data.versions.map(({ version, label, origin }) => new Option(label + " · " + origin + " · " + version.slice(0, 14), version)));
        history.hidden = false;
        history.value = data.cid;
        const git = $("dev-git"), repo = data.repository;
        git.replaceChildren(node("h3", "Git information"));
        for (const [label, value] of [
            ["Repository", repo.url], ["Project folder", repo.path],
            ["Publisher’s commit", repo.commit], ["Release snapshot", repo.head],
        ]) {
            if (value)
                git.append(node("strong", label), node("code", value));
        }
        if (!repo.commit && !repo.head)
            git.append(node("p", "This release has no Git commit ID."));
        git.append(node("p", "Repository details come from the publisher. A local fork starts from the released files. It does not download earlier commits or connect to a remote."));
        content.hidden = false;
        section(sections.find(key => current[key].length) || "git");
    };
    const load = async (name, version) => {
        const id = ++sequence;
        release = undefined;
        content.hidden = true;
        history.hidden = true;
        account.value = name;
        status.textContent = "Checking the release folder…";
        try {
            const chain = network();
            if (!chain)
                throw Error("Open PsiDE on your network to browse the App Store.");
            markdown ??= (await import("./doc-markdown.mjs")).markdown;
            const result = await readRelease(chain, name, version, (line) => {
                if (sequence === id)
                    status.textContent = line;
            });
            if (dialog.open && id === sequence)
                show(result);
        }
        catch (error) {
            if (id === sequence)
                status.textContent = (version
                    ? "This revision may no longer be available. Press Explore for the current release. " : "") + message(error);
        }
    };
    $("dev-form").onsubmit = (event) => { event.preventDefault(); load(account.value); };
    history.onchange = () => { if (release)
        load(release.account, history.value); };
    $("dev-views").onclick = (event) => {
        const name = event.target instanceof HTMLElement ? event.target.dataset.view : undefined;
        if (release && (knownSection(name) || name === "git"))
            section(name);
    };
    $("dev-close").onclick = () => dialog.close();
    dialog.onclose = () => { ++sequence; };
    $("explore").onclick = () => dialog.showModal();
    $("dev-verify").onclick = () => {
        if (!release)
            return;
        const cid = release.cid;
        dialog.close();
        $("verify").click();
        $("verify-mode", HTMLSelectElement).value = "network";
        $("verify-mode", HTMLSelectElement).dispatchEvent(new Event("change"));
        $("verify-network", HTMLInputElement).value = network() ?? "";
        $("verify-account", HTMLInputElement).value = cid;
    };
    $("dev-fork", HTMLButtonElement).onclick = () => {
        if (!release)
            return;
        $("fork-error").textContent = "";
        $("fork-account", HTMLInputElement).value = "";
        $("fork-source").textContent = "Create a separate project from @" + release.account + " · " + release.cid;
        importer.showModal();
    };
    importer.oncancel = (event) => { if (busy)
        event.preventDefault(); };
    $("fork-cancel", HTMLButtonElement).onclick = () => importer.close();
    $("fork-form").onsubmit = async (event) => {
        event.preventDefault();
        if (busy || !release)
            return;
        busy = true;
        const next = $("fork-account", HTMLInputElement).value.trim();
        $("fork-create", HTMLButtonElement).disabled = $("fork-cancel", HTMLButtonElement).disabled = $("fork-account", HTMLInputElement).disabled = true;
        try {
            const { files, gitRepo } = await forkRelease(release, next);
            await open(next, files, { gitRepo });
            importer.close();
            dialog.close();
        }
        catch (error) {
            $("fork-error").textContent = message(error);
        }
        finally {
            busy = false;
            $("fork-create", HTMLButtonElement).disabled = $("fork-cancel", HTMLButtonElement).disabled = $("fork-account", HTMLInputElement).disabled = false;
        }
    };
    const launch = () => {
        const query = new URLSearchParams(location.search);
        if (!query.has("explore") || importer.open)
            return;
        if (!dialog.open)
            dialog.showModal();
        load(query.get("explore") ?? "", query.get("revision") ?? undefined);
    };
    if (!network())
        $("explore").hidden = true;
    window.addEventListener("popstate", launch);
    launch();
}
