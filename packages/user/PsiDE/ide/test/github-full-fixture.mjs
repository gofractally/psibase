import assert from "node:assert/strict";
import { gitObjectId, commitRefs, entries, encodeTree } from "../git.mjs";

export const repo = "test-org/example";
const bytes = (text) => new TextEncoder().encode(text);
const text = (raw) => new TextDecoder().decode(raw);

function person(line) {
  const [, name, email, time] = /^(.+) <(.+)> (\d+) /.exec(line);
  return { name, email, date: new Date(time * 1000).toISOString() };
}
export function describe(objects, id) {
  const entry = objects.get(id);
  if (!entry) return;
  const { kind, bytes } = entry;
  if (kind === "blob")
    return {
      sha: id,
      size: bytes.length,
      encoding: "base64",
      content: Buffer.from(bytes).toString("base64"),
    };
  if (kind === "tree")
    return {
      sha: id,
      truncated: false,
      tree: Array.from(entries(bytes), (e) => ({
        path: e.name,
        type: e.kind,
        mode: e.kind === "tree" ? "040000" : e.mode,
        sha: e.oid,
        size: e.kind === "blob" ? objects.get(e.oid).bytes.length : undefined,
      })),
    };
  const { tree, parents, authorLine, committerLine } = commitRefs(bytes);
  return {
    sha: id,
    tree: { sha: tree },
    parents: parents.map((sha) => ({ sha })),
    author: person(authorLine),
    committer: person(committerLine),
    message: text(bytes).split("\n\n").slice(1).join("\n\n").replace(/\n$/, ""),
  };
}

// Isolated Git Data API. Writes only touch fixture Maps. Derive each POST's
// ID from the request rather than giving the implementation its expected ID.
export function mockGitHub(remote) {
  const objects = new Map(remote?.objects),
    refs = new Map(remote ? [["main", remote.head]] : []);
  const calls = [];
  const state = { objects, refs, calls };
  const ref = (branch) => ({
    ref: "refs/heads/" + branch,
    object: { type: "commit", sha: refs.get(branch) },
  });
  const create = async (kind, raw) => {
    const sha = await gitObjectId(kind, raw);
    objects.set(sha, { kind, bytes: raw });
    return Response.json(describe(objects, sha));
  };
  state.fetch = async (url, options) => {
    const prefix = "https://api.github.com/repos/" + repo;
    if (!url.startsWith(prefix + "/") && url !== prefix)
      throw Error("Unexpected URL");
    const path = decodeURIComponent(url.slice(prefix.length).split("?")[0]);
    const { method } = options;
    const body = options.body && JSON.parse(options.body);
    const call = { url, path, method, body, options };
    calls.push(call);
    const override = state.intercept?.(call);
    if (override) return override;
    const missing = () => Response.json({}, { status: 404 });
    if (method === "GET") {
      if (!path) return Response.json({ default_branch: "main" });
      if (path === "/branches")
        return Response.json(
          [...refs].map(([name, sha]) => ({
            name,
            protected: false,
            commit: { sha },
          })),
        );
      if (path === "/commits") {
        const sha = new URL(url).searchParams.get("sha");
        if (objects.get(sha)?.kind !== "commit") return missing();
        const seen = new Set(),
          rows = [];
        const visit = (id) => {
          if (seen.has(id)) return;
          seen.add(id);
          const { parents, sha, ...commit } = describe(objects, id);
          rows.push({ parents, sha, commit });
          parents.forEach((p) => visit(p.sha));
        };
        visit(sha);
        return Response.json(rows);
      }
      if (path.startsWith("/git/ref/heads/")) {
        const branch = path.slice("/git/ref/heads/".length);
        return refs.has(branch) ? Response.json(ref(branch)) : missing();
      }
      const id = path.split("/").at(-1);
      const entry = objects.get(id);
      if (!entry || path !== "/git/" + entry.kind + "s/" + id) return missing();
      return Response.json(describe(objects, id));
    }
    if (method === "POST" && path === "/git/blobs")
      return create(
        "blob",
        Uint8Array.from(Buffer.from(body.content, body.encoding)),
      );
    if (method === "POST" && path === "/git/trees") {
      assert(body.tree.every((e) => objects.get(e.sha)?.kind === e.type));
      return create(
        "tree",
        encodeTree(
          body.tree.map((e) => ({ name: e.path, mode: e.mode, oid: e.sha })),
        ),
      );
    }
    if (method === "POST" && path === "/git/commits") {
      assert(body.parents.every((id) => objects.get(id)?.kind === "commit"));
      assert.equal(objects.get(body.tree)?.kind, "tree");
      const who = (p) =>
        p.name + " <" + p.email + "> " + Date.parse(p.date) / 1000 + " +0000";
      return create(
        "commit",
        bytes(
          [
            "tree " + body.tree,
            ...body.parents.map((id) => "parent " + id),
            "author " + who(body.author),
            "committer " + who(body.committer),
            ...(body.signature
              ? [
                  "gpgsig " +
                    body.signature.replace(/\n$/, "").replaceAll("\n", "\n "),
                ]
              : []),
            "",
            body.message,
          ].join("\n"),
        ),
      );
    }
    const creating = method === "POST" && path === "/git/refs";
    if (
      creating ||
      (method === "PATCH" && path.startsWith("/git/refs/heads/"))
    ) {
      const branch = creating
        ? body.ref.slice("refs/heads/".length)
        : path.slice("/git/refs/heads/".length);
      if (
        creating === refs.has(branch) ||
        (!creating && body.force !== false) ||
        objects.get(body.sha)?.kind !== "commit"
      )
        return Response.json({}, { status: 422 });
      refs.set(branch, body.sha);
      return Response.json(ref(branch));
    }
    return missing();
  };
  return state;
}
