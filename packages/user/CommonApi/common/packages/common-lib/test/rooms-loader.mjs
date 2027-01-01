// Node's test runner needs the same TypeScript resolution as the SDK bundler.
import { registerHooks, stripTypeScriptTypes } from 'node:module'
import { readFileSync } from 'node:fs'
const psio = new URL(
  '../../../../../../../external/psio/js/src/',
  import.meta.url,
).href
registerHooks({
  resolve(spec, context, next) {
    if (
      context.parentURL?.startsWith(psio) &&
      spec.startsWith('./') &&
      spec.endsWith('.js')
    )
      return next(spec.slice(0, -3) + '.ts', context)
    return next(spec, context)
  },
  load(url, context, next) {
    if (!url.startsWith(psio) || !url.endsWith('.ts')) return next(url, context)
    const source = stripTypeScriptTypes(readFileSync(new URL(url), 'utf8'), {
      mode: 'transform',
    })
    return { format: 'module', shortCircuit: true, source }
  },
})
