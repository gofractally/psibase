// The reference page. No framework, no build step, no request: the model is
// window.SERVICE_DOCS, written by md_to_model.py (tokens.docs.js).
(function () {
  'use strict';
  const D = window.SERVICE_DOCS;
  const $ = (id) => document.getElementById(id);
  if (!D) {
    $('main').textContent = 'The data file (tokens.docs.js) did not load. Run md_to_model.py beside this page.';
    return;
  }
  const M = D.members;
  const byId = new Map(M.map((m) => [m.id, m]));
  const groupById = new Map(D.groups.map((g) => [g.id, g]));
  const KIND = {
    'action': 'action', 'ui-event': 'UI event', 'history-event': 'history event', 'merkle-event': 'merkle event',
    'query-field': 'query field', 'query-action': 'query-service action', 'table': 'table', 'type': 'type',
    'constant': 'constants', 'plugin-method': 'plugin method', 'plugin-event': 'plugin event', 'error': 'error',
    'concept': 'concept', 'tutorial-step': 'tutorial', 'indexer': 'indexer', 'dependency': 'dependencies',
    'note': 'note', 'open-question': 'open questions', 'planned': 'planned, not built',
  };
  const esc = (s) => String(s).replace(/[&<>"]/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;' }[c]));
  const el = (tag, cls, html) => {
    const e = document.createElement(tag);
    if (cls) e.className = cls;
    if (html != null) e.innerHTML = html;
    return e;
  };
  const chips = (ids) => '<div class="chips">' + ids.map((i) => {
    const t = byId.get(i);
    return t ? `<a class="ref${t.kind === 'type' ? ' t' : ''}" href="#${i}">${esc(t.name)}</a>` : '';
  }).join('') + '</div>';

  // ---------------------------------------------------------------- rows
  function sigHtml(m, full) {
    if (m.signatureHtml) {
      const s = m.signatureHtml;
      const i = s.indexOf('(');
      return i > 0 ? `<b>${s.slice(0, i)}</b>${s.slice(i)}` : `<b>${s}</b>`;
    }
    if (m.kind === 'error') return `<b>"${esc(m.name)}"</b>`;
    const num = m.number ? `<span class="num">${m.number}</span>` : '';
    return `${num}<b>${esc(m.name)}</b>`;
  }
  function rowHtml(m, g, mixed) {
    const words = !m.signatureHtml && /^(concept|tutorial-step|open-question|planned|note|dependency|indexer|error)$/.test(m.kind);
    const badge = mixed ? `<span class="badge">${KIND[m.kind]}</span>` : '';
    let h = `<span class="sig${words ? ' words' : ''}">${sigHtml(m)}${badge}</span>`;
    for (const c of g.cols) h += `<span class="x">${(m.extra && m.extra[c]) || ''}</span>`;
    h += `<span class="brief">${m.briefHtml || ''}</span>`;
    return h;
  }
  // A table of arguments or fields. A row of the document that describes two fields
  // (`volume_hi`, `volume_lo`) is drawn as two rows, each with its type, and one meaning.
  function tableOf(rows, first) {
    const hasType = rows.some((r) => r.types && r.types.some(Boolean));
    const hasValue = rows.some((r) => r.value);
    let h = `<div class="tw"><table class="ft"><thead><tr><th>${first}</th>${hasType ? '<th>Type</th>' : ''}${hasValue ? '<th>Value</th>' : ''}<th>Meaning</th></tr></thead><tbody>`;
    for (const r of rows) {
      const n = r.names.length;
      r.names.forEach((name, i) => {
        h += `<tr${r.undescribed ? ' class="und"' : ''}><td><code>${esc(name)}</code></td>`;
        if (hasType) {
          const t = r.typesHtml && r.typesHtml[i];
          const was = r.differs && r.differs[name];
          h += `<td class="ty">${t ? `<code>${t}</code>` : ''}${was ? ` <span class="badge warn" title="The document states ${esc(was)}; the declared schema has ${esc(r.types[i])}">document: ${esc(was)}</span>` : ''}${r.undeclared && r.undeclared.includes(name) ? '<span class="badge warn" title="The declared schema has no field of this name">not declared</span>' : ''}</td>`;
        }
        if (hasValue) h += i === 0 ? `<td${n > 1 ? ` rowspan="${n}"` : ''}>${r.value ? `<code>${esc(r.value)}</code>` : ''}</td>` : '';
        if (i === 0) {
          const none = r.undescribed ? `<span class="nodesc">${r.inText ? 'Named in the text of this entry; no description of its own.' : 'Declared; the document does not describe it.'}</span>` : '';
          h += `<td${n > 1 ? ` rowspan="${n}"` : ''}>${r.meaning || none}</td>`;
        }
        h += '</tr>';
      });
    }
    return h + '</tbody></table></div>';
  }
  function declaredHtml(m) {
    const d = m.declared;
    if (!d) return '';
    const keys = d.keys.map((k, i) => `${i === 0 ? 'primary' : 'secondary ' + i}: ${k.length ? '(' + k.map((x) => `<code>${esc(x)}</code>`).join(', ') + ')' : 'none (a single row)'}`).join('; ');
    return `<p class="cap">Declared in the built package: table ${d.number} of the <code>${esc(d.database)}</code> database, rows of <code>${esc(d.row)}</code>. Keys, ${keys}.</p>`;
  }
  function detailHtml(m) {
    let h = `<div class="meta"><span>${KIND[m.kind]}</span><a href="#${m.id}" title="Link to this entry">#${esc(m.id)}</a></div>`;
    if (m.signatureHtml) h += `<div class="full">${sigHtml(m)}${m.signatureSynth ? ' <span class="badge">fields, from the table below</span>' : ''}</div>`;
    h += m.body || '';
    const secs = m.sections || [];
    const has = (k) => secs.some((s) => s.key === k);
    const argsTable = m.args ? tableOf(m.args, 'Argument') + (m.returnsHtml ? `<p class="cap">Returns <code>${m.returnsHtml}</code></p>` : '') : '';
    const fsec = secs.find((s) => s.key === 'fields');
    const fieldsTable = m.fields ? declaredHtml(m) + tableOf(m.fields, fsec ? fsec.label.replace(/s$/, '') : /^(plugin-event|table|ui-event|history-event|merkle-event)$/.test(m.kind) ? 'Field' : 'Member') : '';
    if (m.args && !has('args')) h += `<h4>Arguments</h4>${argsTable}`;
    if (!m.args && m.returnsHtml) h += `<p class="cap">Returns <code>${m.returnsHtml}</code></p>`;
    if (!m.fields && m.declared) h += declaredHtml(m);
    if (m.fields && !has('fields') && !(m.kind === 'plugin-event')) h += `<h4>${m.kind === 'type' ? 'Members' : 'Fields'}</h4>${fieldsTable}`;
    if (m.kind === 'plugin-event' && m.fields) h += `<h4>Fields</h4>${fieldsTable}`;
    for (const s of secs) {
      h += `<h4>${esc(s.label)}</h4>`;
      if (s.key === 'args') h += argsTable;
      if (s.key === 'fields') h += fieldsTable;
      h += s.html;
      if (s.key === 'emits' && m.emits && m.emits.length) h += '<p class="cap">The events, as links:</p>' + chips(m.emits);
      if (s.key === 'emittedBy') h += emittedBy(m, true);
    }
    if (m.emits && m.emits.length && !has('emits')) {
      h += `<h4>Emits</h4>${m.emitsAs ? `<p class="cap">As ${chips([m.emitsAs]).replace(/<\/?div[^>]*>/g, '')}:</p>` : ''}${chips(m.emits)}`;
    }
    if (!has('emittedBy') && (m.emittedBy || m.emittedByStatedOnly)) h += `<h4>Emitted by</h4>${emittedBy(m, false)}`;
    if (m.keptAs) h += `<h4>Also kept as</h4>${chips([m.keptAs])}`;
    if (m.keptFrom) h += `<h4>Kept from the UI event</h4>${chips(m.keptFrom)}`;
    if (m.indexer) h += `<h4>Consumed by</h4>${chips([m.indexer])}`;
    if (m.kind === 'error') {
      h += `<h4>Said by</h4><p>${m.saidBy}</p>`;
      if (m.refusedIn) h += `<h4>Entries whose "Refused when" has these words</h4>${chips(m.refusedIn)}`;
    }
    if (m.source) h += `<h4>Source</h4><p class="src">${m.source}</p>`;
    return h;
  }
  function emittedBy(m, withSection) {
    let h = '';
    if (m.emittedBy && m.emittedBy.length) {
      h += `<p class="cap">${withSection ? 'From the "Emits" of each entry:' : 'From the "Emits" of each entry:'}</p>${chips(m.emittedBy)}`;
    }
    if (m.emittedByStatedOnly) {
      h += `<p class="cap">Named above, but their own "Emits" does not list this event:</p>${chips(m.emittedByStatedOnly)}`;
    }
    return h;
  }

  function setOpen(node, open) {
    const d = node.querySelector(':scope > .detail');
    const row = node.querySelector(':scope > .row');
    if (open && !d.dataset.done) {
      d.innerHTML = detailHtml(byId.get(node.id));
      d.dataset.done = '1';
    }
    d.hidden = !open;
    node.classList.toggle('open', open);
    row.setAttribute('aria-expanded', open ? 'true' : 'false');
  }

  // ---------------------------------------------------------------- tabs
  const main = $('main');
  const tabsNav = $('tabs');
  const tabEls = new Map();

  function intro(title, html, open) {
    return `<details class="intro"${open ? ' open' : ''}><summary>${esc(title)}</summary><div class="prose">${html}</div></details>`;
  }
  function groupEl(g) {
    const kinds = new Set(g.members.map((i) => byId.get(i).kind));
    const mixed = kinds.size > 1;
    const sec = el('section', 'group' + (g.cols.length ? ' cols c' + g.cols.length : ''));
    sec.id = g.id;
    let h = `<header><h3>${esc(g.title)}</h3><span class="n">${g.members.length}</span>` +
      (g.members.length > 1 ? '<span class="ops"><button type="button" data-op="open">Expand all</button><button type="button" data-op="close">Collapse all</button></span>' : '') +
      '</header>';
    if (g.intro) h += intro('About this part: conventions and background', g.intro, false);
    if (g.cols.length && g.members.length) {
      h += `<div class="colhead"><span>Signature</span>${g.cols.map((c) => `<span>${esc(c)}</span>`).join('')}<span>In one line</span></div>`;
    }
    if (g.members.length > 8) {
      h = h.replace('</header>', '</header><div class="names" aria-label="All names of this part">' +
        g.members.map((i) => `<a href="#${i}">${esc(byId.get(i).names && byId.get(i).names.length ? byId.get(i).names[0] : byId.get(i).name)}</a>`).join(' ') + '</div>');
    }
    sec.innerHTML = h;
    for (const id of g.members) {
      const m = byId.get(id);
      const node = el('div', 'm');
      node.id = id;
      node.dataset.kind = m.kind;
      const row = el('div', 'row', rowHtml(m, g, mixed));
      row.setAttribute('role', 'button');
      row.tabIndex = 0;
      row.setAttribute('aria-expanded', 'false');
      const d = el('div', 'detail');
      d.hidden = true;
      node.append(row, d);
      sec.append(node);
      if (g.open) setOpen(node, true);
    }
    return sec;
  }

  function buildTabs() {
    for (const t of D.tabs) {
      const a = el('a', null, esc(t.title));
      a.href = '#tab-' + t.id;
      a.id = 'tabbtn-' + t.id;
      a.setAttribute('role', 'tab');
      tabsNav.append(a);
      const sec = el('section', 'tab');
      sec.id = 'tab-' + t.id;
      sec.hidden = true;
      sec.setAttribute('role', 'tabpanel');
      const groups = t.groups.map((i) => groupById.get(i));
      let h = `<h2>${esc(t.title)}</h2>`;
      if (t.id === 'schema') { sec.innerHTML = h; main.append(sec); tabEls.set(t.id, sec); buildSchemaTab(sec); continue; }
      if (t.id === 'overview') h += overviewHtml();
      if (t.id === 'transactions' && D.service.publicIntro) h += `<div class="prose">${D.service.publicIntro}</div>`;
      if (groups.length > 1) {
        h += '<div class="jump">' + groups.map((g) => `<a href="#${g.id}">${esc(g.title)}<span class="n">${g.members.length}</span></a>`).join('') + '</div>';
      }
      for (const i of t.intro) h += intro(i.title ? 'Background: ' + i.title : 'About this chapter', i.html, t.id === 'open');
      sec.innerHTML = h;
      for (const g of groups) sec.append(groupEl(g));
      if (t.id === 'apps') sec.append(typesUsed(groups));
      if (t.id === 'deps' && D.supplied) sec.append(suppliedEl());
      if (t.id === 'overview') sec.querySelector('.diagram').append(diagram());
      main.append(sec);
      tabEls.set(t.id, sec);
    }
  }
  function typesUsed(groups) {
    const ids = [];
    for (const g of groups) {
      for (const i of g.members) {
        const m = byId.get(i);
        const html = (m.signatureHtml || '') + (m.args || []).map((a) => (a.typesHtml || []).join(' ')).join(' ');
        for (const x of html.matchAll(/href="#([^"]+)"/g)) if (!ids.includes(x[1])) ids.push(x[1]);
      }
    }
    const sec = el('section', 'group');
    sec.innerHTML = `<header><h3>Types these methods use</h3><span class="n">${ids.length}</span></header>` +
      '<div class="tw"><table><thead><tr><th>Type</th><th>In one line</th></tr></thead><tbody>' +
      ids.map((i) => { const t = byId.get(i); return `<tr><td><a class="ref t" href="#${i}"><code>${esc(t.name)}</code></a></td><td>${t.briefHtml}</td></tr>`; }).join('') +
      '</tbody></table></div>';
    return sec;
  }
  function overviewHtml() {
    const s = D.service;
    let h = `<div class="prose">${s.overview}</div>`;
    h += '<h3>How it fits together</h3><p class="cap">Generated from the entries: which actions write each table, the UI events each action emits, the events the node\'s indexers keep, and the services called. Point at a box to see its lines; click to open its entry.</p>';
    h += '<div class="legend"><span><i class="w"></i>writes the table</span><span><i></i>emits</span><span><i class="k"></i>kept by an indexer</span></div>';
    h += '<div class="diagram"></div>';
    h += '<h3>The faces of the service</h3><div class="tw"><table class="facecount"><thead><tr><th>Part</th><th>Entries</th><th>What is there</th></tr></thead><tbody>';
    for (const t of D.tabs) {
      const gs = t.groups.map((i) => groupById.get(i));
      const n = gs.reduce((a, g) => a + g.members.length, 0);
      if (!gs.length || t.id === 'overview') continue;
      h += `<tr><td><a href="#tab-${t.id}">${esc(t.title)}</a></td><td>${n}</td><td>${gs.map((g) => `<a href="#${g.id}">${esc(g.title)}</a> (${g.members.length})`).join(', ')}</td></tr>`;
    }
    h += '</tbody></table></div>';
    h += intro('About this document', s.preface + `<p class="cap">Generated from <code>${esc(s.document)}</code>.</p>`, false);
    return h;
  }

  function showTab(id) {
    if (!tabEls.has(id)) id = HOME;
    for (const [k, sec] of tabEls) sec.hidden = k !== id;
    for (const a of tabsNav.children) a.setAttribute('aria-selected', a.id === 'tabbtn-' + id ? 'true' : 'false');
    const on = $('tabbtn-' + id);
    if (on && on.scrollIntoView) on.scrollIntoView({ block: 'nearest', inline: 'nearest' });
    return id;
  }

  function route() {
    let h = '';
    try { h = decodeURIComponent(location.hash.slice(1)); } catch (e) { h = location.hash.slice(1); }
    if (D.anchors[h]) h = D.anchors[h];
    document.body.classList.remove('menu');
    $('menu').setAttribute('aria-expanded', 'false');
    for (const x of document.querySelectorAll('.m.hit')) x.classList.remove('hit');
    if (!h) { showTab(HOME); return; }
    if (h.startsWith('tab-')) { showTab(h.slice(4)); window.scrollTo(0, 0); return; }
    if (h.startsWith('s-') && schemaRoute(h)) return;
    const g = groupById.get(h);
    if (g) { showTab(g.tab); $(h).scrollIntoView({ block: 'start' }); return; }
    const m = byId.get(h);
    if (m) {
      showTab(m.face);
      const node = $(h);
      setOpen(node, true);
      node.classList.add('hit');
      node.scrollIntoView({ block: 'start' });
      return;
    }
    const any = document.getElementById(h), tab = any && any.closest('.tab');
    if (tab) { showTab(tab.id.slice(4)); any.scrollIntoView({ block: 'start' }); return; }
    showTab(HOME);
  }

  // ---------------------------------------------------------------- the schema tab
  // The interface as GraphQL schema documents (D.schemas, from the .graphql files the converter
  // wrote): drawn as their text, each definition folding to its signature and first sentence.
  const SCH = D.schemas || [];
  const HOME = SCH.length ? 'schema' : 'overview';
  const schById = new Map(SCH.map((s) => [s.id, s]));
  const BUILTIN = new Set(['Int', 'Float', 'String', 'Boolean', 'ID']);
  const ROOTS = new Set(['Query', 'Mutation', 'Subscription']);
  let schemaTab = null, schemaShown = null;
  const sid = (s, name) => `s-${s.id}-${name}`;
  function typeHtml(s, t) {
    return esc(t).replace(/[A-Za-z_]\w*/g, (n) => (s.typeSet.has(n) ? `<a class="ty" href="#${sid(s, n)}">${n}</a>` : BUILTIN.has(n) ? `<span class="ty">${n}</span>` : n));
  }
  function argsHtml(s, f, broken) {
    if (!f.args || !f.args.length) return '';
    const parts = f.args.map((a) => `<span class="an">${esc(a.name)}</span>: ${typeHtml(s, a.type)}`);
    return broken ? '(<br>' + parts.map((p) => '&nbsp;&nbsp;&nbsp;&nbsp;' + p).join('<br>') + '<br>&nbsp;&nbsp;)' : '(' + parts.join(', ') + ')';
  }
  function dirValue(v) {
    if (Array.isArray(v)) return v.length === 2 && v[0] === 'enum' ? esc(v[1]) : '[' + v.map(dirValue).join(', ') + ']';
    return typeof v === 'string' ? `<span class="st">${esc(JSON.stringify(v))}</span>` : esc(String(v));
  }
  function dirsHtml(ds) {
    return (ds || []).map((x) => `<div class="dr"><span class="dn">@${esc(x.name)}</span>${Object.keys(x.args).length ? '(' + Object.entries(x.args).map(([k, v]) => `<span class="an">${esc(k)}</span>: ${dirValue(v)}`).join(', ') + ')' : ''}</div>`).join('');
  }
  const dirOf = (e, name) => (e.directives || []).find((x) => x.name === name);
  function sourceBadge(f) {
    const x = dirOf(f, 'source');
    if (!x) return '';
    const k = x.args.kind, label = k === 'resolved' ? `resolved: ${x.args.app}.${x.args.method}` : k;
    return `<span class="src-k k-${esc(k.replace(/ /g, '-'))}" title="${esc(x.args.from || '')}${x.args.where ? ' (' + esc(x.args.where) + ')' : ''}">${esc(label)}</span>`;
  }
  const summaryHtml = (e) => (e.desc ? `<span class="sum">${e.desc.summary}</span>` : '<span class="sum none">no description</span>');
  function names(s, root, list) {
    return list.map((n) => (s.fieldSet.has(root + '.' + n) ? `<a class="ref" href="#${sid(s, root + '.' + n)}">${esc(n)}</a>` : esc(n))).join(', ');
  }
  function trailersHtml(s, e) {
    const t = (e.desc && e.desc.trailers) || [];
    if (!t.length) return '';
    let h = '<dl class="tr">';
    for (const [k, v] of t) {
      let dd = esc(v);
      const em = dirOf(e, 'emits'), by = dirOf(e, 'emittedBy');
      if (k === 'Emits' && em && em.args.events.length) dd = names(s, 'Subscription', em.args.events);
      else if (k === 'Emitted by' && by) dd = names(s, 'Mutation', by.args.actions);
      else if (k === 'Refused when') dd = esc(v).replace(/&quot;([^&]+(?:&(?!quot;)[^&]*)*)&quot;/g, '<q>$1</q>');
      else dd = esc(v).replace(/`([^`]+)`/g, '<code>$1</code>').replace(/\*\*(.+?)\*\*/g, '<strong>$1</strong>');
      h += `<dt>${esc(k)}</dt><dd>${dd}</dd>`;
    }
    return h + '</dl>';
  }
  function fieldBody(s, d, f) {
    let h = '';
    if (f.desc) h += `<div class="prose">${f.desc.html}</div>`;
    if (f.args && f.args.length) {
      h += '<h4>Arguments</h4><dl class="ar">' + f.args.map((a) => `<dt><span class="an">${esc(a.name)}</span>: ${typeHtml(s, a.type)}</dt><dd>${a.desc ? a.desc.html : '<span class="nodesc">no description</span>'}</dd>`).join('') + '</dl>';
    }
    h += trailersHtml(s, f);
    if (f.directives && f.directives.length) h += `<details class="dirs"><summary>As directives (the same facts, as data)</summary>${dirsHtml(f.directives)}</details>`;
    const m = f.member && byId.get(f.member);
    if (m) h += `<details class="entry"><summary>The reference entry of <code>${esc(m.name)}</code>: effects, conditions of each refusal, source</summary><div class="detail">${detailHtml(m)}</div></details>`;
    return h;
  }
  function typeBody(s, d) {
    let h = '';
    if (d.desc) h += `<div class="prose">${d.desc.html}</div>${trailersHtml(s, d)}`;
    if (d.fields) {
      h += '<div class="tf">' + d.fields.map((f) => `<div class="f" id="${sid(s, d.name + '.' + f.name)}"><div class="sg"><span class="fn">${esc(f.name)}</span>${argsHtml(s, f)}: ${typeHtml(s, f.type)}${sourceBadge(f)}</div>` +
        `<div class="fd">${f.desc ? f.desc.html : '<span class="nodesc">no description</span>'}${trailersHtml(s, f)}</div></div>`).join('') + '</div>';
    }
    if (d.kind === 'directive') h += `<p class="cap">May be written on: ${d.on.map(esc).join(', ')}</p>`;
    const m = d.member && byId.get(d.member);
    if (m) h += `<p class="cap">In the reference: <a class="ref${m.kind === 'type' ? ' t' : ''}" href="#${m.id}">${esc(m.name)}</a></p>`;
    return h;
  }
  function headLine(s, d) {
    if (d.kind === 'directive') return `<span class="kw">directive</span> <span class="dn">@${esc(d.name)}</span>(${d.args.map((a) => `<span class="an">${esc(a.name)}</span>: ${typeHtml(s, a.type)}`).join(', ')})`;
    const n = d.fields ? ` <span class="cm">{ ${d.fields.length} ${d.fields.length === 1 ? 'field' : 'fields'} }</span>` : '';
    const ds = (d.directives || []).map((x) => ` <span class="dn">@${esc(x.name)}</span>${x.name === 'wire' ? `(<span class="st">"${esc(x.args.type)}"</span>)` : ''}`).join('');
    return `<span class="kw">${esc(d.kind)}</span> <span class="tn">${esc(d.name)}</span>${ds}${n}`;
  }
  function foldEl(id, head, sum, body) {
    const node = el('div', 'sd');
    node.id = id;
    const row = el('div', 'srow', `<span class="tw-i" aria-hidden="true"></span><span class="sg">${head}</span>${sum}`);
    row.setAttribute('role', 'button');
    row.tabIndex = 0;
    row.setAttribute('aria-expanded', 'false');
    const b = el('div', 'sbody');
    b.hidden = true;
    node.append(row, b);
    node._body = body;
    return node;
  }
  function setFold(node, open) {
    const b = node.querySelector(':scope > .sbody');
    if (open && !b.dataset.done) { b.innerHTML = node._body(); b.dataset.done = '1'; }
    b.hidden = !open;
    node.classList.toggle('open', open);
    node.querySelector(':scope > .srow').setAttribute('aria-expanded', open ? 'true' : 'false');
  }
  function schemaEl(s) {
    s.typeSet = new Set(s.types);
    s.fieldSet = new Set(s.defs.flatMap((d) => (d.fields || []).map((f) => d.name + '.' + f.name)));
    const box = el('div', 'schema');
    box.id = 'schema-' + s.id;
    const c = s.counts || {};
    let h = `<p class="lead">${s.lead}</p>`;
    h += `<details class="intro"><summary>About this document: what it is made from, and how to read it</summary><div class="prose">${s.note ? s.note.html : ''}` +
      `<p class="cap">${Object.entries(c).map(([k, v]) => `${v} ${esc(k)}`).join(', ')}. Descriptions: ${(s.descriptions || {}).source || 0} from the source's doc comments, ${(s.descriptions || {}).document || 0} from the document, ${(s.descriptions || {}).generator || 0} the generator's own.</p></div></details>`;
    h += '<div class="jump">' + s.defs.filter((d) => ROOTS.has(d.name)).map((d) => `<a href="#${sid(s, d.name)}">${d.name}<span class="n">${d.fields.length}</span></a>`).join('') +
      `<a href="#${sid(s, 'types')}">Types, inputs, scalars<span class="n">${s.defs.filter((d) => !ROOTS.has(d.name) && d.kind !== 'directive').length}</span></a>` +
      `<a href="#${sid(s, 'directives')}">Directives<span class="n">${s.defs.filter((d) => d.kind === 'directive').length}</span></a></div>`;
    box.innerHTML = h;
    let marked = { types: false, directives: false };
    for (const d of s.defs) {
      if (ROOTS.has(d.name)) {
        const sec = el('section', 'sroot');
        sec.id = sid(s, d.name);
        sec.innerHTML = `<header><div class="sg"><span class="kw">type</span> <span class="tn">${d.name}</span> {</div><span class="ops"><button type="button" data-sop="open">Expand all</button><button type="button" data-sop="close">Collapse all</button></span></header>` +
          (d.desc ? `<div class="rootd">${d.desc.html}</div>` : '');
        for (const f of d.fields) {
          const long = f.args.length > 3;
          sec.append(foldEl(sid(s, d.name + '.' + f.name), `<span class="fn">${esc(f.name)}</span>${argsHtml(s, f)}: ${typeHtml(s, f.type)}`, summaryHtml(f), () => fieldBody(s, d, f)));
        }
        sec.append(el('div', 'sg close', '}'));
        box.append(sec);
        continue;
      }
      const which = d.kind === 'directive' ? 'directives' : 'types';
      if (!marked[which]) {
        marked[which] = true;
        const hd = el('h3', 'sh', which === 'types' ? 'Types, inputs and scalars' : 'Directives');
        hd.id = sid(s, which);
        box.append(hd);
      }
      box.append(foldEl(sid(s, d.kind === 'directive' ? '@' + d.name : d.name), headLine(s, d), summaryHtml(d), () => typeBody(s, d)));
    }
    return box;
  }
  function showSchema(id) {
    if (!schById.has(id)) id = SCH[0].id;
    schemaShown = id;
    for (const s of SCH) {
      document.getElementById('schema-' + s.id).hidden = s.id !== id;
      document.getElementById('sw-' + s.id).setAttribute('aria-pressed', s.id === id ? 'true' : 'false');
    }
    document.getElementById('sfile').textContent = schById.get(id).file;
  }
  function buildSchemaTab(sec) {
    schemaTab = sec;
    if (!SCH.length) { sec.append(el('p', 'cap', 'No schema document was generated.')); return; }
    const bar = el('div', 'sbar');
    bar.innerHTML = '<div class="sw" role="group" aria-label="Which schema">' + SCH.map((s) => `<button type="button" id="sw-${s.id}" data-schema="${s.id}">${esc(s.title)}</button>`).join('') + '</div>' +
      '<div class="sact"><code id="sfile"></code><button type="button" id="scopy">Copy schema</button><button type="button" id="sdown">Download .graphql</button><span id="sdone" role="status"></span></div>';
    sec.append(bar);
    for (const s of SCH) sec.append(schemaEl(s));
    showSchema(SCH[0].id);
    sec.addEventListener('click', (ev) => {
      const sw = ev.target.closest('button[data-schema]');
      if (sw) { showSchema(sw.dataset.schema); history.replaceState(null, '', '#s-' + sw.dataset.schema); return; }
      const op = ev.target.closest('button[data-sop]');
      if (op) { for (const n of op.closest('.sroot').querySelectorAll(':scope > .sd')) setFold(n, op.dataset.sop === 'open'); return; }
      if (ev.target.id === 'scopy') { copyText(schById.get(schemaShown).text); return; }
      if (ev.target.id === 'sdown') {
        const s = schById.get(schemaShown);
        const a = document.createElement('a');
        a.href = URL.createObjectURL(new Blob([s.text], { type: 'application/graphql' }));
        a.download = s.file;
        document.body.append(a);
        a.click();
        a.remove();
        said('Saved as ' + s.file);
        return;
      }
      if (ev.target.closest('a')) return;
      const row = ev.target.closest('.srow');
      if (row && !window.getSelection().toString()) {
        const node = row.parentNode, open = !node.classList.contains('open');
        setFold(node, open);
        if (open) history.replaceState(null, '', '#' + node.id);
      }
    });
    sec.addEventListener('keydown', (ev) => {
      if ((ev.key === 'Enter' || ev.key === ' ') && ev.target.classList && ev.target.classList.contains('srow')) { ev.target.click(); ev.preventDefault(); }
    });
  }
  function said(text) {
    const o = document.getElementById('sdone');
    o.textContent = text;
    setTimeout(() => { if (o.textContent === text) o.textContent = ''; }, 2500);
  }
  function copyText(text) {
    const done = () => said('Copied');
    const old = () => {
      const ta = document.createElement('textarea');
      ta.value = text;
      ta.style.cssText = 'position:fixed;left:-9999px;top:0';
      document.body.append(ta);
      ta.select();
      let ok = false;
      try { ok = document.execCommand('copy'); } catch (e) { ok = false; }
      ta.remove();
      window.__copied = text;      // what was handed to the clipboard, for a test that cannot read it
      said(ok ? 'Copied' : 'Could not copy: use Download');
    };
    window.__copied = text;
    if (navigator.clipboard && window.isSecureContext) navigator.clipboard.writeText(text).then(done, old); else old();
  }
  // #s-<schema>, #s-<schema>-<Type>, #s-<schema>-<Type>.<field>
  function schemaRoute(h) {
    const s = SCH.filter((x) => h === 's-' + x.id || h.startsWith('s-' + x.id + '-')).sort((a, b) => b.id.length - a.id.length)[0];
    if (!s) return false;
    showTab('schema');
    showSchema(s.id);
    if (h === 's-' + s.id) { window.scrollTo(0, 0); return true; }
    let node = document.getElementById(h);
    if (!node) {
      // a field of a type that is still folded: open the type, which draws its fields
      const name = h.slice(('s-' + s.id + '-').length), dot = name.indexOf('.');
      const parent = dot > 0 && document.getElementById(sid(s, name.slice(0, dot)));
      if (parent && parent.classList.contains('sd')) { setFold(parent, true); node = document.getElementById(h); }
    }
    if (!node) return true;
    if (node.classList.contains('sd')) setFold(node, true);
    const fold = node.closest('.sd');
    if (fold && fold !== node) setFold(fold, true);
    for (const x of document.querySelectorAll('.hit')) x.classList.remove('hit');
    node.classList.add('hit');
    node.scrollIntoView({ block: 'start' });
    return true;
  }
  function suppliedEl() {
    const sec = el('section', 'group');
    sec.id = 'group-supplied';
    const cs = SCH.find((s) => /client/.test(s.id));
    const link = (f) => (cs ? `<a class="ref" href="#${sid(cs, f)}"><code>${esc(f)}</code></a>` : `<code>${esc(f)}</code>`);
    sec.innerHTML = `<header><h3>What other apps' client plugins supply</h3><span class="n">${D.supplied.length}</span></header>` +
      '<p class="cap">Every call the client plugin makes to another app\'s plugin, and the fields of its results whose value is that app\'s answer (in the client plugin\'s schema: <code>Source: resolved from app.method</code>). Established by reading the code; the place of each call is given.</p>' +
      '<div class="tw"><table><thead><tr><th>App and method</th><th>What for</th><th>Fields it supplies</th><th>Where</th></tr></thead><tbody>' +
      D.supplied.map((r) => `<tr><td><code>${esc(r.app)}.${esc(r.method)}</code></td><td>${r.why.map(esc).join(' ')}</td><td>${r.fields.length ? r.fields.map(link).join(', ') : '<span class="nodesc">none: a command, or its answer is not put in a field</span>'}</td><td>${r.where.map((w) => `<code>${esc(w)}</code>`).join(' ')}</td></tr>`).join('') +
      '</tbody></table></div>' + (D.contacts ? `<p class="cap"><strong>Contacts.</strong> ${esc(D.contacts)}</p>` : '');
    return sec;
  }

  // ---------------------------------------------------------------- diagram
  function diagram() {
    const NS = 'http://www.w3.org/2000/svg';
    const tables = M.filter((m) => m.kind === 'table' && m.domain === 'service');
    const uis = M.filter((m) => m.kind === 'ui-event');
    const hist = M.filter((m) => m.kind === 'history-event');
    const merk = M.filter((m) => m.kind === 'merkle-event');
    const actIds = new Set();
    tables.forEach((t) => (t.writers || []).forEach((a) => actIds.add(a)));
    M.filter((m) => m.kind === 'action' && (m.emits || []).length).forEach((a) => actIds.add(a.id));
    const acts = M.filter((m) => actIds.has(m.id));
    const rh = 19, top = 50;
    const H = Math.max(acts.length, uis.length, tables.length) * rh;
    const X = { t: 26, tw: 124, a: 262, aw: 124, e: 498, ew: 124, i: 742, iw: 200 };
    const W = 980;
    const pos = new Map();
    let out = '';
    const node = (m, x, y, w, cls) => {
      pos.set(m.id, { x, y, w });
      return `<a href="#${m.id}"><g class="nd" data-id="${m.id}"><title>${esc(m.brief || m.name)}</title><rect class="n ${cls || ''}" x="${x}" y="${y - 8}" width="${w}" height="16" rx="3"/><text x="${x + 6}" y="${y + 4}">${esc(m.name)}</text></g></a>`;
    };
    const col = (list, x, w) => list.map((m, i) => node(m, x, (top + (i + 0.5) * H / list.length), w)).join('');
    let nodes = col(tables, X.t, X.tw) + col(acts, X.a, X.aw) + col(uis, X.e, X.ew);
    // indexers
    const sqlY = top + 30, sqlH = 34 + hist.length * 22;
    const mkY = Math.max(sqlY + sqlH + 40, top + H * 0.62), mkH = 34 + merk.length * 22;
    const box = (id, y, h, label, sub) => `<rect class="box" x="${X.i}" y="${y}" width="${X.iw}" height="${h}" rx="6"/><a href="#${id}"><text x="${X.i + 10}" y="${y + 16}" style="font-weight:600">${label}</text></a><text class="s" x="${X.i + 10}" y="${y + h + 13}">${sub}</text>`;
    let boxes = box('indexer-sql', sqlY, sqlH, 'SQL indexer', 'history events, read by queries') + box('indexer-merkle', mkY, mkH, 'Merkle indexer', 'provable to another chain');
    hist.forEach((m, i) => { nodes += node(m, X.i + 14, sqlY + 36 + i * 22, X.iw - 28); });
    merk.forEach((m, i) => { nodes += node(m, X.i + 14, mkY + 36 + i * 22, X.iw - 28); });
    const edge = (a, b, cls, leftward) => {
      const p = pos.get(a), q = pos.get(b);
      if (!p || !q) return '';
      const x1 = leftward ? p.x : p.x + p.w, x2 = leftward ? q.x + q.w : q.x;
      const mx = (x1 + x2) / 2;
      return `<path class="e ${cls}" data-a="${a}" data-b="${b}" d="M${x1} ${p.y}C${mx} ${p.y},${mx} ${q.y},${x2} ${q.y}"/>`;
    };
    let edges = '';
    for (const t of tables) for (const a of t.writers || []) edges += edge(a, t.id, 'w', true);
    for (const a of acts) for (const e of a.emits || []) {
      const t = byId.get(e);
      if (t.kind === 'ui-event') edges += edge(a.id, e, '', false);
      if (t.kind === 'merkle-event') edges += edge(a.id, e, 'k', false);
    }
    for (const u of uis) if (u.keptAs) edges += edge(u.id, u.keptAs, 'k', false);
    const frameB = top + H + 10;
    out += `<rect class="frame" x="12" y="${top - 26}" width="${X.e + X.ew + 14 - 12}" height="${frameB - top + 26}" rx="8"/>`;
    out += `<text class="h" x="${X.t}" y="${top - 10}">Tables</text><text class="h" x="${X.a}" y="${top - 10}">Actions that write or emit</text><text class="h" x="${X.e}" y="${top - 10}">UI events</text><text class="h" x="${X.i}" y="${top - 10}">Indexers (the node)</text>`;
    out += `<text class="h" x="14" y="14">The service ${esc(D.service.name)}</text>`;
    // calls out
    let y = frameB + 34;
    let lanes = '';
    const deps = M.filter((m) => m.kind === 'dependency');
    deps.forEach((d, k) => {
      const seen = new Map();
      for (const c of d.calls || []) {
        if (!seen.has(c.target)) seen.set(c.target, { methods: [], why: [] });
        seen.get(c.target).methods.push(...c.methods);
        seen.get(c.target).why.push(c.why);
      }
      const label = d.name.replace(/^Dependencies of /, '').replace(/ \(.*\)$/, '');
      const sx = 26, sw = 136, tx0 = 200;
      const y0 = y;
      let x = tx0, rows = [y];
      let tb = '';
      for (const [target, v] of seen) {
        const text = target.length > 30 ? target.slice(0, 28) + '...' : target;
        const w = Math.round(text.length * 6.4 + 16);
        if (x + w > W - 16) { x = tx0; y += 24; rows.push(y); }
        tb += `<g class="nd"><title>${esc(target + (v.methods.length ? ': ' + v.methods.join(', ') : '') + '. ' + v.why.filter(Boolean).join('; '))}</title><rect class="n" x="${x}" y="${y - 9}" width="${w}" height="18" rx="9"/><text x="${x + 8}" y="${y + 4}">${esc(text)}</text></g>`;
        x += w + 8;
      }
      lanes += `<path class="e c" d="M${sx + sw} ${y0}H${W - 20}"/>`;
      for (const r of rows.slice(1)) lanes += `<path class="e c" d="M${tx0 - 12} ${y0}V${r}H${W - 20}"/>`;
      if (k === 0) lanes += `<path class="e c" d="M${sx + 40} ${frameB}V${y0 - 9}"/>`;
      lanes += `<a href="#${d.id}"><g class="nd"><rect class="box" x="${sx}" y="${y0 - 10}" width="${sw}" height="20" rx="4"/><text x="${sx + 8}" y="${y0 + 4}" style="font-weight:600">${esc(label)} calls</text></g></a>` + tb;
      y += 34;
    });
    const total = y;
    const wrap = document.createElement('div');
    wrap.innerHTML = `<svg xmlns="${NS}" viewBox="0 0 ${W} ${total}" role="img" aria-label="Tables, the actions that write them, the events that follow, the indexers and the services called">${out}${edges}${boxes}${lanes}${nodes}</svg>`;
    const svg = wrap.firstChild;
    const host = () => svg.parentNode;
    svg.addEventListener('mouseover', (ev) => {
      const g = ev.target.closest && ev.target.closest('g.nd[data-id]');
      for (const x of svg.querySelectorAll('.on')) x.classList.remove('on');
      if (!g) { host().classList.remove('focus'); return; }
      host().classList.add('focus');
      const id = g.dataset.id;
      g.classList.add('on');
      for (const p of svg.querySelectorAll('path.e[data-a]')) {
        if (p.dataset.a === id || p.dataset.b === id) {
          p.classList.add('on');
          const other = p.dataset.a === id ? p.dataset.b : p.dataset.a;
          const og = svg.querySelector(`g.nd[data-id="${other}"]`);
          if (og) og.classList.add('on');
        }
      }
    });
    svg.addEventListener('mouseleave', () => { host().classList.remove('focus'); });
    return svg;
  }

  // ---------------------------------------------------------------- left column
  function buildFaces() {
    let h = '';
    for (const t of D.tabs) {
      h += `<h2><a href="#tab-${t.id}">${esc(t.title)}</a></h2>`;
      const gs = t.groups.map((i) => groupById.get(i));
      if (gs.length > 1 || (gs.length === 1 && t.id !== 'overview')) {
        h += '<ul>' + gs.map((g) => `<li><a href="#${g.id}"><span>${esc(g.title)}</span><span class="n">${g.members.length}</span></a></li>`).join('') + '</ul>';
      }
    }
    $('faces').innerHTML = h;
  }

  const index = M.map((m) => {
    const args = [];
    for (const a of (m.args || []).concat(m.fields || [])) args.push(...a.names.map((n) => n.toLowerCase()));
    const types = ((m.signature || '') + ' ' + (m.args || []).concat(m.fields || []).map((a) => a.type || '').join(' ')).toLowerCase();
    return { m, name: (m.names && m.names.length ? m.names.join(' ') : m.name).toLowerCase(), title: m.name.toLowerCase(), args, types, brief: (m.brief || '').toLowerCase() };
  });
  for (const s of SCH) {
    for (const d of s.defs) {
      const tag = 'schema: ' + (/client/.test(s.id) ? 'client plugin' : 'chain');
      const strip = (h) => (h || '').replace(/<[^>]+>/g, '');
      if (!ROOTS.has(d.name)) {
        const name = (d.kind === 'directive' ? '@' : '') + d.name;
        index.push({ m: { id: 's-' + s.id + '-' + name, name: name, kind: '_s', tag: tag + ' ' + d.kind, brief: d.desc ? strip(d.desc.summary) : '' },
          name: d.name.toLowerCase(), title: d.name.toLowerCase(), args: (d.fields || []).map((f) => f.name.toLowerCase()), types: (d.fields || []).map((f) => f.type).join(' ').toLowerCase(), brief: d.desc ? strip(d.desc.summary).toLowerCase() : '' });
        continue;
      }
      for (const f of d.fields) {
        index.push({ m: { id: 's-' + s.id + '-' + d.name + '.' + f.name, name: d.name + '.' + f.name, kind: '_s', tag: tag, brief: f.desc ? strip(f.desc.summary) : '' },
          name: f.name.toLowerCase(), title: (d.name + '.' + f.name).toLowerCase(), args: f.args.map((a) => a.name.toLowerCase()),
          types: (f.type + ' ' + f.args.map((a) => a.type).join(' ')).toLowerCase(), brief: f.desc ? strip(f.desc.summary).toLowerCase() : '' });
      }
    }
  }
  function search(q) {
    const terms = q.toLowerCase().split(/\s+/).filter(Boolean);
    if (!terms.length) return null;
    const out = [];
    for (const e of index) {
      let score = 0, why = '';
      let ok = true;
      for (const t of terms) {
        let s = 0;
        if (e.name === t || e.name.split(' ').includes(t)) s = 100;
        else if (e.name.startsWith(t)) s = 80;
        else if (e.name.includes(t) || e.title.includes(t)) s = 60;
        else if (e.args.includes(t)) { s = 40; why = why || 'argument ' + t; }
        else if (e.args.some((a) => a.includes(t))) { s = 30; why = why || 'argument ' + e.args.find((a) => a.includes(t)); }
        else if (new RegExp('\\b' + t.replace(/[.*+?^${}()|[\]\\]/g, '\\$&') + '\\b').test(e.types)) { s = 20; why = why || 'uses ' + t; }
        else if (e.brief.includes(t)) s = 10;
        if (!s) { ok = false; break; }
        score += s;
      }
      if (ok) out.push({ e, score, why });
    }
    out.sort((a, b) => b.score - a.score || (a.e.m.kind === '_s') - (b.e.m.kind === '_s') || a.e.name.length - b.e.name.length);
    return out;
  }
  const q = $('q'), results = $('results');
  let active = -1;
  function renderResults() {
    const found = search(q.value);
    if (!found) { results.hidden = true; $('faces').hidden = false; active = -1; return; }
    results.hidden = false;
    $('faces').hidden = true;
    const shown = found.slice(0, 80);
    results.innerHTML = (shown.length ? '' : '<div class="none">Nothing matches.</div>') + shown.map((r, i) => {
      const m = r.e.m;
      return `<a role="option" href="#${m.id}" data-i="${i}"><span class="nm">${esc(m.name)}</span><span class="badge">${m.kind === '_s' ? esc(m.tag) : KIND[m.kind]}</span><span class="why">${r.why ? `<mark>${esc(r.why)}</mark> ` : ''}${esc(m.brief || '')}</span></a>`;
    }).join('') + (found.length > shown.length ? `<div class="none">${found.length - shown.length} more: type more letters.</div>` : '');
    active = shown.length ? 0 : -1;
    paintActive();
  }
  function paintActive() {
    const items = results.querySelectorAll('a');
    items.forEach((a, i) => { a.classList.toggle('on', i === active); a.setAttribute('aria-selected', i === active ? 'true' : 'false'); });
    if (items[active]) items[active].scrollIntoView({ block: 'nearest' });
  }
  q.addEventListener('input', renderResults);
  q.addEventListener('keydown', (ev) => {
    const items = results.querySelectorAll('a');
    if (ev.key === 'ArrowDown' && items.length) { active = Math.min(items.length - 1, active + 1); paintActive(); ev.preventDefault(); }
    else if (ev.key === 'ArrowUp' && items.length) { active = Math.max(0, active - 1); paintActive(); ev.preventDefault(); }
    else if (ev.key === 'Enter' && items[active]) {
      const target = items[active].getAttribute('href');
      if (location.hash === target) route(); else location.hash = target;
      q.blur();
      ev.preventDefault();
    } else if (ev.key === 'Escape') { q.value = ''; renderResults(); q.blur(); }
  });
  document.addEventListener('keydown', (ev) => {
    if (ev.key === '/' && !/^(INPUT|TEXTAREA)$/.test(document.activeElement.tagName) && !ev.metaKey && !ev.ctrlKey) {
      document.body.classList.add('menu');
      q.focus();
      q.select();
      ev.preventDefault();
    }
  });

  // ---------------------------------------------------------------- clicks
  function toggleRow(row) {
    const node = row.parentNode;
    const open = !node.classList.contains('open');
    setOpen(node, open);
    if (open) history.replaceState(null, '', '#' + node.id);
  }
  main.addEventListener('click', (ev) => {
    if (ev.target.closest('a')) return;
    const op = ev.target.closest('button[data-op]');
    if (op) {
      for (const node of op.closest('.group').querySelectorAll(':scope > .m')) setOpen(node, op.dataset.op === 'open');
      return;
    }
    const row = ev.target.closest('.row');
    if (row) toggleRow(row);
  });
  main.addEventListener('keydown', (ev) => {
    if ((ev.key === 'Enter' || ev.key === ' ') && ev.target.classList && ev.target.classList.contains('row')) {
      toggleRow(ev.target);
      ev.preventDefault();
    }
  });
  // a link to the entry that is already in the address bar must still open it
  document.addEventListener('click', (ev) => {
    const a = ev.target.closest && ev.target.closest('a[href^="#"]');
    if (a && a.getAttribute('href') === location.hash) route();
    if (ev.target === document.body || (document.body.classList.contains('menu') && !ev.target.closest('#side') && !ev.target.closest('#menu'))) {
      document.body.classList.remove('menu');
    }
  });
  $('menu').addEventListener('click', () => {
    const on = document.body.classList.toggle('menu');
    $('menu').setAttribute('aria-expanded', on ? 'true' : 'false');
  });

  // ---------------------------------------------------------------- hover card
  const card = $('card');
  let cardFor = null;
  function cardHtml(m) {
    let h = `<div class="k">${KIND[m.kind]}</div><div class="nm">${esc(m.signature && m.signature.length < 90 ? m.signature : m.name)}</div>`;
    if (m.brief) h += `<div class="br">${esc(m.brief)}</div>`;
    const rows = m.fields || m.args || [];
    if (rows.length) {
      h += '<dl>' + rows.slice(0, 9).map((r) => `<dt>${esc(r.names.join(', '))}</dt><dd>${esc(r.type || r.value || '')}</dd>`).join('') + '</dl>';
      if (rows.length > 9) h += `<div class="more">and ${rows.length - 9} more</div>`;
    }
    return h;
  }
  document.addEventListener('mouseover', (ev) => {
    const a = ev.target.closest && ev.target.closest('a.ref');
    if (!a) { if (cardFor) { card.hidden = true; cardFor = null; } return; }
    if (a === cardFor) return;
    const m = byId.get(a.getAttribute('href').slice(1));
    if (!m) return;
    cardFor = a;
    card.innerHTML = cardHtml(m);
    card.hidden = false;
    const r = a.getBoundingClientRect();
    const cw = card.offsetWidth, ch = card.offsetHeight;
    let x = r.left + window.scrollX;
    x = Math.max(8 + window.scrollX, Math.min(x, window.scrollX + document.documentElement.clientWidth - cw - 8));
    let y = r.bottom + window.scrollY + 6;
    if (r.bottom + ch + 12 > window.innerHeight && r.top - ch - 6 > 0) y = r.top + window.scrollY - ch - 6;
    card.style.left = x + 'px';
    card.style.top = y + 'px';
  });

  // ---------------------------------------------------------------- start
  document.title = D.service.title + ': service reference';
  $('svc-title').textContent = D.service.title;
  $('svc-desc').textContent = D.service.description;
  buildTabs();
  buildFaces();
  window.addEventListener('hashchange', route);
  route();
})();
