// hls.js's LOADER, ON OR OFF: whatever hls.js itself loads under the block
// prefix (with sharing off every fragment; with sharing on the init block,
// which the sharing library leaves to hls.js) is one block, asked of the
// one function that reaches the host (`block`). Anything else hls.js loads
// (here only the playlist, a blob: address made by the page) goes to
// hls.js's own loader. So no request for a block ever leaves as plain HTTP
// from hls.js, and none reaches the player unchecked.
import { BLOCK_PREFIX, cidOfAddress } from "/lib/verify.mjs";

const underPrefix = (address) => {
    try {
        const url = new URL(address);
        return url.origin === location.origin && url.pathname.startsWith(BLOCK_PREFIX);
    } catch {
        return false;
    }
};

/** A loader class for hls.js's `loader`. `block(cid, signal)` answers the checked bytes; `count(cid, bytes)` is told; `Other` loads the rest. */
export const blockLoader = (block, count, Other) =>
    class BlockLoader {
        constructor(config) {
            this.config = config;
            this.other = null;
            this.own = { context: null, stats: { aborted: false, loaded: 0, retry: 0, total: 0, chunkCount: 0, bwEstimate: 0, loading: { start: 0, first: 0, end: 0 }, parsing: { start: 0, end: 0 }, buffering: { start: 0, first: 0, end: 0 } } };
            this.stop = new AbortController();
        }
        get stats() {
            return (this.other ?? this.own).stats;
        }
        // (The sharing library hands the loader it wraps its own stats record.)
        set stats(given) {
            (this.other ?? this.own).stats = given;
            this.given = true;
        }
        get context() {
            return (this.other ?? this.own).context;
        }
        load(context, config, callbacks) {
            if (!underPrefix(context.url)) {
                this.other = new Other(this.config);
                if (this.given) this.other.stats = this.own.stats;
                return this.other.load(context, config, callbacks);
            }
            this.own.context = context;
            const { stats } = this.own;
            stats.loading.start = performance.now();
            const cid = cidOfAddress(context.url);
            // A whole block or nothing: no other address under the prefix, no byte range.
            if (cid === null || context.rangeStart || context.rangeEnd) return void callbacks.onError({ code: 400, text: "not a block" }, context, null, stats);
            block(cid, this.stop.signal).then(
                (bytes) => {
                    if (stats.aborted) return;
                    stats.loading.first = stats.loading.end = performance.now();
                    stats.loaded = stats.total = bytes.length;
                    stats.chunkCount = 1;
                    count(cid, bytes.length);
                    callbacks.onSuccess({ url: context.url, data: bytes.buffer }, stats, context, null);
                },
                (error) => stats.aborted || callbacks.onError({ code: 502, text: String(error?.message ?? error) }, context, null, stats),
            );
        }
        abort() {
            if (this.other) return this.other.abort();
            this.own.stats.aborted = true;
            this.stop.abort();
        }
        destroy() {
            if (this.other) return this.other.destroy();
            this.abort();
        }
    };
