// Disposable HTTPS fixtures, ephemeral WKWebView, no model downloads or keys.
// The mock model does not serve CORS. The default checks availability without generation.
// PSIDE_TEST_APPLE=1 adds one fixed, short on-device request.
import assert from 'node:assert/strict';
import test from 'node:test';
import {clientModule,editorPage,editorChild} from './editor-fixture.mjs';
import {execFile} from 'node:child_process';
import {promisify} from 'node:util';
import {mkdtemp, readFile, rm} from 'node:fs/promises';
import {join} from 'node:path';
import {tmpdir} from 'node:os';
import {fileURLToPath} from 'node:url';
import {createServer} from 'node:http';
import {createServer as https} from 'node:https';
import {connect} from 'node:net';
import {once} from 'node:events';

const run = promisify(execFile);
const dir = fileURLToPath(new URL('.', import.meta.url));

test('local Home alone can use the built-in model bridge', {skip: process.platform !== 'darwin'}, async t => {
  const temp = await mkdtemp(join(tmpdir(), 'pside-tests-'));
  t.after(() => rm(temp, {recursive:true, force:true}));
  const launch = async server => {
    server.listen(0, '127.0.0.1');
    await once(server, 'listening');
    t.after(() => { server.closeAllConnections(); server.close(); });
    return server.address().port;
  };
  const file = name => join(temp, name);
  await run('xcrun', ['swiftc', '-parse-as-library', '-target', 'arm64-apple-macosx14.0',
    '../../../../../packages/user/Ai/apple/Engine.swift', 'Loopback.swift', 'ModelBridge.swift',
    'PsiDELink.swift', 'BridgeTest.swift', '-o', file('check')], {cwd:dir});
  await run('openssl', ['req', '-newkey', 'rsa:2048', '-x509', '-nodes', '-days', '1',
    '-subj', '/CN=*.pside.test', '-keyout', file('key'), '-out', file('cert')]);
  await run('openssl', ['x509','-in',file('cert'),'-outform','der','-out',file('cert.der')]);
  const paths = [];
  const models = await launch(createServer(async (req, res) => {
    assert.equal(req.headers.cookie, undefined);
    assert.equal(req.headers.authorization, undefined);
    paths.push(req.url);
    if (req.url === '/api/ps') {
      res.writeHead(302, {location:'/forbidden'}).end();
    } else if (req.url === '/api/v1/models') {
      res.writeHead(200, {'content-length': 13 << 20}).end(Buffer.alloc(13 << 20));
    } else {
      if (req.method === 'POST') {
        let text = '';
        for await (const chunk of req) text += chunk;
        assert.equal(JSON.parse(text).model, 'fixture');
      }
      res.writeHead(200, {'content-type':'application/json', 'set-cookie':'test=never'});
      res.end(JSON.stringify({ok:true}));
    }
  }));
  const editor = await launch(createServer((req,res)=>{
    res.writeHead(200, {'content-type':'text/html'}).end(req.url==='/untrusted'?editorChild:editorPage);
  }));
  const web = await launch(https({key:await readFile(file('key')), cert:await readFile(file('cert'))}, (req,res) => {
    const page = req.url.split('?')[0];
    if (page === '/favicon.ico') return res.writeHead(404).end();
    if (req.headers.host === 'pside.pside.test') {
      if (page === '/sdk/deps/common-lib.js')
        return res.writeHead(200, {'content-type':'text/javascript'}).end(clientModule);
      return res.writeHead(200, {'content-type':'text/html'}).end('<!doctype html><meta name="pside-host" content="psibase">');
    }
    const top = page === '/';
    const frames = top ? [
      'supervisor.pside.test/host.html?host=frame', 'supervisor.pside.test/outside.html',
      'supervisor.pside.test/other.html', 'example.pside.test/host.html', 'pside.pside.test/',
    ].map(url => '<iframe src="https://' + url + '"></iframe>').join('') : '';
    res.writeHead(200, {'content-type':'text/html'}).end(`<!doctype html>${frames}<script>
      (async()=>{
        const say = result => window.webkit.messageHandlers.observed.postMessage(result);
        const send = msg => window.webkit.messageHandlers.psibaseAI.postMessage(msg);
        try {
          if(location.hostname==='example.pside.test'){
            try { await window.webkit.messageHandlers.psideAssistant.postMessage('ready'); return say('forged ready accepted') }
            catch { say('forged ready blocked') }
          }
          const status = await send({action:'status'});
          if(location.pathname === '/outside.html') {
            const local = (path,body) => send({action:'local',origin:'http://localhost:${models}',path,
              method:body?'POST':'GET',...(body?{body:JSON.stringify(body)}:{})});
            if (!status.error) throw Error('status on network frame');
            const list = await local('/v1/models');
            if (list.status!==200 || !JSON.parse(list.body).ok) throw Error('models');
            const chat = await local('/v1/chat/completions', {model:'fixture',messages:[{role:'user',content:'example'}]});
            if (!JSON.parse(chat.body).ok) throw Error('chat');
            if (!(await local('/api/ps')).error) throw Error('redirect');
            if (!(await local('/api/v1/models')).error) throw Error('oversize');
            say('outside');
          } else if(location.pathname==='/host.html' && location.hostname==='supervisor.pside.test'){
            if (typeof status.available !== 'boolean') throw Error('missing status');
            if (${process.env.PSIDE_TEST_APPLE==='1'}) {
              if (!status.available) throw Error('Apple model unavailable');
              const response = await send({action:'infer', input:{model:'apple-on-device',
                 messages:[{role:'user',content:'What is two plus two? Answer with just the number.'}], max_tokens:48}});
              if (!response.reply?.choices?.[0]?.message?.content?.trim()) throw Error('empty Apple reply');
              say('apple inference');
            } else say(status.available?'apple available':'apple unavailable');
          } else {
            if (!status.error) throw Error('untrusted frame');
            say(window===top?'home':location.hostname==='example.pside.test'?'sibling':'wrong-frame');
          }
        } catch(error){ say('failed '+location.pathname+' '+error.message); }
      })();
    </script>`);
  }));
  const proxy = createServer();
  const sockets = new Set();
  proxy.on('connect', (req, client, head) => {
    if (!/^(home|supervisor|example|pside)\.pside\.test:443$/.test(req.url)) return client.destroy();
    const relay = connect(web, '127.0.0.1', () => {
      client.write('HTTP/1.1 200 Connection established\r\n\r\n');
      if (head.length) relay.write(head);
      client.pipe(relay).pipe(client);
    });
    for (const sock of [client, relay]) {
      sockets.add(sock);
      sock.on('error', () => sock.destroy());
      sock.on('close', () => sockets.delete(sock));
    }
  });
  const port = await launch(proxy);
  t.after(() => {for(const s of sockets) s.destroy();});
  const {stdout} = await run(file('check'), [String(port),file('cert.der'),String(editor)], {timeout:105000});
  assert.deepEqual(paths, ['/v1/models','/v1/chat/completions','/api/ps','/api/v1/models']);
  t.diagnostic(stdout.trim());
});
