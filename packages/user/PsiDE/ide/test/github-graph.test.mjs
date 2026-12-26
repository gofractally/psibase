import { test } from "node:test";
import assert from "node:assert/strict";
import { revisionGraph } from "../github-graph.mjs";

// In these fixtures the first letter is a revision, followed by its parents.
const graph = (...ids) => revisionGraph(ids.map(([sha, ...parents]) => ({ sha, parents })));
const routes = (rows) => rows.map(({ lines }) => lines.map(({ from, to }) => [from, to]));

test("linear history ends at the root and retains the original commit objects", () => {
  assert.deepEqual(revisionGraph([]), []);
  const tip = Object.freeze({ sha: "m", parents: Object.freeze(["a"]), title: "Fix" });
  const root = Object.freeze({ sha: "a", parents: [] });
  const rows = revisionGraph(Object.freeze([tip, root]));
  assert.equal(rows[0].commit, tip);
  assert.equal(rows[1].commit, root);
  assert.deepEqual(
    rows.map((row) => row.lane),
    [0, 0],
  );
  assert.deepEqual(routes(rows), [[[0, 0]], []]);
});

test("the first parent stays on the main line in either merge date order", () => {
  for (const order of [
    ["ac", "bc"],
    ["bc", "ac"],
  ]) {
    const rows = graph("mab", ...order, "c");
    assert.deepEqual(routes(rows), [
      [
        [0, 0],
        [0, 1],
      ],
      [
        [0, 0],
        [1, 1],
      ],
      [
        [0, 0],
        [1, 0],
      ],
      [],
    ]);
    for (const { lane, color, commit } of rows) {
      assert.equal(lane, commit.sha === "b" ? 1 : 0);
      assert.equal(color, lane);
    }
  }
});

test("octopus merge reuses an open parent and compacts lanes after a root", () => {
  const rows = graph("mabc", "adb", "b", "c", "d");
  assert.deepEqual(routes(rows), [
    [
      [0, 0],
      [0, 1],
      [0, 2],
    ],
    [
      [0, 0],
      [0, 1],
      [1, 1],
      [2, 2],
    ],
    [
      [0, 0],
      [2, 1],
    ],
    [[0, 0]],
    [],
  ]);
  assert.equal(rows[3].color, 2);
  assert.equal(rows[3].lane, 1);
});

test("page boundaries keep missing parents open and disconnected tips independent", () => {
  const partial = graph("mab", "ax", "z", "bx");
  assert.equal(partial[2].lane, 2);
  assert.deepEqual(routes(partial).at(-1), [
    [0, 0],
    [1, 0],
  ]);
  assert.deepEqual(graph("mab", "ax", "z", "bx", "x").slice(0, 4), partial);
  assert.deepEqual(routes(graph("mab", "ax", "by")).at(-1), [
    [0, 0],
    [1, 1],
  ]);
  assert.deepEqual(routes(graph("ax", "b")), [[[0, 0]], [[0, 0]]]);
});

test("clock skew delays the parent while preserving order among ready commits", () => {
  const rows = graph("mab", "r", "br", "ar", "z");
  assert.equal(rows.map((row) => row.commit.sha).join(""), "mbarz");
  assert.deepEqual(routes(graph("maa", "a")), [[[0, 0]], []]);
  assert.throws(() => graph("ab", "ba"), /Cycle/);
  assert.throws(() => graph("a", "a"), /duplicate/);
  assert.throws(() => revisionGraph([{ sha: "a" }]), /Invalid/);
});

test("tracing the visible lines recovers the exact parent list of all five-node DAGs", () => {
  const ids = ["a", "b", "c", "d", "e"];
  // Ten possible edges in a five-node topological order, fed in a skewed order.
  for (let mask = 0; mask < 1024; mask++) {
    let bit = 0;
    const commits = ids.map((sha, i) => ({
      sha,
      parents: ids.slice(i + 1).filter(() => mask & (1 << bit++)),
    }));
    const rows = revisionGraph([2, 0, 4, 1, 3].map((i) => commits[i]));
    assert.equal(rows.length, commits.length);
    const incoming = new Set();
    for (const [i, row] of rows.entries()) {
      const expected = new Set(incoming);
      assert.equal(
        expected.has(row.lane),
        commits.some((c) => c.parents.includes(row.commit.sha)),
      );
      expected.delete(row.lane);
      incoming.clear();
      const parents = [];
      for (const { from, to } of row.lines) {
        incoming.add(to);
        if (from !== row.lane) {
          assert.ok(expected.delete(from));
          continue;
        }
        let lane = to;
        for (let j = i + 1; j < rows.length; j++) {
          if (rows[j].lane === lane) {
            parents.push(rows[j].commit.sha);
            break;
          }
          const pass = rows[j].lines.filter((edge) => edge.from === lane);
          assert.equal(pass.length, 1);
          lane = pass[0].to;
        }
      }
      assert.equal(expected.size, 0);
      assert.deepEqual(parents, row.commit.parents);
    }
    assert.equal(incoming.size, 0);
  }
});
