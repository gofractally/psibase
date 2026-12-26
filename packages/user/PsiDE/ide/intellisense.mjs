const typed = (path) => /\.(?:tsx?|mts)$/.test(path);
const decoder = new TextDecoder();
const encode = (value) => new TextEncoder().encode(value);
const normalize = (raw) => decoder.decode(raw).replace(/\r\n?/g, "\n");
function element(tag, label = "", cls = "") {
    const item = document.createElement(tag);
    item.textContent = label;
    item.className = cls;
    return item;
}
// Send one source snapshot, then patches while editing TypeScript. Keep the
// most recent schema for completion across UI edits, even when the preview
// is invalidated. A project switch discards the worker and its virtual files.
function bridge() {
    let worker, owner;
    let project, artifacts, id = 0;
    const pending = new Map();
    function stop(message) {
        for (const [id, respond] of pending)
            respond({ id, error: message });
        pending.clear();
        worker?.terminate();
        worker = undefined;
        project = undefined;
    }
    function use(files) {
        if (owner === files)
            return;
        owner = files;
        artifacts = undefined;
        stop("Project changed.");
    }
    function built(files, output) {
        use(files);
        artifacts = new Map([...output].filter(([key]) => key.startsWith("schema/") || /^server\/[^/]+\.schema\.json$/.test(key)));
        project = undefined;
    }
    async function request(files, query) {
        use(files);
        if (!worker) {
            worker = new Worker(new URL("./intellisense-worker.mjs", import.meta.url), { type: "module" });
            worker.onmessage = ({ data }) => {
                pending.get(data.id)?.(data);
                pending.delete(data.id);
            };
            worker.onerror = () => stop("Unable to start the local TypeScript worker.");
        }
        const payload = { id: ++id, query };
        let reset = !project || project.size !== files.size;
        if (!reset && project)
            for (const [path, bytes] of files) {
                if (project.get(path) === bytes)
                    continue;
                if (!typed(path) || !project.has(path)) {
                    reset = true;
                    break;
                }
                (payload.edits ??= []).push([path, normalize(bytes)]);
            }
        if (reset) {
            payload.project = new Map([...files].map(([path, bytes]) => [path, typed(path) && bytes.includes(13) ? encode(normalize(bytes)) : bytes]));
            payload.artifacts = artifacts;
            delete payload.edits;
        }
        const port = worker;
        const { result, error } = await new Promise(resolve => {
            pending.set(payload.id, resolve);
            port.postMessage(payload);
            project = new Map(files);
        });
        if (!result) {
            if (port === worker)
                project = undefined;
            throw Error(error || "TypeScript returned no result.");
        }
        return result;
    }
    return { use, built, request };
}
// Validate the entire rename before changing the working copy. Offsets use
// editor line endings, while the saved files keep their original newlines.
export function renameFiles(files, items) {
    const groups = new Map();
    for (const item of items) {
        const { path } = item;
        if (!typed(path) || !files.has(path) || /^(deps|sdk)\//.test(path))
            throw Error("This change includes a declaration outside the editable project.");
        if (!groups.has(path))
            groups.set(path, []);
        groups.get(path).push(item);
    }
    const updates = new Map();
    for (const [path, spans] of groups) {
        const bytes = files.get(path);
        const endings = decoder.decode(bytes).match(/\r\n?|\n/g) ?? [];
        let value = normalize(bytes), right = value.length, line = 0;
        for (const { offset, length, text } of spans.sort((a, b) => b.offset - a.offset)) {
            if (!Number.isSafeInteger(offset) || !Number.isSafeInteger(length) || offset < 0 ||
                length <= 0 || offset + length > right || !text || /[\r\n]/.test(text))
                throw Error("Overlapping or invalid rename locations. Check the selected symbol.");
            value = value.slice(0, offset) + text + value.slice(offset + length);
            right = offset;
        }
        const bom = bytes[0] === 239 && bytes[1] === 187 && bytes[2] === 191 ? "\uFEFF" : "";
        updates.set(path, encode(bom + value.replace(/\n/g, () => endings[line++] ?? "\n")));
    }
    return updates;
}
export function attachIntelliSense(editor) {
    const source = editor.source, container = source.parentElement;
    const panel = element("section", "", "ts-popover");
    panel.setAttribute("aria-label", "IntelliSense");
    panel.hidden = true;
    const markers = element("pre");
    markers.id = "ts-marks";
    markers.setAttribute("aria-hidden", "true");
    container.insertBefore(markers, source);
    // Keep the popup before the Vim mount so it also appears in Vim mode.
    container.prepend(panel);
    const bar = element("div");
    bar.id = "ts-tools";
    bar.hidden = true;
    bar.setAttribute("role", "group");
    bar.setAttribute("aria-label", "TypeScript tools");
    container.after(bar);
    const service = bridge();
    const focus = () => (editor.vim() || source).focus();
    const caret = () => editor.vim()?.cursor() ?? source.selectionStart;
    let timer = 0, hoverTimer = 0, editEpoch = 0, ticket = 0, hovering = -1;
    let currentMode = "";
    let choices = [], selected = 0;
    let issues = [];
    let statusError = "";
    function hide() {
        ++ticket;
        clearTimeout(hoverTimer);
        panel.hidden = true;
        panel.replaceChildren();
        currentMode = "";
        hovering = -1;
        choices = [];
        source.removeAttribute("aria-activedescendant");
    }
    function command(kind, name, hint) {
        const button = element("button", name);
        button.type = "button";
        button.id = "ts-" + kind;
        button.title = hint;
        button.addEventListener("click", () => {
            if (currentMode === kind && !panel.hidden) {
                hide();
                focus();
                return;
            }
            if (kind === "diagnostics")
                problems();
            else if (kind === "rename")
                rename();
            else
                void lookup(kind);
        });
        bar.append(button);
        return button;
    }
    const status = command("diagnostics", "TypeScript", "Show problems");
    status.setAttribute("aria-live", "polite");
    command("completions", "Complete", "Complete symbol · Ctrl + Space");
    command("hover", "Type", "Show type and documentation · Ctrl + I");
    command("definition", "Definition", "Go to definition · F12");
    command("references", "References", "Find references · Shift + F12");
    command("rename", "Rename", "Rename symbol · F2");
    const measure = document.createElement("canvas").getContext("2d");
    function layout() {
        const style = getComputedStyle(source);
        if (measure)
            measure.font = style.fontSize + " " + style.fontFamily;
        return {
            char: measure?.measureText("0").width || 8,
            height: parseFloat(style.lineHeight),
            x: source.offsetLeft - source.scrollLeft,
            y: parseFloat(style.paddingTop) - source.scrollTop,
        };
    }
    function pop(kind, at, dock = false) {
        currentMode = kind;
        panel.dataset.mode = kind;
        panel.hidden = false;
        let x = 12, y = container.clientHeight - 8, top = y;
        const rect = editor.vim()?.point(at);
        if (!dock && rect) {
            const box = container.getBoundingClientRect();
            x = rect.left - box.left;
            y = rect.bottom - box.top;
            top = rect.top - box.top;
        }
        else if (!dock) {
            const grid = layout(), before = source.value.slice(0, at);
            const row = before.slice(before.lastIndexOf("\n") + 1);
            const len = Array.from(row).reduce((n, c) => n + (c === "\t" ? 2 - n % 2 : 1), 0);
            x = grid.x + len * grid.char;
            top = grid.y + (before.split("\n").length - 1) * grid.height;
            y = top + grid.height;
        }
        panel.style.left = Math.max(6, Math.min(x, container.clientWidth - panel.offsetWidth - 6)) + "px";
        const max = container.clientHeight - panel.offsetHeight - 5;
        panel.style.top = Math.max(4, Math.min(max, y + 4 <= max ? y + 4 : top - panel.offsetHeight - 4)) + "px";
    }
    function notice(message, kind, at) {
        panel.replaceChildren(element("div", message, "ts-notice"));
        pop(kind, at);
    }
    function locate(item) {
        const { files } = editor.current();
        const bytes = files.get(item.path);
        if (!bytes || !typed(item.path)) {
            notice(item.detail || "This symbol is provided by the SDK.", "hover", caret());
            return;
        }
        hide();
        editor.reveal(item.path, item.offset);
        if (!editor.vim()) {
            const before = source.value.slice(0, item.offset);
            source.scrollTop = (before.split("\n").length - 1) * layout().height - source.clientHeight / 3;
            source.scrollLeft = (item.offset - before.lastIndexOf("\n") - 1) * layout().char - source.clientWidth / 3;
            source.setSelectionRange(item.offset, item.offset + item.length);
            source.focus();
        }
        else {
            editor.vim()?.reveal(item.offset);
            focus();
        }
    }
    function locations(title, kind, list, at) {
        panel.replaceChildren(element("strong", title));
        for (const item of list) {
            const b = element("button", "", "ts-location");
            b.append(element("code", item.path + " · " + item.line + ", " + item.column), element("span", kind === "diagnostics" ? item.text : item.detail || item.text));
            b.onclick = () => locate(item);
            panel.append(b);
        }
        pop(kind, at, kind === "diagnostics");
    }
    function problems() {
        hide();
        if (issues.length)
            locations("TypeScript problems", "diagnostics", issues, caret());
        else {
            panel.append(element("div", statusError || status.title, "ts-notice"));
            pop("diagnostics", 0, true);
        }
    }
    function draw() {
        const { path } = editor.current();
        const value = source.value;
        const ranges = issues.filter(i => i.path === path).map(i => ({
            from: i.offset, to: Math.min(value.length, i.offset + Math.max(1, i.length)),
        })).filter(r => r.from >= 0 && r.to > r.from).sort((a, b) => a.from - b.from);
        markers.replaceChildren();
        if (editor.vim()) {
            // A document change can originate inside a CodeMirror view update.
            const vim = editor.vim();
            queueMicrotask(() => { if (vim === editor.vim())
                vim?.problems(ranges); });
        }
        else if (ranges.length && value.length <= 200000) {
            let start = 0;
            for (const { from, to } of ranges) {
                if (to <= start)
                    continue;
                markers.append(value.slice(start, from > start ? from : start), element("span", value.slice(Math.max(start, from), to), "ts-issue"));
                start = to;
            }
            markers.append(value.slice(start) + "\n");
            scroll();
        }
    }
    function scroll() {
        markers.scrollTop = source.scrollTop;
        markers.scrollLeft = source.scrollLeft;
    }
    source.addEventListener("scroll", scroll);
    function refresh() {
        const { files, path } = editor.current();
        const epoch = ++editEpoch;
        clearTimeout(timer);
        hide();
        service.use(files);
        issues = [];
        statusError = "";
        draw();
        bar.hidden = !path || !typed(path) || source.readOnly;
        if (!path || bar.hidden)
            return;
        status.dataset.state = "busy";
        status.textContent = "TS · Checking";
        status.title = "Checking TypeScript in this browser…";
        timer = window.setTimeout(async () => {
            try {
                const result = await service.request(files, { kind: "diagnostics", path, offset: 0 });
                if (epoch !== editEpoch)
                    return;
                issues = result.items;
                if (!result.ok && !issues.length)
                    throw Error(result.message);
                status.dataset.state = issues.length ? "error" : "ok";
                status.textContent = issues.length ? "TS · " + issues.length + (issues.length === 1 ? " issue" : " issues") : "TS ✓";
                status.title = issues.length ? "Show TypeScript problems in this file" : "No TypeScript problems in this file.";
                draw();
            }
            catch (error) {
                if (epoch !== editEpoch)
                    return;
                status.dataset.state = "error";
                status.textContent = "TS · Details";
                status.title = statusError = error instanceof Error ? error.message : String(error);
            }
        }, 380);
    }
    function choose(index) {
        if (choices[selected])
            choices[selected].setAttribute("aria-selected", "false");
        selected = (index + choices.length) % choices.length;
        const b = choices[selected];
        b.setAttribute("aria-selected", "true");
        source.setAttribute("aria-activedescendant", b.id);
        b.scrollIntoView({ block: "nearest" });
    }
    function complete(items, at) {
        const list = element("div");
        list.setAttribute("role", "listbox");
        list.setAttribute("aria-label", "Suggestions");
        choices = items.slice(0, 100).map((item, index) => {
            const b = element("button", "", "ts-suggestion");
            b.setAttribute("role", "option");
            b.type = "button";
            b.id = "ts-choice-" + index;
            b.append(element("code", item.text), element("small", item.kind || ""));
            if (item.detail)
                b.title = item.detail;
            b.onmousedown = e => e.preventDefault();
            b.onclick = () => {
                const end = item.offset + item.length;
                if (!(item.offset >= 0 && item.offset <= at && end >= at && end <= source.value.length))
                    return;
                hide();
                const insert = item.insertText ?? item.text;
                const vim = editor.vim();
                if (vim)
                    vim.insert(item.offset, end, insert);
                else {
                    source.setRangeText(insert, item.offset, end, "end");
                    source.dispatchEvent(new Event("input", { bubbles: true }));
                }
                focus();
            };
            list.append(b);
            return b;
        });
        panel.replaceChildren(list);
        pop("completions", at);
        panel.scrollTop = 0;
        choose(0);
    }
    function rename() {
        const at = caret();
        const form = element("form");
        const name = element("input");
        name.placeholder = "New symbol name";
        name.setAttribute("aria-label", name.placeholder);
        name.spellcheck = false;
        name.autocomplete = "off";
        name.autocapitalize = "off";
        const check = element("button", "Review");
        check.type = "submit";
        form.append(name, check);
        form.onsubmit = event => {
            event.preventDefault();
            const value = name.value.trim();
            if (value)
                void lookup("rename", at, value);
        };
        hide();
        panel.append(element("strong", "Rename symbol"), form);
        pop("rename", at);
        name.focus();
    }
    function review(items, at, fresh) {
        const changes = renameFiles(editor.current().files, items);
        const title = items.length + (items.length === 1 ? " replacement" : " replacements");
        const apply = element("button", "Apply", "primary");
        const cancel = element("button", "Cancel");
        const actions = element("div", "", "ts-confirm");
        actions.append(cancel, apply);
        cancel.onclick = () => { hide(); focus(); };
        apply.onclick = () => {
            if (!fresh()) {
                hide();
                return;
            }
            hide();
            editor.replace(changes, at);
        };
        panel.replaceChildren(element("strong", title));
        for (const path of changes.keys())
            panel.append(element("div", path, "ts-notice"));
        panel.append(actions);
        pop("rename", at);
        cancel.focus();
    }
    async function lookup(kind, at = caret(), newName, passive = false) {
        const { files, path, revision } = editor.current();
        if (!path || source.readOnly || !typed(path))
            return;
        hide();
        const seq = ticket;
        const fresh = () => seq === ticket && editor.current().revision === revision && editor.current().path === path;
        if (passive && kind === "hover")
            hovering = at;
        if (!passive && kind !== "rename")
            focus();
        try {
            const { ok, message, items } = await service.request(files, { kind, path, offset: at, newName });
            if (!fresh() || kind === "completions" && caret() !== at)
                return;
            if (!ok || !items.length) {
                if (!passive)
                    notice(message || "No matches at this position.", kind, at);
                return;
            }
            if (kind === "completions")
                complete(items, at);
            else if (kind === "rename")
                review(items, at, fresh);
            else if (kind === "definition" && items.length === 1)
                locate(items[0]);
            else if (kind === "hover") {
                for (const item of items) {
                    panel.append(element("code", item.text));
                    if (item.detail)
                        panel.append(element("div", item.detail, "ts-notice"));
                }
                pop(kind, at);
            }
            else
                locations(kind === "definition" ? "Definitions" : "References", kind, items, at);
        }
        catch (error) {
            if (fresh() && !passive)
                notice(error instanceof Error ? error.message : String(error), kind, at);
        }
    }
    container.addEventListener("keydown", e => {
        if (bar.hidden || e.isComposing)
            return;
        if (e.key === "Escape" && !panel.hidden) {
            e.preventDefault();
            e.stopPropagation();
            hide();
            focus();
            return;
        }
        if (panel.contains(e.target))
            return;
        let handled = true;
        if (choices.length && (e.key === "ArrowDown" || e.key === "ArrowUp"))
            choose(selected + (e.key === "ArrowDown" ? 1 : -1));
        else if (choices.length && (e.key === "Enter" || e.key === "Tab"))
            choices[selected].click();
        else if (e.ctrlKey && e.code === "Space")
            void lookup("completions");
        else if (e.ctrlKey && e.key.toLowerCase() === "i")
            void lookup("hover");
        else if (e.key === "F12")
            void lookup(e.shiftKey ? "references" : "definition");
        else if (e.key === "F2")
            rename();
        else {
            handled = false;
            if (!["Alt", "Control", "Meta", "Shift"].includes(e.key) &&
                (e.key.length > 1 && e.key !== "Backspace" || e.ctrlKey || e.metaKey))
                hide();
        }
        if (handled) {
            e.preventDefault();
            e.stopPropagation();
        }
    }, true);
    function offset(e) {
        const vim = editor.vim();
        if (vim)
            return vim.offset(e.clientX, e.clientY);
        const grid = layout(), rect = container.getBoundingClientRect();
        const x = e.clientX - rect.left - grid.x;
        const y = Math.floor((e.clientY - rect.top - grid.y) / grid.height);
        if (x < 0 || y < 0)
            return null;
        const lines = source.value.split("\n", y + 1);
        if (lines.length <= y)
            return null;
        const start = lines.slice(0, y).reduce((n, line) => n + line.length + 1, 0);
        let cell = 0, p = start;
        for (const c of lines[y]) {
            cell += c === "\t" ? 2 - cell % 2 : 1;
            if (x < cell * grid.char)
                return p;
            p += c.length;
        }
        return null;
    }
    function dismissHover() {
        clearTimeout(hoverTimer);
        if (hovering >= 0)
            hide();
    }
    container.addEventListener("mousemove", e => {
        if (bar.hidden || e.buttons || panel.contains(e.target) ||
            (currentMode && currentMode !== "hover"))
            return;
        dismissHover();
        hoverTimer = window.setTimeout(() => {
            const at = offset(e);
            if (at == null)
                return;
            const issue = issues.find(i => i.path === editor.current().path && at >= i.offset && at < i.offset + i.length);
            if (issue) {
                hide();
                hovering = at;
                notice(issue.text, "hover", at);
            }
            else if (/[\w$]/.test(source.value.charAt(at)))
                void lookup("hover", at, undefined, true);
        }, 440);
    });
    container.addEventListener("mouseleave", dismissHover);
    document.addEventListener("pointerdown", e => {
        if (!panel.contains(e.target) && !bar.contains(e.target))
            hide();
    }, true);
    container.addEventListener("scroll", e => {
        if (!panel.hidden && (e.target === source || e.target.classList.contains("cm-scroller")))
            hide();
    }, true);
    function changed() {
        const suggest = choices.length > 0;
        refresh();
        const epoch = editEpoch;
        // Wait for CodeMirror to finish applying the edit.
        queueMicrotask(() => {
            if (epoch !== editEpoch || bar.hidden)
                return;
            const at = caret();
            const ch = source.value.charAt(at - 1);
            if (ch === "." || suggest && /[\w$]/.test(ch))
                void lookup("completions", at, undefined, true);
        });
    }
    function built(output) {
        service.built(editor.current().files, output);
        refresh();
    }
    return { refresh, changed, built };
}
