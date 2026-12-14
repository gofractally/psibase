// THE PRODUCTION WALK, PART 2, on the chain part 1 leaves running: a person (A), then the terminal (B).
//   node production-walk-part2.mjs <hand-off.json>
// (Run from a directory that holds node_modules/playwright-core and copies of packages/user/Home/ui/e2e's lib.mjs,
// production-walk-person.mjs and production-walk-terminal.mjs: tools/landing/production-walk.sh makes one.)
import fs from "node:fs";
import { personWalk } from "./production-walk-person.mjs";
import { terminalWalk } from "./production-walk-terminal.mjs";
const handOff = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
const { people, accounts, lib, done } = await personWalk(handOff);
await terminalWalk(handOff, { person: people[0], name: accounts[0], other: people[1], otherName: accounts[1], lib });
await done();
