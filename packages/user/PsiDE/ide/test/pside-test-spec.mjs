// Offline test support. Each app owns its copy and needs no installed test library.
const suites = new Map();
let assertions = 0;
function same(a, b) {
  if (Object.is(a, b)) return true;
  if (!a || !b || typeof a !== "object" || typeof b !== "object") return false;
  if (Object.getPrototypeOf(a) !== Object.getPrototypeOf(b)) return false;
  if (a instanceof Uint8Array)
    return a.length === b.length && a.every((x,i) => x === b[i]);
  if (a instanceof Map)
    return a.size === b.size && [...a].every(([k,v]) => b.has(k) && same(v,b.get(k)));
  if (a instanceof Set)
    return a.size === b.size && [...a].every(x => b.has(x));
  if (Array.isArray(a) && a.length !== b.length) return false;
  const keys = Object.keys(a);
  return keys.length === Object.keys(b).length && keys.every(k => Object.hasOwn(b,k) && same(a[k],b[k]));
}
function check(condition, message = "Expected a truthy value") {
  assertions++;
  if (!condition) throw new Error(message);
}
function caught(error, pattern) {
  if (pattern && !(pattern instanceof RegExp) && typeof pattern === "object")
    return check(Object.entries(pattern).every(([k,v]) => error[k] === v), "Unexpected error: " + String(error));
  if (typeof pattern === "function") return check(pattern === Error || pattern.prototype instanceof Error ? error instanceof pattern : pattern(error), "Unexpected error: " + String(error));
  check(!pattern || pattern.test(String(error)), "Expected " + pattern + ", received " + String(error));
}
export const assert = Object.assign(check, {
  ok: check,
  fail(label) { check(false, label); },
  equal(a,b,label) { check(Object.is(a,b), label || ("Expected " + String(b) + ", received " + String(a))); },
  notEqual(a,b,label) { check(!Object.is(a,b), label || "Expected distinct values"); },
  deepEqual(a,b,label) { check(same(a,b), label || "Values differ"); },
  match(value, re) { check(typeof value === "string" && re.test(value), "Expected a match for " + re); },
  doesNotMatch(value, re) { check(typeof value === "string" && !re.test(value), "Unexpected match for " + re); },
  throws(fn, pattern) {
    try { fn(); } catch (e) { return caught(e,pattern); }
    check(false, "Expected an exception");
  },
  async rejects(promise,pattern) {
    try { await (typeof promise === "function" ? promise() : promise); }
    catch (e) { return caught(e,pattern); }
    check(false, "Expected a rejection");
  },
});

export function suite(name) {
  const tests = [];
  suites.set(name,tests);
  return (name,run) => tests.push({name,run});
}

// Replace properties only in this test's isolated frame and restore them even on failure.
async function execute(run) {
  const restore = [];
  function replace(object,key,value) {
    const prior = Object.getOwnPropertyDescriptor(object,key);
    Object.defineProperty(object,key,{configurable:true,writable:true,value});
    restore.push(() => prior ? Object.defineProperty(object,key,prior) : delete object[key]);
  }
  try { await run({mock:{method:replace}}); }
  finally { for (const reset of restore.reverse()) reset(); }
}

export async function runTests() {
  const report = {status:"running",passed:0,failed:0,total:0,assertions:0,suites:[],errors:[],ms:0};
  assertions = 0;
  const start = performance.now();
  const discover = globalThis.__psideDiscover === true;
  const filter = globalThis.__psideFilter;
  for (const [name, collected] of suites) {
    const tests = discover || filter === undefined ? collected :
      collected.filter(t => filter.some(([group, label]) => name === group && t.name === label));
    if (!tests.length) continue;
    const before = assertions, began = performance.now();
    const suite = {name,passed:0,total:tests.length,checks:[],ms:0,assertions:0};
    for (const test of tests) {
      if (discover) { suite.checks.push({name:test.name}); continue; }
      const count = assertions;
      let error = "";
      try {
        await execute(test.run);
        if (assertions === count) throw Error("No assertions were made");
        suite.passed++;
      } catch (e) {
        error = String(e);
        report.errors.push(name + " › " + test.name + " — " + error);
      }
      suite.checks.push({name:test.name,error,assertions:assertions-count});
    }
    suite.ms = performance.now() - began;
    suite.assertions = assertions - before;
    report.total += suite.total;
    report.passed += suite.passed;
    report.suites.push(suite);
  }
  report.failed = discover ? 0 : report.total - report.passed;
  report.status = discover ? "passed" : report.failed || !report.total ? "failed" : "passed";
  report.assertions = assertions;
  report.ms = performance.now() - start;
  globalThis.__psideTests = report;
}
