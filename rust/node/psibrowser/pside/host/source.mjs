// Read public, CID-addressed Files data only. The editor's HTTP server has
// already checked its own workspace capability and the request origin. Neither
// a socket path nor a hostname can be selected by the workspace or a project.
import { request } from "node:http";
import { pipeline } from "node:stream/promises";
const prefix = "/local-source";
export function sourcePath(url) {
  const path = url.pathname.slice(prefix.length);
  if (!url.pathname.startsWith(prefix + "/ipfs/") ||
      !/^\/ipfs\/baf(?:yb|kr)ei[a-z2-7]{51}[aeimquy4]$/.test(path)) return;
  if (url.search && !/^\?first=200&after=[a-zA-Z0-9._~%!*'()-]{0,2048}$/.test(url.search)) return;
  return path + url.search;
}
export async function readSource(chain, url, res) {
  const path = sourcePath(url);
  res.setHeader("Content-Type","application/octet-stream");
  res.setHeader("Cache-Control","no-store");
  if (!path || !chain?.socket) {
    res.writeHead(!path ? 400 : 503);
    return res.end();
  }
  const upstream = request({socketPath:chain.socket, path, agent:false,
    headers:{ Host:"ipfs." + chain.host, "Accept-Encoding":"br" }, timeout:30000});
  const stop = () => upstream.destroy();
  res.once("close",stop);
  upstream.once("timeout", () => upstream.destroy(Error("Local Files timed out")));
  try {
    const response = await new Promise((resolve,reject)=>{
      upstream.once("error",reject);
      upstream.once("response",resolve);
      upstream.end();
    });
    if (response.statusCode !== 200) {
      response.destroy();
      res.writeHead(response.statusCode === 404 ? 404 : 502);
      return res.end();
    }
    if (response.headers["content-encoding"]==="br") res.setHeader("Content-Encoding","br");
    await pipeline(response,res);
  } catch {
    if (!res.headersSent) res.writeHead(502);
    res.end();
  } finally { stop(); }
}
