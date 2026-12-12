// What the build does to the head of the host-only frame's page
// (host.html), apart from vite.config.mts so that it can be tested.
//
// The frame draws nothing: it does not load the one stylesheet the build
// attaches to every entry.
//
// THE SHARED WORKER'S SCRIPT is asked for WITH the frame's script, not after
// the frame has run: the file is named by its content and kept by the
// browser without asking again, so the worker's own request for it is then
// answered from the browser's cache. It is asked for as a PREFETCH, not a
// preload. A preload is a promise that this document will use the file, and
// a document cannot keep it for a shared worker: the browser has no `as`
// for one, and the worker's request for its script is not the document's,
// so it is never matched to a preload of the document. With
// `<link rel="preload" as="script">` Chrome therefore said, a few seconds
// after EVERY load of every app's frame: "The resource …/assets/worker-….js
// was preloaded using link preload but not used within a few seconds from
// the window's load event" (seen 2026-12-10). A prefetch promises nothing:
// it puts the file in the cache, which is where the worker finds it.

/** The built name of the shared worker's script, as some chunk of the bundle names it. */
export const workerScriptOf = (chunks: Iterable<unknown>): string | undefined => {
    for (const chunk of chunks) {
        const code = typeof chunk === "object" && chunk !== null && "code" in chunk ? (chunk as { code: unknown }).code : undefined;
        const name = typeof code === "string" ? /\/assets\/worker-[\w-]{8}\.js/.exec(code)?.[0] : undefined;
        if (name) return name;
    }
    return undefined;
};

export const hostFrameHead = (html: string, worker: string | undefined): string =>
    html
        .replace(/\s*<link rel="stylesheet"[^>]*>/g, "")
        .replace("</head>", worker ? `  <link rel="prefetch" href="${worker}" />\n    </head>` : "</head>");
