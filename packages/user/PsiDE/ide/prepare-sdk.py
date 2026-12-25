"""Stage the pinned compiler inputs, from a prepared Psibase worktree. Run only to rebuild the SDK."""
from pathlib import Path
from zipfile import ZipFile
import os, json, shutil
root=Path(__file__).resolve().parent
base=Path(os.environ.get('PSIBASE_SRC',root.parent/'psibase'))
sdk=root/'sdk'
sdk.mkdir(exist_ok=True)
def dep(name,package,version):
    f,=list((base/'.caches/yarn').glob(name+'-npm-'+version+'-*.zip'))
    z=ZipFile(f)
    def read(rel):
        return z.read('node_modules/'+package+'/'+rel)
    return read
s=dep('@swc-wasm','@swc/wasm','1.15.41')
code=s('wasm.js').decode()
# Keep SWC's published wasm-bindgen ABI. Use native text encoders and portable Wasm loading.
code=code.split("const path = require('path')")[0].replace('const { TextEncoder, TextDecoder } = require(`util`);','')
assert 'require(' not in code
(sdk/'swc.mjs').write_text('import {bytes} from "./input.mjs";\nconst module={exports:{}};\n'+code+'\nwasm=(await WebAssembly.instantiate(await bytes("./swc.wasm"),imports)).instance.exports;\nexport const transform=module.exports.transformSync;\n')
(sdk/'swc.wasm').write_bytes(s('wasm_bg.wasm'))
(sdk/'SWC-LICENSE').write_bytes(s('LICENSE'))
r=dep('@rollup-browser','@rollup/browser','4.62.0')
code=r('dist/es/rollup.browser.js').decode()
loader='e=new URL("bindings_wasm_bg.wasm",import.meta.url)'
assert code.count(loader)==1
(sdk/'rollup.mjs').write_text("import {bytes as __psiRead} from './input.mjs';\n"+code.replace(loader,'e=await __psiRead("./rollup.wasm")'))
(sdk/'rollup.wasm').write_bytes(r('dist/es/bindings_wasm_bg.wasm'))
(sdk/'ROLLUP-LICENSE.md').write_bytes(r('LICENSE.md'))
z=dep('jszip','jszip','3.10.1')
(sdk/'jszip.js').write_bytes(z('dist/jszip.min.js'))
(sdk/'JSZIP-LICENSE.md').write_bytes(z('LICENSE.markdown'))
(sdk/'pql').mkdir(exist_ok=True)
for f in (base/'build/psio-js/dist').glob('*.js'): shutil.copy(f,sdk/'pql'/f.name)
assert (sdk/'pql/pql-prepare.js').exists()
for repo,name in [(base,'PSIBASE'),(base/'external/psio','PSIO')]:
    if (repo/'LICENSE').is_file():shutil.copy(repo/'LICENSE',sdk/(name+'-LICENSE'))
def copytree(source,dest,match=lambda f: True):
    for f in sorted(source.rglob('*')):
        if f.is_file() and match(f):
            out=dest/f.relative_to(source)
            out.parent.mkdir(exist_ok=True,parents=True)
            shutil.copyfile(f,out)
tickets=base/'packages/user/Tickets'
out=root/'examples/tickets'
copytree(tickets/'listing',out/'release')
copytree(tickets/'site-settings',out/'release/site')
copytree(tickets/'client-plugin/dist',out/'release',lambda f:f.suffix=='.wasm')
copytree(tickets/'ui/src',out/'src',lambda f:'generated' not in f.parts and f.suffix in ['.ts','.tsx','.css','.graphql'] and '.test.' not in f.name and not f.name.endswith('.d.ts'))
markup=out/'src/markdown.tsx'
markup.write_text(markup.read_text().replace('../../../AppStore/ui/src/lib/markdown','@psibase/markdown'))
shutil.copyfile(tickets/'ui/index.html',out/'index.html')
(out/'schema').mkdir(exist_ok=True)
for f in ['schema.bin','schema.graphql']:shutil.copyfile(tickets/'client-plugin/api'/f,out/'schema'/f)
(out/'pside.json').write_text(json.dumps(dict(name='Tickets',entry='src/main.tsx',queries='src/queries',schema='schema/schema.bin',sdl='schema/schema.graphql',generated='src/generated'),indent=2)+'\n')
