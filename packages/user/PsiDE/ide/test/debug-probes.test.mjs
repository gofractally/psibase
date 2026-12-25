import test from "node:test";
import assert from "node:assert/strict";
import { observe } from "../debug-probes.mjs";

test("breakpoint visits distinguish call returns from recursion and loop backedges", () => {
  const points = [];
  const hit = observe(
    {
      functions: [
        { name: "outer", locals: [] },
        { name: "now", locals: [] },
      ],
      sites: [10, 13, 27, 11].map((pc) => ({
        pc,
        path: "x.cpp",
        line: pc === 27 ? 2 : pc === 11 ? 9 : 8,
        function: pc === 27 ? 1 : 0,
      })),
    },
    (event) => points.push([event.point.name, event.entersLine]),
  );
  hit(0, -1);
  hit(0, -3); // begin expression
  hit(1, -1);
  hit(2, -3);
  hit(1, -2); // call now()
  hit(3, -3); // second argument on next line
  hit(1, -3); // finish expression
  hit(0, -3); // loop backedge
  hit(0, -1);
  hit(0, -3);
  hit(0, -2); // recursive call
  hit(0, -2);
  assert.deepEqual(points, [
    ["outer", true],
    ["now", true],
    ["outer", true],
    ["outer", false],
    ["outer", true],
    ["outer", true],
  ]);
});
