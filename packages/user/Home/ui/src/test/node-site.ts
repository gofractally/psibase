// THE NODE'S RULE FOR WHAT A PATH OF A SITE IS ANSWERED WITH, WRITTEN ONCE FOR THE TESTS OF THIS PACKAGE. The rule
// itself is Rust and cannot be taken in here, so it is mirrored, each piece beside the place it mirrors. It is held
// to the node by reading, and by the walk on a node (e2e/address-reload.mjs), which asks a real node.
//
//   rust/psibase/src/http.rs `HttpRequest::path`                       the target up to `?`, percent-decoded
//   packages/user/Ipfs/core/src/lib.rs `name_fault`, `split_path`      the path's names
//   packages/user/Ipfs/core/src/lib.rs `site_policy::sent_path`        the path as the site has it
//   packages/user/Ipfs/core/src/lib.rs `site_routes`                   the site's `_routes`: `read`, `Routes::covers`
//   packages/user/Ipfs/query-service/src/site.rs `serve_as`            a file, a folder, the single page, not found
//
// Only a plain site folder (no `psibase.json`: the dock's is one), and only which KIND of answer: nothing of headers.

/** A site: the paths of its files from its top (`/index.html`, `/assets/app.js`), its settings among them. */
export type Site = ReadonlySet<string>;

/** `file`: a file of the site. `page`: the folder's `index.html` for a route. `redirect`: a folder asked without its `/`. */
export type Answer = "file" | "page" | "redirect" | "not-found";

/** core `site_routes::MAX_BYTES`, `MAX_PREFIXES`. */
const MAX_BYTES = 4096;
const MAX_PREFIXES = 32;
/** core `NAME_MAX`, `MAX_DEPTH`. */
const NAME_MAX = 255;
const MAX_DEPTH = 16;
/** site.rs: "The settings are not pages of the site." (`_routes`: where the site has the file.) */
const SETTINGS = ["_spa", "_csp", "_csp-paths", "_immutable.txt"];
const ROUTES_FILE = "_routes";

const bytesOf = (text: string) => new TextEncoder().encode(text);
// eslint-disable-next-line no-control-regex
const controls = (text: string) => /[\x00-\x1f\x7f]/.test(text);

/** http.rs `path`: each `%XX` is that byte, anything else is as written; bytes that are no text become U+FFFD. */
export const percentDecoded = (text: string): string => {
    const out: number[] = [];
    const raw = bytesOf(text);
    const hex = (b: number | undefined) => (b !== undefined && /[0-9a-fA-F]/.test(String.fromCharCode(b)) ? parseInt(String.fromCharCode(b), 16) : NaN);
    for (let i = 0; i < raw.length; i++) {
        const [hi, lo] = [hex(raw[i + 1]), hex(raw[i + 2])];
        if (raw[i] === 0x25 && !Number.isNaN(hi) && !Number.isNaN(lo)) {
            out.push(hi * 16 + lo);
            i += 2;
        } else out.push(raw[i]);
    }
    return new TextDecoder().decode(new Uint8Array(out));
};

/** core `name_fault`: whether a folder can have the name. */
const isName = (name: string) => name !== "" && bytesOf(name).length <= NAME_MAX && name !== "." && name !== ".." && !name.includes("/") && !controls(name);

/** core `split_path`: the names, the empty ones left out; undefined where it is no path of a site. */
export const namesOf = (path: string): string[] | undefined => {
    const names = path.split("/").filter((part) => part !== "");
    return names.length > MAX_DEPTH || !names.every(isName) ? undefined : names;
};

/** core `site_routes::prefix_fault`: whether a path of a site can begin with the line. */
const isPrefix = (line: string) => {
    if (!line.startsWith("/")) return false;
    const names = line.slice(1).split("/");
    const begun = names.pop() ?? "";
    return names.every(isName) && bytesOf(begun).length <= NAME_MAX && !controls(begun) && names.length < MAX_DEPTH;
};

/**
 * core `site_routes::read`: ALL OR NOTHING. The prefixes of a good `_routes` (at most 4096 bytes, at most 32 lines
 * that are not empty, each a prefix); undefined for any other, and the site then has no routes.
 */
export const routesOf = (text: string): string[] | undefined => {
    if (bytesOf(text).length > MAX_BYTES) return undefined;
    const prefixes: string[] = [];
    for (const raw of text.split("\n")) {
        const line = raw.endsWith("\r") ? raw.slice(0, -1) : raw;
        if (line === "") continue;
        if (!isPrefix(line) || prefixes.length === MAX_PREFIXES) return undefined;
        prefixes.push(line);
    }
    return prefixes;
};

/**
 * site.rs `serve_as`, for a GET of `target` (a path, with or without a query). `routes`: the text of the site's
 * `_routes`, where it has one.
 */
export const nodeAnswers = (site: Site, target: string, routes?: string): Answer => {
    const cut = target.indexOf("?");
    const raw = cut < 0 ? target : target.slice(0, cut);
    const names = namesOf(percentDecoded(raw));
    if (!names) return "not-found";
    const norm = `/${names.join("/")}`;
    const ownList = names.length === 1 && names[0] === ROUTES_FILE && routes !== undefined;
    const setting = ownList || (names.length === 1 && SETTINGS.includes(names[0]));
    const below = names.length === 0 ? "/" : `${norm}/`;
    // (A file under its very name; else a folder, which is its index page at the address that ends in `/`.)
    if (!setting && site.has(norm)) return "file";
    if (!setting && [...site].some((file) => file.startsWith(below))) {
        if (!raw.endsWith("/")) return "redirect";
        if (site.has(`${below}index.html`)) return names.length === 0 ? "page" : "file";
    }
    // (Single-page mode: a path that is not a file's name is the app's to route; so is one the site lists.)
    const last = names[names.length - 1];
    const listed = () => !setting && (routes === undefined ? [] : (routesOf(routes) ?? [])).some((prefix) => norm.startsWith(prefix));
    if (site.has("/_spa") && site.has("/index.html") && !ownList && (last === undefined || !last.includes(".") || listed())) return "page";
    return "not-found";
};
