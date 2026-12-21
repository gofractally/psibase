// HOW THE DOCK'S PAGE (main.ts) KEEPS WHAT SETTINGS SHOWS OF THE SUPERVISOR'S LIST OF OUTSIDE HOSTS. main.ts is the
// page itself and is not loaded here: it is read, as open-apps-wiring.test.ts reads it. What the rule says is held by
// hosts-lines.test.ts; here, that the page goes by the rule in each place it has the supervisor write or take back
// a line, and draws at once. The walk (e2e/outside-hosts-node.mjs, steps 8, 11 and 12) holds the same in a browser:
// before this, a line allowed after Settings had been drawn once was not shown there until the tab was loaded anew.
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

const main = readFileSync(new URL("./main.ts", import.meta.url), "utf8");
/** A function of the page's, from its name to the first line that closes it. */
const body = (name: string) => {
    const from = main.indexOf(`const ${name} = (`);
    if (from < 0) throw new Error(`main.ts has no ${name}`);
    return main.slice(from, main.indexOf("\n};", from));
};
/** What a press on a row's "Remove" does: from its case to the next. */
const remove = main.slice(main.indexOf('        case "host-remove": {'), main.indexOf('        case "host-forget": {'));
const count = (text: string, part: string) => text.split(part).length - 1;

describe("Settings and the supervisor's list of outside hosts: the read", () => {
    it("Settings asks for the list where the rule wants it, and draws the rule's lines for the account in use and no other", () => {
        expect(body("settingsRows")).toContain("if (linesWanted(hostLines, who, apps.length)) readLines();");
        expect(body("hostRows")).toContain("const lines = hostLines.as === who ? hostLines.lines : [];");
        expect(main).toContain("let hostLines: Lines = NO_LINES;");
    });
    it("a read begins and ends by the rule: its answer is not taken where the rule says so, and is asked for again where it says that", () => {
        const read = body("readLines");
        const begun = read.indexOf("const asked = (hostLines = linesAsked(hostLines, as, apps.length));");
        const ended = read.indexOf("const read = linesRead(hostLines, asked, all.flat());");
        const kept = read.indexOf("hostLines = read.kept;");
        const again = read.indexOf("if (read.again) return readLines();");
        const drawn = read.indexOf("drawPanels();");
        expect(begun).toBeGreaterThan(0);
        expect(ended).toBeGreaterThan(begun);
        expect(kept).toBeGreaterThan(ended);
        expect(again).toBeGreaterThan(kept);
        expect(drawn).toBeGreaterThan(again);
    });
    it("NOTHING ELSE READS IT: Settings' own draw and the read made again, and no press", () => {
        expect(count(main, "readLines()")).toBe(2);
        expect(main).not.toMatch(/\(readLines\)|readLines,/);
        expect(count(main, "hostLines = ")).toBe(4);
    });
});

describe("Settings and the supervisor's list of outside hosts: a line the dock wrote or took back is drawn at once", () => {
    it("what was written goes into the list by the rule, in the dock's order of its apps, and Settings is drawn there and then", () => {
        expect(body("hostWrote")).toMatch(/hostLines = linesWith\(hostLines, as, \{ \.\.\.line, at: Date\.now\(\) \}, apps\.map\(\(a\) => a\.app\)\);\n {4}drawPanels\(\);$/);
        expect(body("hostTookBack")).toMatch(/hostLines = linesWithout\(hostLines, as, line\);\n {4}drawPanels\(\);$/);
        // (Settings shows the panels' rows: drawn whenever they are.)
        expect(body("drawPanels")).toContain("if (settingsPage.up) settingsUi.draw();");
    });
    it("\"ALLOW\" IN THE BAR: once the supervisor said it wrote the line, the very line that was sent, for the account it was sent for, before the app is told", () => {
        const answer = body("answerHost");
        const line = answer.indexOf("const [as, line] = [who, { app: want.app, via: want.app, host: lineHost(want) }];");
        const sent = answer.indexOf('void carry.outside(want.app, "outside-add", { via: line.via, host: line.host, shown_ms: Date.now() - want.since }).then((answer) => {');
        const wrote = answer.indexOf("if (answer.ok) hostWrote(as, line);");
        const told = answer.indexOf('tell(want.app, { type: "host-allowed", id: want.id, allowed: answer.ok,');
        expect(line).toBeGreaterThan(0);
        expect(sent).toBeGreaterThan(line);
        expect(wrote).toBeGreaterThan(sent);
        expect(told).toBeGreaterThan(wrote);
        expect(count(answer, "hostWrote(")).toBe(1);
    });
    it("\"ALLOW\" ON THE SHEET: each line the supervisor said it wrote, as it says so, for the account in use as that line was sent", () => {
        const add = body("answerHostList");
        const as = add.indexOf("const as = who;");
        const sent = add.indexOf('return lists.outside(want.app, "outside-add", { via: want.app, host, shown_ms: Date.now() - want.since }).then((answer) => {');
        const wrote = add.indexOf("if (answer.ok) hostWrote(as, { app: want.app, via: want.app, host });");
        expect(as).toBeGreaterThan(0);
        expect(sent).toBeGreaterThan(as);
        expect(wrote).toBeGreaterThan(sent);
        expect(add.indexOf("return answer.ok;")).toBeGreaterThan(wrote);
        // (Written nowhere else: the bar and the sheet.)
        expect(count(main, "hostWrote(")).toBe(2);
    });
    it("\"REMOVE\" IN SETTINGS: once the supervisor said the line is gone, that line, and no read after it", () => {
        expect(remove).toContain('const as = who;\n            return void carry.outside(app, "outside-remove", { via, host }).then((answer) => void (answer.ok && hostTookBack(as, { app, via, host })));');
        expect(count(main, "hostTookBack(")).toBe(1);
    });
    it("\"DON'T ALLOW\": kept before the dock is drawn, in the bar, and drawn as it is kept, on the sheet", () => {
        const answer = body("answerHost");
        const kept = answer.indexOf("if (!yes && who && settings) settings.set({ hostsRefused: withApproval(settings.get().hostsRefused, want.app, want.host) });");
        expect(kept).toBeGreaterThan(answer.indexOf("hostWanted = undefined;"));
        expect(answer.indexOf("    draw();")).toBeGreaterThan(kept);
        expect(count(answer, "    draw();")).toBe(1);
        expect(body("answerHostList")).toMatch(/kept\.set\(\{ hostsRefused: hosts\.reduce\(\(all, host\) => withApproval\(all, want\.app, host\), kept\.get\(\)\.hostsRefused\) \}\);\n[^\n]*\n {16}drawPanels\(\);/);
        // (What Settings draws of the refusals is the settings themselves, as they are at the draw.)
        expect(body("hostRows")).toContain("const refused = sorted(settings?.get().hostsRefused);");
    });
});
