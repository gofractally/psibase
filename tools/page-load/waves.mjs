// Prints the proxy's waves of every load in a page-load JSON.
import fs from "fs";
const j = JSON.parse(fs.readFileSync(process.argv[2]));
const only = process.argv[3];
const walk = (o, path) => {
    if (!o || typeof o !== "object") return;
    if (o.proxyWaveList) {
        if (only && !path.includes(only)) return;
        console.log(path, "content", o.content);
        for (const w of o.proxyWaveList) console.log("  @", w.at, w.items.map((i) => i.replace(".psibase.localhost", "")).join("  "));
    } else for (const k in o) walk(o[k], path + "/" + (o[k]?.id ?? k));
};
walk(j, "");
