// Compile the view's prepared PQL against the schema of the newly built plugin.
// Only SDK code runs here. The view needs a compact plan and the runtime.
import { bytes } from "./sdk/input.mjs";
import { loadSchema, prepareArtifact, typedArtifact } from "./sdk/pql/pql-prepare.js";
import { reflectPlugin } from "./client-schema.mjs";

const encode = s => new TextEncoder().encode(s);
const decode = b => new TextDecoder("utf8",{fatal:true}).decode(b);
export async function liveFiles(schema, query, react) {
  const artifact = typedArtifact(prepareArtifact(loadSchema(schema), decode(query), {}));
  const files = new Map([
    ["site/pql-runtime.mjs", await bytes("pql/pql-runtime.min.js")],
    ["site/live-query.mjs", encode('import {pqlQuery} from "./pql-runtime.mjs";\nexport const query=pqlQuery(new Uint8Array([' + artifact.join(",") + ']));\n')],
    ["schema/live.bin", schema]
  ]);
  if (react) {
    // Keep the dependency graph local for offline use and sandbox previews.
    const names = new Set(["react","react-dom-client"]);
    for (const name of names) {
      const code = decode(await bytes("deps/"+name+".js"));
      const local = code.replace(/(["'])\.\/(chunk-[A-Z0-9]+)\.js\1/g,(_all,quote,id)=>{
        names.add(id);
        return quote+"./"+id.toLowerCase()+".mjs"+quote;
      });
      files.set("site/"+name.toLowerCase()+".mjs",encode(local));
    }
  }
  return files;
}
export async function compiledLiveSchema(wasm) {
  const plugin=await reflectPlugin(wasm);
  if(typeof plugin.pside_live_schema!=="function")throw Error("Missing live query schema export");
  function part(index) {
    const span=plugin.pside_live_schema(index);
    const ptr=Number(span&0xffffffffn), n=Number(span>>32n);
    if(!ptr || n<=0 || n>(4<<20) || ptr+n>plugin.memory.buffer.byteLength)
      throw Error("Invalid live query schema range");
    return new Uint8Array(plugin.memory.buffer,ptr,n).slice();
  }
  const binary=part(0);
  const sdl=part(1);
  if(!/\btype Query\s*\{/.test(decode(sdl)))throw Error("Missing live query root");
  return {binary,sdl};
}
export async function liveArtifacts(wasm, query, react=true) {
  const {binary,sdl}=await compiledLiveSchema(wasm);
  const files=await liveFiles(binary,query,react);
  files.set("schema/live.graphql",sdl);
  return files;
}
