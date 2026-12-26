// Attach documentation only to existing ABI rows. Never let names, wire
// types or signatures in an attached text file replace the compiled ones.
import { readDocs } from "./schema-docs.mjs";
export async function attachDocs(service, bytes, schema) {
  const doc = await readDocs(bytes, schema);
  for (const area of ["actions", "types"])
    for (const row of service[area] ?? []) {
      if (!Object.hasOwn(doc[area], row.name)) continue;
      const fields = doc[area][row.name];
      for (const key of [
        "description",
        "origin",
        "auth",
        "emits",
        "returns",
        "example",
        "documentation",
        "document",
      ]) {
        if (typeof fields[key] === "string") row[key] = fields[key];
      }
      row.params = fields.params?.map(
        ({ name, type, label, enum: id, description }) => {
          const param = { name, type, label, description };
          if (id) {
            if (
              !Object.hasOwn(doc.enums, id) ||
              doc.enums[id].type !== type ||
              id !== label
            )
              throw Error("Invalid named enum " + id);
            param.values = doc.enums[id].values;
          }
          return param;
        },
      );
    }
  return service;
}
