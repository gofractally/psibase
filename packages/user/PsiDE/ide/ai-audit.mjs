// Independent, read-only draft review. This module never imports project
// code or sends source to a provider. Findings contain locations and fixed
// diagnostics only. The same checks run in a browser worker and the CLI.
import { sensitiveInput } from "./ai-checkout.mjs";
const standards = {
    size: {
        title: "Keep Wasm small",
        why: "Larger Wasm modules cost more to store, load and compile on each node or client.",
    },
    throughput: {
        title: "Minimize service work",
        why: "Chain services run on a single thread. Extra work per action reduces network throughput for everyone.",
    },
    json: {
        title: "Keep JSON at the UI boundary",
        why: "JSON libraries increase Wasm size and repeated parsing consumes CPU on every call.",
    },
    types: {
        title: "Publish typed interfaces",
        why: "Type checking catches mismatches early and gives other apps a precise contract to integrate against.",
    },
    queries: {
        title: "Select only the fields you need",
        why: "Reading and encoding fewer fields reduces response time so each server can serve more users.",
    },
    bounds: {
        title: "Declare realistic PSSZ size limits",
        why: "Bounds on strings and lists can shrink offsets at compile time without a runtime compression pass.",
    },
};
export const codingStandards = Object.values(standards);
const rationale = codingStandards.map(s => s.title + ". " + s.why).join(" ");
// Only the human-facing UI or CLI may set this flag. Project files and
// assistant output cannot confirm that production data exists.
export function auditGuidance(migrate = false) {
    return "Write TypeScript for application code and tests (.ts, .tsx or .mts). Do not create JavaScript source. Leave compiler output alone. Prefer typed, evolvable PSSZ records and selectable PQL fields. Only use PJSON for genuinely self-describing data when a type-safe schema is impractical. Explain why. Keep known fields typed. JSON is acceptable in UI-only code. Never pass JSON to a client plugin or chain service, or use it inside either. Fix side auditor violations before finishing. " +
        rationale + " " + (migrate === true
        ? "The user confirmed deployed records need migration. Convert only those records with a temporary reader outside plugins and services. Verify the conversion, then remove the reader. Never dual-write JSON."
        : "Deployment is unconfirmed. Use the new format directly. Do not add legacy readers, fallback formats or migration code.");
}
const advice = {
    "pjson-review": "Prefer a typed, evolvable schema. Use PJSON only for self-describing data that cannot practically be typed. Explain which fields are dynamic and keep known fields typed.",
    "typescript-required": "Use TypeScript for authored source.",
    "json-pssz": "This call packs JSON into a binary argument. Pass typed fields directly to PSSZ.",
    "json-storage": "This write stores JSON. Save structured fields or a typed binary record.",
    "json-storage-read": "This read parses stored JSON. Read typed records and update the writer.",
    "json-result": "Return typed records or lists from queries and plugins. Select the fields you need.",
    "json-plugin": "Keep JSON out of client plugins. Convert it in the UI or external adapter and pass typed fields.",
    "json-service": "Keep JSON out of chain services. Use typed PSSZ actions, records and query results.",
};
const priority = { critical: 0, error: 1, warning: 2 };
const reasons = {
    "typescript-required": standards.types.why,
    "pjson-review": "When the fields are known, a typed schema lets the compiler check callers and documents the contract for other apps.",
    "json-pssz": "A JSON string hides field types from PSSZ. " + standards.bounds.why,
    "json-storage": "Text records repeat field names and require parsing before callers can use individual fields.",
    "json-storage-read": "Parsing a text record on every read adds work even when the caller needs just one field.",
    "json-result": standards.queries.why,
    "json-plugin": standards.json.why,
    "json-service": standards.throughput.why,
};
function describe(hit, migrate) {
    const { rule, layer, path, line } = hit;
    const severity = rule === "pjson-review" ? "warning" : layer === "service" ? "critical" :
        layer === "plugin" || ["json-pssz", "json-result"].includes(rule) ? "error" : "warning";
    let message = advice[rule];
    if (rule.startsWith("json-storage")) {
        message += migrate === true
            ? " Migrate confirmed deployed records with a temporary reader outside plugins and services. Verify the conversion, then remove the reader."
            : " Use the new format directly. Do not add a legacy reader.";
    }
    return { rule, layer, severity, path, line, message, why: reasons[rule] };
}
// Use the stricter layer across both manifests. Component dependencies name
// accounts (often shared by several roles), unit dependencies name crates.
export function layerResolver(base, tree) {
    const names = ["other", "ui", "plugin", "service"];
    const files = new Map(), roots = new Map();
    const pathOK = (p) => typeof p === "string" && p.length <= 256 && /^[\w.-]+(?:\/[\w.-]+)*$/.test(p) &&
        !p.split("/").some(part => part === "." || part === "..");
    const record = (map, path, rank) => {
        if (rank && pathOK(path))
            map.set(path, Math.max(rank, map.get(path) || 0));
    };
    const rankOf = (role) => typeof role !== "string" ? 0 : ["service", "query", "index", "verify", "validate", "types"].includes(role) ? 3 :
        ["plugin", "api", "client-plugin"].includes(role) ? 2 : role === "ui" ? 1 : 0;
    const entry = (value) => !!value && typeof value === "object" && !Array.isArray(value);
    const list = (v) => Array.isArray(v) ? v.slice(0, 128) : [];
    for (const project of base === tree ? [base] : [base, tree]) {
        const bytes = project?.get("pside.json");
        if (!bytes || bytes.byteLength > 128 * 1024)
            continue;
        let m;
        try {
            m = JSON.parse(new TextDecoder("utf-8", { fatal: true }).decode(bytes));
        }
        catch {
            continue;
        }
        if (!entry(m))
            continue;
        record(files, m.entry, 1);
        for (const c of list(m.components))
            if (entry(c))
                record(files, c.source, rankOf(c.role));
        const units = list(m.units).filter(entry), byName = new Map(), seen = new Map();
        for (const u of units)
            if (typeof u?.name === "string")
                byName.set(u.name, u);
        function mark(u, rank) {
            if (!u || rank <= (seen.get(u) || 0))
                return;
            seen.set(u, rank);
            record(roots, u.root, rank);
            for (const dep of list(u.dependencies))
                if (typeof dep === "string")
                    mark(byName.get(dep), rank);
        }
        for (const u of units)
            mark(u, rankOf(u?.role));
    }
    return (path, maskedCode = "") => {
        if (!pathOK(path))
            return "other";
        let rank = files.get(path) || 0;
        for (let i = path.indexOf("/"); i >= 0; i = path.indexOf("/", i + 1))
            rank = Math.max(rank, roots.get(path.slice(0, i)) || 0);
        const frontend = /^(?:ui|web|site|frontend|browser)\//i.test(path) && /\.[cm]?[jt]sx?$/i.test(path);
        if (!frontend && /(?:^|[\/_-])(?:services?|query|queries|graphql|contracts?|verifier)(?:[\/_.-]|$)/i.test(path))
            rank = 3;
        if (!frontend && /(?:^|[\/_-])(?:plugins?|client[-_]api)(?:[\/_.-]|$)/i.test(path))
            rank = Math.max(rank, 2);
        if (/\.[cm]?[jt]sx?$/i.test(path)) {
            if (rank < 2 && /(?:^|\/)(?:ui|web|frontend|site|src|client|browser)\//i.test(path) &&
                !/(?:^|\/)(?:server|scripts|tools|backend|services?|cli)\//i.test(path))
                rank = 1;
        }
        else {
            if (rank === 1)
                rank = 0;
            if (/^client\//.test(path))
                rank = Math.max(rank, 2);
            if (/\.rs$/i.test(path)) {
                if (/#\s*\[\s*(?:psibase\s*::\s*)?(?:service|service_tables|action|query)\b|\bimpl\s+(?:\w+::)*Query\b/.test(maskedCode))
                    rank = 3;
                if (/#\s*\[\s*(?:\w+\s*::\s*)?(?:plugin|client_plugin)\b|\b(?:psibase_client_plugin|pcp)\s*::\s*(?:export|interface)\s*!|\bimpl\s+(?:\w+::)*ApiHandler\b/.test(maskedCode))
                    rank = Math.max(rank, 2);
            }
        }
        return names[rank];
    };
}
const bySource = layerResolver();
const eligible = /\.(?:rs|[cm]?[jt]sx?|cpp|cc|cxx|h|hpp)$/i;
const javascript = /\.(?:[mc]?js|jsx)$/i;
const nonSource = /(?:^|\/)(?:node_modules|target|deps|vendor|third[_-]party|generated|dist|sdk|build|out|coverage|fixtures|release\/site)(?:\/|$)|\.(?:min|generated|bundle)\./i;
const testSource = /(?:^|\/)(?:__tests__|tests?)(?:\/|$)|(?:^|[/._-])(?:tests?|spec|fixtures?)\.[^/]+$/i;
const fileLimit = 512 * 1024;
const maxFiles = 64;
const budget = 4 * 1024 * 1024;
// Lex comments and strings separately. Keep source offsets stable so a
// multiline call reports its sink's actual line, not the start of a match.
function mask(source, rust) {
    const chunks = [];
    let i = 0, start = 0;
    while (i < source.length) {
        const at = i, c = source[i], d = source[i + 1];
        let marker = " ";
        if (c === "/" && d === "/") {
            const end = source.indexOf("\n", i);
            i = end < 0 ? source.length : end;
        }
        else if (c === "/" && d === "*") {
            i += 2;
            let depth = 1;
            while (i < source.length && depth) {
                if (rust && source.startsWith("/*", i)) {
                    ++depth;
                    i += 2;
                }
                else if (source.startsWith("*/", i)) {
                    --depth;
                    i += 2;
                }
                else
                    i++;
            }
        }
        else if (rust && c === "r" && (d === "#" || d === '"')) {
            let j = i + 1;
            while (source[j] === "#")
                j++;
            if (source[j] !== '"') {
                ++i;
                continue;
            }
            const end = source.indexOf('"' + source.slice(i + 1, j), j + 1);
            i = end < 0 ? source.length : end + j - at;
            marker = literal(source.slice(j + 1, end));
        }
        else if (c === '"' || (!rust && (c === "'" || c === "\x60")) ||
            (rust && c === "'" && (source[i + 2] === "'" || d === "\\"))) {
            i++;
            while (i < source.length) {
                if (source[i] === "\\")
                    i += 2;
                else if (source[i++] === c)
                    break;
            }
            marker = literal(source.slice(at + 1, i - 1).replace(/\\"/g, '"'));
        }
        else {
            ++i;
            continue;
        }
        chunks.push(source.slice(start, at), marker + source.slice(at + 1, i).replace(/[^\n]/g, " "));
        start = i;
    }
    return chunks.join("") + source.slice(start);
}
function literal(text) {
    if (/^\s*(?:\{\s*"|\[\s*[\{"\d])/.test(text)) {
        try {
            JSON.parse(text);
            return "\x01";
        }
        catch { }
    }
    return " ";
}
const direct = /\x01|\b(?:JSON\s*\.\s*stringify|serde_json\s*::\s*to_(?:string(?:_pretty)?|vec(?:_pretty)?)|json\s*!|(?:psio::)?(?:to_json|convert_to_json)|json_stringify)\s*[(\[{]|\.\s*dump\s*\(\s*\)/;
const binaryCalls = /\b(?:(?:try_)?to_pssz|toPssz|pack_pssz|pssz_pack|packAction|encodeChecked|encodeAction|serializePssz|push_action|pushAction|add_action|addAction|(?:pssz|Pssz|PSSZ|codec)\s*(?:\.|::)\s*(?:pack|encode|serialize|to_bytes|to_vec)|(?:plugin|clientPlugin)\s*\.\s*call(?:As)?|(?:tx|transaction)\s*\.\s*(?:add|push)|(?:provider|plugin)\s*\(\s*\)\s*\.\s*(?:execute|submit)|(?:storage|kv|db|database|table|bucket|store)\s*\.\s*(?:set|insert|add|write|save)|kvPut|kv_put|kvSet|putChunks|app_write(?:_if|_into)?|appWrite(?:If|Into)?|setItem|writeFile(?:Sync)?|(?:[A-Za-z_$][\w$]*\s*\.\s*)?(?:put|insert_record|store_record))\b\s*(?:(?:::)?<[^;(){}]{1,120}>\s*)?\(/g;
const storage = /^(?:kvPut|kv_put|kvSet|putChunks|app_write|appWrite|setItem|writeFile)|(?:^|\.)(?:put|insert_record|store_record|insert|set|add|write|save)$/;
const assign = /(?:^|[;{}\n])\s*(?:(?:let|var|const|auto)\s+(?:mut\s+)?)?([A-Za-z_$][\w$]*)(?:\s*\.\s*([A-Za-z_$][\w$]*))?\s*(?::[^;=\n]{1,100})?\s*=(?![=>])/g;
// Flag JSON use even when it has no visible binary sink. A plain serde
// derive or the SDK's JsonText schema trait alone is not a JSON codec.
const codecUse = /\x01|\b(?:serde_json|simd_json|json_(?:parse|stringify)|to_json|from_json|convert_to_json|convert_from_json|rapidjson|nlohmann\s*::\s*json)\b|\bjson\s*(?:!|::\s*(?:parse|stringify))|\bJSON\s*(?:\.\s*(?:parse|stringify)|\()|\.\s*json\s*\(|\b(?:[a-z_]\w*_json|json|[a-z]\w*Json)\s*:\s*(?:&?str(?:ing)?|String|Vec\s*<\s*u8\s*>|Uint8Array)\b/g;
const pluginCall = /\b(?:plugin|clientPlugin)\s*\.\s*call(?:As)?\s*\(/;
function inspect(path, text, hint) {
    const rust = path.endsWith(".rs"), code = mask(text, rust);
    const inferred = bySource(path, code);
    const layer = hint === "service" || inferred === "service" ? "service" :
        hint === "plugin" || inferred === "plugin" ? "plugin" : hint || inferred;
    // A UI client can bind clientPlugin<T>() to any identifier. Include
    // simple aliases without treating arbitrary JS function.call() as a plugin.
    const clients = new Set(["plugin", "clientPlugin"]);
    if (/\.[cm]?[jt]sx?$/i.test(path)) {
        for (const m of code.matchAll(/\b(?:const|let|var)\s+([\w$]{1,60})\s*(?::[^=;\n]{1,100})?=\s*(?:await\s+)?clientPlugin\b/g)) {
            if (clients.size >= 32)
                break;
            clients.add(m[1]);
        }
    }
    const boundCall = clients.size === 2 ? pluginCall : new RegExp(pluginCall.source.replace("plugin|clientPlugin", [...clients].join("|").replaceAll("$", "\\$")));
    const calls = clients.size === 2 ? binaryCalls : new RegExp(binaryCalls.source.replace("plugin|clientPlugin", [...clients].join("|").replaceAll("$", "\\$")), "g");
    const methods = rust ? /\bfn\s+(\w+)\s*(?:<[^;{}]*>)?\s*\(/g :
        /\bfunction\s+(\w+)\s*\(|\b(?:let|const|var)\s+(\w+)\s*=\s*(?:async\s*)?(?:\([^;\n]*\)|\w+)\s*=>/g;
    const boundaries = [{ index: 0, name: "" }];
    for (const m of code.matchAll(methods))
        boundaries.push({ index: m.index, name: m[1] || m[2] });
    const findings = [];
    const offsets = [0];
    for (let p = 0; p < code.length; ++p)
        if (code[p] === "\n")
            offsets.push(p + 1);
    function report(rule, fn, pos, part) {
        let low = 0, high = offsets.length;
        while (low + 1 < high) {
            const middle = (low + high) >> 1;
            if (offsets[middle] <= pos)
                low = middle;
            else
                high = middle;
        }
        const id = layer + ":" + rule + ":" + fn + ":" + part.replace(/\s+/g, "").slice(0, 256);
        findings.push({ id, rule, path, layer, line: low + 1 });
    }
    for (let b = 0; b < boundaries.length; b++) {
        const { index, name } = boundaries[b];
        const body = code.slice(index, boundaries[b + 1]?.index);
        // A new PJSON writer is a design question. It is distinct from JSON
        // text. Reading, validating or canonicalizing an existing format alone
        // does not select the format of a new API.
        const pjsonWrite = /\b(?:(?:try_)?to_pjson(?:_checked)?|pjsonEncode(?:Checked)?|pjson\s*::\s*(?:(?:try_)?encode|from_struct)|pjson_pack)\s*(?:(?:::)?<[^;(){}]{1,120}>)?\s*\(|\bpjson(?:_struct)?\s*!\s*[(\[{]/g;
        for (const writer of body.matchAll(pjsonWrite)) {
            const pos = writer.index;
            report("pjson-review", name, index + pos, body.slice(pos, pos + writer[0].length) +
                expression(body, pos + writer[0].length, true));
        }
        const aliases = new Set(), fields = new Map(), replies = new Set();
        const carries = (expression) => {
            if (direct.test(expression))
                return true;
            if (!aliases.size && !fields.size)
                return false;
            for (const word of expression.matchAll(/[A-Za-z_$][\w$]*/g)) {
                if (expression[word.index - 1] === ".")
                    continue;
                if (aliases.has(word[0]))
                    return true;
                const keys = fields.get(word[0]);
                if (keys?.size) {
                    const member = /^\s*\.\s*([\w$]+)/.exec(expression.slice(word.index + word[0].length));
                    if (!member || keys.has(member[1]) || member[1] === "clone")
                        return true;
                }
            }
            return false;
        };
        // Walk assignments in execution order. Follow simple aliases, including
        // bytes derived from JSON, and drop them on a clean reassignment.
        const assignments = body.matchAll(assign);
        let next = assignments.next();
        const update = (end) => {
            while (!next.done && next.value.index < end) {
                const a = next.value, begin = a.index + a[0].length;
                const expr = expression(body, begin);
                const boundary = /\b(?:post|submit|execute|fetch|request|parse|from_str|from_slice)\s*\(/.test(expr);
                if (!a[2]) {
                    if (boundCall.test(expr))
                        replies.add(a[1]);
                    else
                        replies.delete(a[1]);
                }
                const tainted = !boundary && carries(expr);
                if (a[2]) {
                    if (tainted) {
                        const keys = fields.get(a[1]) ?? new Set();
                        keys.add(a[2]);
                        fields.set(a[1], keys);
                    }
                    else
                        fields.get(a[1])?.delete(a[2]);
                }
                else {
                    fields.delete(a[1]);
                    if (tainted)
                        aliases.add(a[1]);
                    else
                        aliases.delete(a[1]);
                }
                next = assignments.next();
            }
        };
        const reads = /\b(?:JSON\s*\.\s*parse|serde_json\s*::\s*from_(?:slice|str))\s*\(/g;
        const operations = [...body.matchAll(calls), ...body.matchAll(reads)].sort((a, b) => a.index - b.index);
        for (const call of operations) {
            update(call.index);
            const sink = call[0].replace(/(?:::)?<[^<>]*>/, "").replace(/[\s(]/g, "");
            const args = expression(body, call.index + call[0].length, true);
            if (sink === "JSON.parse" || sink.startsWith("serde_json::from_")) {
                if (/\b(?:(?:sessionStorage|localStorage)\s*\.\s*getItem|kv_get|kvGet|app_read|appRead)\s*\(/.test(args))
                    report("json-storage-read", name, index + call.index, args);
                else if (boundCall.test(args) || replies.has(args.trim()))
                    report("json-result", name, index + call.index, args);
            }
            else if (carries(args)) {
                report(storage.test(sink) && !/^(?:tx|transaction)\./.test(sink) ? "json-storage" : "json-pssz", name, index + call.index, sink + args);
            }
        }
        // Include specific advice for string projections on top of layer checks.
        if (rust && name && (/(?:query|graphql|pql)/i.test(path) ||
            /\bimpl\s+(?:\w+::)*Query\b/.test(code.slice(Math.max(0, index - 500), index)) ||
            (/plugin/i.test(path) && /\basync\s*$/.test(code.slice(Math.max(0, index - 30), index)))) &&
            /->\s*[^;{]{0,128}\bString\b/.test(body.slice(0, 512))) {
            update(body.length);
            const tail = body.slice(Math.max(body.lastIndexOf(";") + 1, body.indexOf("{") + 1));
            if (carries(tail) && !/\b(?:fetch|post|request|execute|submit)\s*\(/.test(tail))
                report("json-result", name, index + body.length - tail.length + Math.max(0, tail.search(/\S/)), tail);
            for (const r of body.matchAll(/\breturn\s+/g)) {
                const value = expression(body, r.index + r[0].length);
                if (carries(value) && !/\b(?:fetch|post|request|execute|submit)\s*\(/.test(value))
                    report("json-result", name, index + r.index, value);
            }
        }
    }
    if (layer === "plugin" || layer === "service") {
        const specific = new Set(findings.filter(f => f.rule !== "pjson-review").map(f => f.line));
        const rule = layer === "service" ? "json-service" : "json-plugin";
        let b = 0, line = 0;
        for (const m of code.matchAll(codecUse)) {
            // A byte stream and a single UTF-8 decoding operation do not
            // parse JSON. Still inspect other codec matches on this line.
            if (m[0] === "rapidjson" && /\.(?:cpp|cc|cxx|hpp|h)$/.test(path) &&
                /^rapidjson\s*::\s*(?:MemoryStream\b|UTF8\s*<\s*>\s*::\s*Decode\s*\()/.test(code.slice(m.index, m.index + 96)))
                continue;
            while (offsets[line + 1] <= m.index)
                ++line;
            if (specific.has(line + 1))
                continue;
            while (boundaries[b + 1]?.index <= m.index)
                ++b;
            // One diagnostic per line. Include masked surrounding tokens in the
            // local comparison so replacing an old serializer with a new one shows.
            report(rule, boundaries[b].name, m.index, code.slice(offsets[line], Math.min(offsets[line + 1] ?? code.length, offsets[line] + 512)));
            specific.add(line + 1);
        }
    }
    return findings;
}
// Bounded balanced expression, not a line regex. Stop at a statement
// boundary so JSON in an adjacent HTTP request doesn't taint an action.
function expression(text, start, argumentsList = false) {
    let depth = 0, i = start;
    for (; i < Math.min(text.length, start + 8192); ++i) {
        const c = text[i];
        if ("([{".includes(c))
            ++depth;
        if (")]}".includes(c) && --depth < 0)
            break;
        if (!depth && (c === ";" || (!argumentsList && c === "\n" && text.slice(start, i).trim() &&
            !/^[ \t]*[.?]/.test(text.slice(i + 1, i + 80)))))
            break;
    }
    return text.slice(start, i);
}
export function reviewFiles({ files, skipped = 0, migrate = false }, maxDetails = 24) {
    const buckets = { critical: [], error: [], warning: [] };
    let count = 0, blocking = 0;
    const record = (finding) => {
        ++count;
        if (finding.severity !== "warning")
            ++blocking;
        // Keep the highest-priority findings even if many UI warnings preceded
        // them. Appending to buckets avoids quadratic work on large manual scans.
        const bucket = buckets[finding.severity];
        if (bucket.length < maxDetails)
            bucket.push(finding);
    };
    for (const { path, before, after, layer, priorLayer, created, languageOnly } of files) {
        if (!languageOnly) {
            const old = new Map();
            for (const hit of inspect(path, before, priorLayer ?? layer))
                old.set(hit.id, (old.get(hit.id) || 0) + 1);
            for (const hit of inspect(path, after, layer)) {
                const remaining = old.get(hit.id);
                if (remaining) {
                    old.set(hit.id, remaining - 1);
                    continue;
                }
                record(describe(hit, migrate));
            }
        }
        if (javascript.test(path) && (created || before !== after)) {
            const next = /\.jsx$/i.test(path) ? ".tsx" : /\.mjs$/i.test(path) ? ".mts" : ".ts";
            const target = path.replace(javascript, next);
            record({
                path, line: 1, layer: layer || "other", rule: "typescript-required",
                why: reasons["typescript-required"],
                severity: (created ?? !before) ? "error" : "warning",
                message: "Use " + target + " for authored TypeScript. Update source references and run type checking. Let the compiler emit JavaScript.",
            });
        }
    }
    const findings = buckets.critical.concat(buckets.error, buckets.warning).slice(0, maxDetails);
    return { findings, count, blocking, checked: files.length, skipped };
}
export function auditInput(base, tree, paths, migrate = false) {
    const layer = layerResolver(base, tree);
    const previous = layerResolver(base, base);
    const candidates = new Set(paths);
    // Becoming a service/plugin is itself a boundary change, even when the
    // implementation was already present as an unmodified library.
    if (candidates.has("pside.json")) {
        for (const path of tree.keys()) {
            if (!eligible.test(path) || nonSource.test(path) || (testSource.test(path) && !javascript.test(path)))
                continue;
            const role = layer(path);
            if ((role === "service" || role === "plugin") && previous(path) !== role)
                candidates.add(path);
        }
    }
    const files = [];
    let skipped = 0, remaining = budget;
    const decode = new TextDecoder("utf-8", { fatal: true });
    for (const path of candidates) {
        const bytes = tree.get(path), prior = base.get(path);
        if (!bytes || !eligible.test(path) || nonSource.test(path) || (testSource.test(path) && !javascript.test(path)))
            continue;
        const size = bytes.length + (prior?.length ?? 0);
        if (bytes.length > fileLimit || (prior?.length ?? 0) > fileLimit || size > remaining ||
            files.length >= maxFiles || sensitiveInput(path) || !/^[\w_+./-]{1,220}$/.test(path)) {
            ++skipped;
            continue;
        }
        try {
            const after = decode.decode(bytes), before = prior ? decode.decode(prior) : "";
            if (sensitiveInput(path, after) || sensitiveInput(path, before)) {
                ++skipped;
                continue;
            }
            remaining -= size;
            files.push({ path, before, after, layer: layer(path), priorLayer: previous(path), created: !prior, languageOnly: testSource.test(path) });
        }
        catch {
            ++skipped;
        }
    }
    return { files, skipped, migrate: migrate === true };
}
export function auditMessage(review, limit = 6) {
    // Keep every location, but pay the prompt cost of each explanation only once.
    const explained = new Set();
    const lines = review.findings.slice(0, limit).map(f => {
        const label = ({ critical: "Chain service", error: "Violation", warning: "Warning" })[f.severity];
        const reason = explained.has(f.why) ? "" : " " + f.why;
        explained.add(f.why);
        return label + " · " + f.path + ":" + f.line + " [" + f.rule + "] " + f.message + reason;
    });
    if (review.count > lines.length)
        lines.push((review.count - lines.length) + " more findings.");
    if (review.skipped)
        lines.push(review.skipped + " files outside audit limits or privacy rules.");
    return lines.join("\n");
}
export async function auditDraft(base, tree, paths, signal, migrate = false) {
    signal?.throwIfAborted();
    const input = auditInput(base, tree, paths, migrate);
    if (!input.files.length || typeof Worker === "undefined" || import.meta.url?.startsWith("data:"))
        return reviewFiles(input);
    // A separate worker runs beside the editing agent. Browser builds with
    // no module workers use the identical local rules. No provider calls.
    return new Promise((resolve, reject) => {
        let worker, timer, done = false;
        function finish(result, error) {
            if (done)
                return;
            done = true;
            clearTimeout(timer);
            worker?.terminate();
            signal?.removeEventListener("abort", cancel);
            if (result === null)
                reject(error);
            else
                resolve(result);
        }
        const cancel = () => finish(null, signal?.reason);
        const unavailable = () => finish({ findings: [], count: 0, blocking: 0, checked: 0, skipped: input.skipped + input.files.length });
        try {
            worker = new Worker(new URL("./audit-worker.mjs", import.meta.url), { type: "module", name: "PsiDE side auditor" });
            worker.onmessage = (e) => finish(e.data);
            worker.onerror = e => { e.preventDefault(); finish(reviewFiles(input)); };
            signal?.addEventListener("abort", cancel, { once: true });
            timer = setTimeout(unavailable, 5000);
            worker.postMessage(input);
        }
        catch {
            finish(reviewFiles(input));
        }
    });
}
