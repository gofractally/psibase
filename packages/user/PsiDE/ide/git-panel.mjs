// Local history and conflict resolution. Changes are staged in memory until
// the complete operation is accepted and committed to one IndexedDB transaction.
import { unifiedDiff } from "./git-diff.mjs";
import { checkoutGit, ancestors, branchName, createBranch, switchBranch, checkout, workingTreeId, } from "./git.mjs";
import { integrate } from "./git-integrate.mjs";
function $(id) {
    const el = document.getElementById(id);
    if (!el)
        throw Error("Missing Git control " + id);
    return el;
}
const short = (id) => id.slice(0, 9);
const make = (tag, text, cls) => {
    const n = document.createElement(tag);
    if (text != null)
        n.textContent = text;
    if (cls)
        n.className = cls;
    return n;
};
const bytes = new TextEncoder();
const plain = (data) => {
    if (!data)
        return null;
    if (data.length > 1024 * 1024 || data.includes(0))
        return undefined;
    try {
        return new TextDecoder("utf-8", { fatal: true, ignoreBOM: true }).decode(data);
    }
    catch {
        return undefined;
    }
};
function conflictChoice(conflict, index) {
    const box = make("section", null, "resolve-file");
    const heading = make("strong", conflict.path);
    const choices = make("div", null, "resolve-sides");
    const selected = make("div", null, "resolve-options");
    const base = plain(conflict.base);
    const sides = [
        ["Current branch", "ours"],
        ["Other branch", "theirs"],
    ];
    const texts = sides.map(([, key]) => plain(conflict[key]));
    const editable = texts.every((t) => t !== undefined) &&
        (conflict.base !== null ||
            !conflict.ours ||
            !conflict.theirs ||
            conflict.oursMode === conflict.theirsMode);
    const radios = [];
    const result = make("textarea");
    result.hidden = true;
    result.setAttribute("aria-label", "Result for " + conflict.path);
    result.spellcheck = false;
    result.value = texts[0] ?? texts[1] ?? "";
    function option(label, value) {
        const choice = make("label"), input = make("input");
        input.type = "radio";
        input.name = "choice-" + index;
        input.value = value;
        input.onchange = () => {
            result.hidden = value !== "edit";
            if (!result.hidden)
                result.focus();
        };
        radios.push(input);
        choice.append(input, document.createTextNode(label));
        selected.append(choice);
    }
    sides.forEach(([label, key], i) => {
        const blob = conflict[key], text = texts[i];
        const pane = make("div");
        pane.append(make("b", label + (blob ? " · " + conflict[key === "ours" ? "oursMode" : "theirsMode"] : "")), make("pre", blob == null
            ? "Deleted"
            : text === undefined
                ? "Binary or large file · " + blob.length + " bytes"
                : text || "(empty file)"));
        choices.append(pane);
        option(blob == null ? "Keep deletion" : "Use " + (i ? "other" : "current"), key);
    });
    if (editable)
        option("Edit result", "edit");
    box.append(heading, choices);
    if (base != null) {
        const original = make("details");
        original.append(make("summary", "Common base"), make("pre", base));
        box.append(original);
    }
    box.append(selected, result);
    return {
        box,
        read() {
            const chosen = radios.find((r) => r.checked)?.value;
            if (chosen !== "ours" && chosen !== "theirs" && chosen !== "edit") {
                box.scrollIntoView({ block: "nearest" });
                throw Error("Choose a result for " + conflict.path);
            }
            return [
                conflict.key,
                chosen === "edit"
                    ? bytes.encode(result.value)
                    : (conflict[chosen] ?? null),
            ];
        },
    };
}
function ask({ title, description, action, signal, name = false, options, conflicts = [], validate = () => true, }) {
    const dlg = $("git-operation"), form = $("git-op-form"), start = $("git-start");
    signal?.throwIfAborted();
    if (dlg.open)
        throw Error("Finish the open Git operation first.");
    $("git-op-title").textContent = title;
    $("git-op-description").textContent = description;
    $("git-op-start").hidden = !options;
    start.replaceChildren();
    for (const item of options || [])
        start.add(item);
    $("git-name").value = "";
    $("git-op-name").hidden = !name;
    $("git-op-error").textContent = "";
    $("git-op-ok").textContent = action;
    const choices = conflicts.map(conflictChoice);
    dlg.classList.toggle("has-conflicts", !!choices.length);
    $("git-conflicts").replaceChildren(...choices.map((x) => x.box));
    $("git-conflicts").hidden = !choices.length;
    return new Promise((resolve) => {
        let answer;
        const cancel = () => {
            answer = undefined;
            dlg.close();
        };
        $("git-op-cancel").onclick = cancel;
        signal?.addEventListener("abort", cancel, { once: true });
        form.onsubmit = (e) => {
            e.preventDefault();
            try {
                answer = choices.length
                    ? new Map(choices.map((x) => x.read()))
                    : validate($("git-name").value.trim(), start.value);
                dlg.close();
            }
            catch (e) {
                $("git-op-error").textContent = e instanceof Error ? e.message : String(e);
            }
        };
        dlg.addEventListener("close", () => {
            signal?.removeEventListener("abort", cancel);
            form.onsubmit = null;
            $("git-op-cancel").onclick = null;
            $("git-conflicts").replaceChildren();
            start.replaceChildren();
            resolve(answer);
        }, { once: true });
        dlg.showModal();
        dlg.scrollTop = 0;
        if (name)
            $("git-name").focus();
        else
            $("git-op-cancel").focus();
    });
}
const dirtyMessage = "Commit your changes first. Your working files have been kept.";
const refs = (repo) => [
    ...Array.from(repo.branches, ([label, oid]) => ({ label, oid })),
    ...Array.from(repo.tracking?.values() || [], (r) => ({
        label: r.repo + " / " + r.branch,
        oid: r.head,
        remote: true,
    })),
];
function nameRequest(repo, signal, { selected, external }) {
    const options = [];
    if (!external) {
        if (!repo)
            throw Error("Commit a project before creating a branch.");
        const seen = new Set();
        const add = (id, text) => {
            if (seen.has(id))
                return;
            options.push(new Option(text + " · " + short(id), id, false, id === selected));
            seen.add(id);
        };
        add(repo.head, repo.branch + " (current)");
        for (const r of refs(repo))
            add(r.oid, r.label);
        for (const h of repo.commits.values())
            add(h.oid, h.message.split("\n")[0].slice(0, 82));
    }
    return ask({
        title: "Create a branch",
        action: "Create branch",
        signal,
        name: true,
        description: external || "Switch to a new local branch. Publish it later from GitHub.",
        options: external ? null : options,
        validate: (name, oid) => {
            branchName(name);
            for (const key of repo?.branches.keys() || []) {
                if (key === name ||
                    key.startsWith(name + "/") ||
                    name.startsWith(key + "/"))
                    throw Error("A local branch already uses that name or prefix.");
            }
            return { name, oid };
        },
    });
}
export function attachBranches({ current, persist, status }) {
    let task;
    const ref = $("git-ref"), base = $("git-base");
    function distance(repo) {
        if (!repo || !base.value)
            return;
        const own = ancestors(repo), other = ancestors(repo, base.value);
        let common = 0;
        for (const id of own)
            if (other.has(id))
                common++;
        $("git-distance").textContent =
            repo.branch +
                " · " +
                (own.size - common) +
                " ahead · " +
                (other.size - common) +
                " behind" +
                (!common ? " · no shared revision" : "");
        $("git-merge").disabled = $("git-rebase").disabled = other.size === common;
    }
    function draw(repo) {
        $("git-changes").hidden =
            $("git-branches").hidden =
                $("git-log-label").hidden =
                    !repo;
        $("repository").classList.toggle("has-branches", !!repo);
        if (!repo)
            return;
        const last = base.selectedOptions[0]?.dataset.label;
        ref.replaceChildren();
        base.replaceChildren();
        for (const name of repo.branches.keys())
            ref.add(new Option(name, name, false, name === repo.branch));
        for (const { label, oid, remote } of refs(repo)) {
            if (!remote && label === repo.branch)
                continue;
            const item = new Option((remote ? "Remote · " : "") + label + " · " + short(oid), oid, false, label === last);
            item.dataset.label = label;
            base.add(item);
        }
        $("git-total").textContent = repo.history.length + " on " + repo.branch;
        $("git-integrate").hidden = !base.options.length;
        $("git-comparison").hidden = !base.options.length;
        distance(repo);
        base.onchange = () => distance(repo);
        $("branch-detail").textContent +=
            " · " +
                repo.branches.size +
                (repo.branches.size === 1 ? " branch" : " branches");
    }
    async function run(action) {
        if (task)
            return;
        const local = current();
        if (!local.repo)
            return;
        const controller = (task = new AbortController());
        $("git-here").inert = true;
        $("git-remote").disabled = true;
        try {
            const result = await action({ ...local, repo: local.repo }, controller.signal);
            if (!result)
                return;
            controller.signal.throwIfAborted();
            await persist(local, result.repo, result.files, controller.signal);
            status(result.summary);
        }
        catch (e) {
            if (!controller.signal.aborted)
                status(e instanceof Error ? e.message : String(e));
        }
        finally {
            $("git-here").inert = false;
            $("git-remote").disabled = false;
            task = undefined;
        }
    }
    $("repository").addEventListener("close", () => task?.abort());
    const clean = async (local) => {
        if ((await workingTreeId(local.repo, local.files)) !== local.repo.tree)
            throw Error(dirtyMessage);
    };
    const create = (selected) => run(async (local, signal) => {
        const { repo } = local;
        const result = await nameRequest(repo, signal, {
            selected: selected || repo.head,
        });
        if (!result)
            return;
        const { name, oid } = result;
        if (oid !== repo.head)
            await clean(local);
        const next = createBranch(repo, name, oid);
        return {
            repo: next,
            files: oid === repo.head ? local.files : await checkout(next),
            summary: "Created " +
                name +
                " at " +
                short(oid) +
                ". Your GitHub branches are unchanged.",
        };
    });
    $("git-new").onclick = () => create();
    $("git-publish").onclick = () => $("git-remote").click();
    ref.onchange = () => {
        const name = ref.value;
        ref.value = current().repo?.branch ?? "";
        run(async (local) => {
            await clean(local);
            const next = switchBranch(local.repo, name);
            return {
                repo: next,
                files: await checkout(next),
                summary: "Switched to " + name + " at " + short(next.head) + ".",
            };
        });
    };
    function combine(operation) {
        return run(async (local, signal) => {
            const { repo } = local;
            const target = base.value, label = base.selectedOptions[0]?.dataset.label;
            if (!target)
                throw Error("Select a branch first.");
            await clean(local);
            const opts = {
                operation,
                target,
                label,
                author: $("author").value,
                epoch: Math.floor(Date.now() / 1000),
                resolutions: new Map(),
            };
            const merge = operation === "merge";
            const title = merge
                ? "Merge " + label + " into " + repo.branch
                : "Rebase " + repo.branch + " onto " + label;
            for (;;) {
                signal.throwIfAborted();
                const result = await integrate(repo, opts);
                if ("conflicts" in result) {
                    const choices = await ask({
                        title: "Resolve " + operation + " conflicts",
                        description: title + "\n" + result.summary,
                        action: "Continue " + operation,
                        conflicts: result.conflicts,
                        signal,
                    });
                    if (!choices)
                        return;
                    for (const [key, content] of choices)
                        opts.resolutions.set(key, content);
                    continue;
                }
                if (result.repo.head === repo.head) {
                    status(result.summary);
                    return;
                }
                const accepted = await ask({
                    title,
                    description: result.summary +
                        "\n\n" +
                        short(repo.head) +
                        " → " +
                        short(result.repo.head) +
                        "\nGitHub will remain unchanged.",
                    action: merge ? "Merge" : "Rebase",
                    signal,
                });
                if (accepted)
                    return result;
                return;
            }
        });
    }
    $("git-merge").onclick = () => combine("merge");
    $("git-rebase").onclick = () => combine("rebase");
    async function diff(h, compare = false) {
        const local = current(), { repo, files } = local;
        if (!repo)
            return;
        const from = h ? h.parents[0] : repo.head;
        const to = h ? h.oid : compare ? base.value : null;
        const dlg = $("git-diff"), paths = $("git-path"), view = $("git-patch"), more = $("git-more");
        try {
            const left = from
                ? to
                    ? await checkoutGit(repo, from)
                    : { files: await checkout(repo), modes: new Map() }
                : { files: new Map(), modes: new Map() };
            const right = to
                ? await checkoutGit(repo, to)
                : { files, modes: new Map() };
            if (current().repo !== repo || !$("repository").open || dlg.open)
                return;
            paths.replaceChildren();
            for (const path of [
                ...new Set([...left.files.keys(), ...right.files.keys()]),
            ].sort()) {
                const a = left.files.get(path), b = right.files.get(path);
                if (a &&
                    b &&
                    a.length === b.length &&
                    a.every((v, i) => v === b[i]) &&
                    left.modes.get(path) === right.modes.get(path))
                    continue;
                paths.add(new Option((!a ? "Added" : !b ? "Deleted" : "Modified") + " · " + path, path));
            }
            $("git-diff-title").textContent = to
                ? "Revision changes"
                : "Working changes";
            $("git-diff-detail").textContent =
                (from ? short(from) : "Empty tree") +
                    " → " +
                    (to ? short(to) : "working files") +
                    " · " +
                    paths.length +
                    (paths.length === 1 ? " file changed" : " files changed");
            function render() {
                const path = paths.value, a = left.files.get(path), b = right.files.get(path);
                const start = plain(a), end = plain(b);
                const mode = to && left.modes.get(path) !== right.modes.get(path)
                    ? "Mode " +
                        (left.modes.get(path) || "—") +
                        " → " +
                        (right.modes.get(path) || "—") +
                        "\n"
                    : "";
                const changes = start === undefined || end === undefined
                    ? "Binary or large file · " +
                        (a?.length || 0) +
                        " → " +
                        (b?.length || 0) +
                        " bytes"
                    : unifiedDiff(start ?? undefined, end ?? undefined);
                const rows = (mode + changes).split("\n");
                let i = 0;
                view.replaceChildren();
                view.scrollTop = view.scrollLeft = 0;
                function chunk() {
                    const stop = Math.min(rows.length, i + 600);
                    while (i < stop) {
                        const row = rows[i++];
                        const cls = { "+": "plus", "-": "minus", "@": "hunk" }[row[0]] || "context";
                        view.append(make("span", row + "\n", cls));
                    }
                    more.hidden = i >= rows.length;
                }
                more.onclick = chunk;
                chunk();
            }
            $("git-path-label").hidden = view.hidden = !paths.length;
            more.hidden = true;
            paths.onchange = render;
            if (paths.length)
                render();
            dlg.addEventListener("close", () => {
                paths.onchange = more.onclick = null;
                paths.replaceChildren();
                view.replaceChildren();
            }, { once: true });
            dlg.showModal();
        }
        catch (e) {
            status(e instanceof Error ? e.message : String(e));
        }
    }
    $("git-changes").onclick = () => diff();
    $("git-compare").onclick = () => diff(null, true);
    return {
        draw,
        create,
        diff,
        nameRemote: (repo, description, signal) => nameRequest(repo, signal, { external: description }),
        confirmRestore: (oid) => ask({
            title: "Restore " + short(oid) + "?",
            description: "Replace the working files with this revision. Uncommitted edits will be lost. The current branch and its history stay in place.",
            action: "Restore files",
        }),
    };
}
