// The example's page: the first rows of the service's table.
import { rowsRequest, shown } from "./rows";

const show = (text: string) => {
    document.getElementById("rows")!.textContent = text;
};

// (The cast: this TypeScript's DOM types take a Uint8Array over an ArrayBuffer only, and say so of no other.)
fetch("/pql", { method: "POST", body: rowsRequest(3) as BodyInit })
    .then((response) => response.arrayBuffer())
    .then((body) => {
        const result = shown(new Uint8Array(body));
        show("failed" in result ? result.failed : result.lines.join("\n"));
    })
    .catch((e) => show(String(e)));
