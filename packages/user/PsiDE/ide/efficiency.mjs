function blank() {
    return {
        transactions: 0, rejected: 0, transactionBytes: 0, proofBytes: 0, actions: 0,
        argumentBytes: 0, queries: 0, requestBytes: 0, responseBytes: 0,
        peakResponseBytes: 0, schemaReads: 0, schemaBytes: 0, uiEvents: 0,
        eventBytes: 0, historyEvents: 0, historyEventBytes: 0, eventDeliveries: 0,
        deliveryBytes: 0, liveAnswers: 0, liveBytes: 0, repeatedAnswers: 0,
        repeatedBytes: 0, skippedComparisons: 0, gets: 0, scans: 0, rowsRead: 0,
        rowsWritten: 0, writeBytes: 0, rewrites: 0, identicalWrites: 0,
        equalOffsetBytes: 0, rowsRemoved: 0,
    };
}
function add(groups, name, bytes) {
    const g = groups.get(name) ?? { name, count: 0, bytes: 0, peakBytes: 0 };
    g.count++;
    g.bytes += bytes;
    g.peakBytes = Math.max(g.peakBytes, bytes);
    groups.set(name, g);
}
const bySize = (groups) => [...groups.values()].sort((a, b) => b.bytes - a.bytes).map(g => ({ ...g }));
export class DataMeter {
    totals = blank();
    serviceCode;
    // Optional comparison for project Wasm only. No files or row values are
    // retained. Count the actual compressed stream, not a compression ratio.
    async measureCode(modules) {
        if (!modules.length || typeof CompressionStream === "undefined")
            return;
        try {
            let rawBytes = 0, gzipBytes = 0;
            for (const m of modules) {
                rawBytes += m.byteLength;
                const src = new Blob([new Uint8Array(m)]).stream();
                const reader = src.pipeThrough(new CompressionStream("gzip")).getReader();
                for (;;) {
                    const chunk = await reader.read();
                    if (chunk.done)
                        break;
                    gzipBytes += chunk.value.byteLength;
                }
            }
            this.serviceCode = { rawBytes, gzipBytes };
        }
        catch { /* An optional size comparison cannot interrupt the preview. */ }
    }
    methods = new Map();
    reads = new Map();
    services = new Map();
    events = new Map();
    previous = new Map();
    retained = 0;
    record(sample, refused = false) {
        const t = this.totals;
        t.transactions += Number(sample.transactionBytes > 0);
        if (refused)
            t.rejected++;
        t.transactionBytes += sample.transactionBytes;
        t.proofBytes += sample.proofBytes;
        for (const [method, size] of sample.actions) {
            add(this.methods, method, size);
            t.actions++;
            t.argumentBytes += size;
        }
        for (const [name, request, response] of sample.queries) {
            if (name.endsWith(" schema")) {
                t.schemaReads++;
                t.schemaBytes += response;
                continue;
            }
            add(this.reads, name, response);
            t.queries++;
            t.requestBytes += request;
            t.responseBytes += response;
            t.peakResponseBytes = Math.max(t.peakResponseBytes, response);
        }
        for (const [name, [count, bytes]] of Object.entries(sample.uiEvents)) {
            t.uiEvents += count;
            t.eventBytes += bytes;
            const prev = this.events.get(name);
            this.events.set(name, { count: count + (prev?.count ?? 0), bytes: bytes + (prev?.bytes ?? 0) });
        }
        for (const [count, bytes] of Object.values(sample.historyEvents)) {
            t.historyEvents += count;
            t.historyEventBytes += bytes;
        }
        for (const [name, rows] of Object.entries(sample.rows)) {
            const saved = this.services.get(name);
            for (const k of Object.keys(rows)) {
                t[k] += rows[k];
                if (saved)
                    saved[k] += rows[k];
            }
            if (!saved)
                this.services.set(name, { ...rows });
        }
    }
    delivery(body) {
        this.totals.eventDeliveries++;
        this.totals.deliveryBytes += body.byteLength;
    }
    stop(id) {
        this.retained -= this.previous.get(id)?.byteLength ?? 0;
        this.previous.delete(id);
    }
    forgetAnswers() { this.previous.clear(); this.retained = 0; }
    live(id, answer) {
        const t = this.totals, old = this.previous.get(id);
        t.liveAnswers++;
        t.liveBytes += answer.byteLength;
        if (old && old.byteLength === answer.byteLength && old.every((v, i) => v === answer[i])) {
            t.repeatedAnswers++;
            t.repeatedBytes += answer.byteLength;
            return;
        }
        this.stop(id);
        // No copy survives a session change. Bound this independent of the app.
        if (this.previous.size >= 256 || this.retained + answer.byteLength > 1048576) {
            t.skippedComparisons++;
            return;
        }
        this.previous.set(id, answer.slice());
        this.retained += answer.byteLength;
    }
    report(source) {
        const t = { ...this.totals }, notes = [];
        if (t.peakResponseBytes >= 16384)
            notes.push("Check the largest reply. Select summaries and fetch large details on demand.");
        if (t.repeatedBytes)
            notes.push("Some answers repeated. Check for changed pending or follow status before suppressing a delivery.");
        if (t.identicalWrites)
            notes.push("Some puts repeated an identical row. Check whether the service can skip them.");
        if (t.writeBytes >= 4096 && t.equalOffsetBytes > t.writeBytes * 0.8)
            notes.push("Most written bytes match their prior position. Consider separating immutable fields.");
        if (t.scans && t.rowsRead > Math.max(64, 32 * (t.queries + t.transactions)))
            notes.push("Many rows were read. Check indexes, cursors and repeated scans.");
        if (t.skippedComparisons)
            notes.push("The comparison cache reached its limit. Repeated bytes are a lower bound.");
        return { version: 1, source, totals: t, serviceCode: this.serviceCode, methods: bySize(this.methods), replies: bySize(this.reads),
            rows: Object.fromEntries([...this.services].map(([name, row]) => [name, { ...row }])),
            events: Object.fromEntries(this.events), notes };
    }
}
export function fromScenarios(...runs) {
    if (!runs.length || runs.some(r => !r.efficiency || r.efficiency.length !== r.results.length))
        return undefined;
    const meter = new DataMeter();
    for (const r of runs)
        r.efficiency.forEach((item, i) => meter.record(item, !!r.results[i].refused));
    return meter.report("Service tests");
}
export function feedback(r) {
    if (!r)
        return undefined;
    return { source: r.source, totals: r.totals, serviceCode: r.serviceCode, largestMethods: r.methods.slice(0, 3), largestReplies: r.replies.slice(0, 3), notes: r.notes };
}
export function lines(r) {
    const t = r.totals, b = (n) => n.toLocaleString("en-US") + " B";
    const rows = [
        ["Action arguments", t.actions + " actions · " + b(t.argumentBytes)],
        ["Transactions", t.transactions + " attempts · " + t.rejected + " refused · " + b(t.transactionBytes)],
        ["Proofs", b(t.proofBytes)],
        ["Query requests", t.queries + " reads · " + b(t.requestBytes)],
        ["Query replies", b(t.responseBytes) + " · peak " + b(t.peakResponseBytes)],
        ["Schema replies", t.schemaReads + " reads · " + b(t.schemaBytes)],
        ["UI events", t.uiEvents + " emitted · " + b(t.eventBytes)],
        ["History events", t.historyEvents + " emitted · " + b(t.historyEventBytes)],
        ["Database reads", t.rowsRead + " rows · " + t.scans + " scans"],
        ["Database writes", t.rowsWritten + " puts · " + t.rewrites + " rewrites · " + b(t.writeBytes)],
        ["Same bytes at matching offsets", b(t.equalOffsetBytes) + " · " + t.identicalWrites + " identical puts"],
    ];
    if (r.source === "Interactive preview")
        rows.push(["Event deliveries", t.eventDeliveries + " to subscriptions · " + b(t.deliveryBytes)], ["Live answers", t.liveAnswers + " to view · " + b(t.liveBytes)], ["Repeated answers", t.repeatedAnswers + " identical · " + b(t.repeatedBytes)]);
    if (r.serviceCode)
        rows.push(["Service Wasm", b(r.serviceCode.rawBytes) + " raw · " + b(r.serviceCode.gzipBytes) + " gzip"]);
    return rows;
}
// Text only. No app markup or values from service rows enter the IDE.
export function renderReport(id, r) {
    const target = document.getElementById(id);
    if (!target)
        return;
    target.hidden = !r;
    if (!r) {
        target.replaceChildren();
        delete target.dataset.report;
        return;
    }
    target.dataset.report = JSON.stringify(r);
    const el = (tag, text) => {
        const node = document.createElement(tag);
        node.textContent = text;
        return node;
    };
    const t = r.totals;
    const summary = el("summary", "Data efficiency · " + t.responseBytes.toLocaleString("en-US") + " B from node" +
        (t.liveAnswers ? " · " + t.liveBytes.toLocaleString("en-US") + " B to view" : ""));
    const body = el("div", "");
    body.append(el("strong", r.source));
    const dl = el("dl", "");
    for (const [key, value] of lines(r))
        dl.append(el("dt", key), el("dd", value));
    body.append(dl);
    for (const note of r.notes)
        body.append(el("p", note));
    for (const [key, groups] of [["Action arguments", r.methods], ["Query responses", r.replies]]) {
        if (!groups.length)
            continue;
        body.append(el("strong", key));
        const table = el("dl", "");
        for (const g of groups)
            table.append(el("dt", g.name), el("dd", g.count + " × · " + g.bytes.toLocaleString("en-US") + " B total"));
        body.append(table);
    }
    body.append(el("p", "Raw payload sizes before network compression. Transactions include arguments. Reads and writes include refused attempts. Matching offsets measure byte equality. Gzip is a separate comparison of service modules. Actual node disk usage depends on the deployment."));
    const save = el("button", "Download JSON");
    save.onclick = () => {
        const link = document.createElement("a");
        link.download = "pside-efficiency.json";
        link.href = URL.createObjectURL(new Blob([JSON.stringify(r, null, 2) + "\n"], { type: "application/json" }));
        link.click();
        setTimeout(() => URL.revokeObjectURL(link.href), 1000);
    };
    body.append(save);
    target.replaceChildren(summary, body);
}
