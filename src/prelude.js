(function (IN, host) {
  const S = JSON.parse(IN);
  const out = { logs: [], tests: [], persist: [], next: undefined };
  const G = globalThis;
  const show = (x) => typeof x === 'string' ? x : x instanceof Error ? String(x) : (() => { try { const s = JSON.stringify(x, null, 2); return s === undefined ? String(x) : s; } catch (e) { return String(x); } })();
  const log = (lv) => (...a) => { if (out.logs.length < 2000) out.logs.push([lv, a.map(show).join(' ')]); };
  G.console = { log: log('log'), info: log('log'), debug: log('log'), warn: log('warn'), error: log('error'), table: log('log') };
  const scopes = [S.runtime, S.request, S.folder, S.env, S.collection, S.global];
  // a.b[0]['c.d'] menjadi ['a','b','0','c.d']
  const parts = (p) => { const o = []; String(p).replace(/\[\s*(["'])((?:\\.|(?!\1).)*)\1\s*\]|[^.[\]]+/g, (m, q, x) => { o.push(q ? x.replace(/\\(.)/g, '$1') : m); return ''; }); return o; };
  const lookup = (k) => {
    if (k[0] === '$') { const r = host.dynamic(k); return r == null ? undefined : r; }
    if (k.startsWith('process.env.')) return S.process[k.slice(12)];
    for (const m of scopes) if (Object.prototype.hasOwnProperty.call(m, k)) return m[k];
    const p = parts(k); if (p.length > 1) for (const m of scopes) if (Object.prototype.hasOwnProperty.call(m, p[0])) return p.slice(1).reduce((a, x) => a == null ? undefined : a[x], m[p[0]]);
  };
  const fill = (s, d = 6) => typeof s !== 'string' ? s : s.replace(/\{\{([^{}]+)\}\}/g, (m, k) => {
    const v = lookup(k.trim()); if (v === undefined || d === 0) return m;
    return fill(typeof v === 'string' ? v : JSON.stringify(v), d - 1);
  });
  const val = (v) => typeof v === 'string' ? fill(v) : v;
  const store = (m) => ({
    get: (k) => val(m[k]), has: (k) => k in m,
    set: (k, v) => { if (!k) throw new Error('Nama variabel kosong'); m[k] = v === undefined ? null : v; },
    del: (k) => { delete m[k]; }, all: () => Object.assign({}, m),
    clear: () => { for (const k in m) delete m[k]; },
  });
  const R = store(S.runtime), E = store(S.env), GL = store(S.global), C = store(S.collection);
  const no = (n) => () => { throw new Error(n + ' belum didukung di Kancil'); };
  G.process = { env: S.process };
  G.bru = {
    getVar: R.get, setVar: R.set, hasVar: R.has, deleteVar: R.del, deleteAllVars: R.clear, getAllVars: R.all,
    getEnvVar: E.get, hasEnvVar: E.has, deleteEnvVar: E.del, getAllEnvVars: E.all,
    setEnvVar: (k, v, o) => { E.set(k, v); if (o && o.persist) out.persist.push(k); },
    getGlobalEnvVar: GL.get, setGlobalEnvVar: GL.set, hasGlobalEnvVar: GL.has, getAllGlobalEnvVars: GL.all,
    deleteAllEnvVars: E.clear, deleteGlobalEnvVar: GL.del, deleteAllGlobalEnvVars: GL.clear,
    getCollectionVar: C.get, hasCollectionVar: C.has, setCollectionVar: C.set, deleteCollectionVar: C.del, deleteAllCollectionVars: C.clear, getAllCollectionVars: C.all,
    getFolderVar: (k) => val(S.folder[k]), getRequestVar: (k) => val(S.request[k]),
    getProcessEnv: (k) => S.process[k], getEnvName: () => S.envName, getCollectionName: () => S.collectionName, cwd: () => S.cwd,
    interpolate: (x) => typeof x === 'object' && x ? JSON.parse(fill(JSON.stringify(x))) : fill(x),
    sleep: (ms) => { host.sleep(Math.min(ms | 0, 60000)); return Promise.resolve(); },
    setNextRequest: (n) => { out.next = n; }, getOauth2CredentialVar: () => undefined, isSafeMode: () => true,
    sendRequest: (o, cb) => { const p = G.require('axios').request(typeof o === 'string' ? { url: o } : o); if (typeof cb === 'function') { p.then((r) => cb(null, r), (e) => cb(e, null)); } return p; },
    runRequest: no('bru.runRequest'), get cookies() { throw new Error('bru.cookies belum didukung di Kancil'); },
    runner: { setNextRequest: (n) => { out.next = n; }, skipRequest: () => { out.skip = true; }, stopExecution: () => { out.stop = true; } },
    utils: { minifyJson: (j) => JSON.stringify(typeof j === 'string' ? JSON.parse(j) : j) },
  };
  G.atob = host.atob; G.btoa = (s) => host.btoa(String(s));
  G.setTimeout = (f, ms) => { host.sleep(Math.min(ms | 0, 60000)); f(); return 0; }; G.clearTimeout = () => {};
  const utf8 = (x) => { const o = []; for (const ch of String(x)) { const c = ch.codePointAt(0); if (c < 128) o.push(c); else if (c < 2048) o.push(192 | c >> 6, 128 | c & 63); else if (c < 65536) o.push(224 | c >> 12, 128 | c >> 6 & 63, 128 | c & 63); else o.push(240 | c >> 18, 128 | c >> 12 & 63, 128 | c >> 6 & 63, 128 | c & 63); } return o; };
  const dec = (b) => { let o = ''; for (let i = 0; i < b.length;) { const c = b[i++]; if (c < 128) o += String.fromCharCode(c); else { const n = c >= 240 ? 3 : c >= 224 ? 2 : 1; let v = c & (63 >> n); for (let k = 0; k < n; k++) v = v << 6 | (b[i++] & 63); o += String.fromCodePoint(v || 65533); } } return o; };
  const A = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  const b64 = (b) => { let o = ''; for (let i = 0; i < b.length; i += 3) { const n = b[i] << 16 | (b[i + 1] || 0) << 8 | (b[i + 2] || 0); o += A[n >> 18] + A[n >> 12 & 63] + (i + 1 < b.length ? A[n >> 6 & 63] : '=') + (i + 2 < b.length ? A[n & 63] : '='); } return o; };
  const unb64 = (s) => { const o = []; let n = 0, k = 0; for (const c of String(s).replace(/-/g, '+').replace(/_/g, '/')) { const v = A.indexOf(c); if (v < 0) continue; n = n << 6 | v; k += 6; if (k >= 8) { k -= 8; o.push(n >> k & 255); n &= (1 << k) - 1; } } return o; };
  class Buf extends Uint8Array {
    static from(x, e) { return new Buf(typeof x !== 'string' ? x : e === 'base64' || e === 'base64url' ? unb64(x) : e === 'hex' ? (x.match(/../g) || []).map((h) => parseInt(h, 16)) : e === 'latin1' || e === 'binary' ? [...x].map((c) => c.charCodeAt(0) & 255) : utf8(x)); }
    static alloc(n) { return new Buf(n); } static isBuffer(x) { return x instanceof Buf; } static byteLength(x) { return utf8(x).length; }
    static concat(l) { return new Buf(l.flatMap((x) => [...x])); }
    toString(e) { return e === 'base64' ? b64(this) : e === 'base64url' ? b64(this).replace(/\+/g, '-').replace(/\//g, '_').replace(/=/g, '') : e === 'hex' ? [...this].map((x) => x.toString(16).padStart(2, '0')).join('') : dec(this); }
  }
  G.Buffer = Buf;
  G.TextEncoder = class { encode(x) { return new Uint8Array(utf8(x)); } }; G.TextDecoder = class { decode(b) { return dec(new Uint8Array(b.buffer || b)); } };
  G.crypto = { randomUUID: host.uuid, getRandomValues: (a) => { const n = a.byteLength, r = unb64(host.random(n)), v = new Uint8Array(a.buffer, a.byteOffset, n); for (let i = 0; i < n; i++) v[i] = r[i]; return a; } };
  const axios = () => {
    const query = (p) => Object.keys(p || {}).map((k) => encodeURIComponent(k) + '=' + encodeURIComponent(p[k])).join('&');
    const request = (o) => {
      const h = Object.assign({}, o.headers); let d = o.data; let u = fill(o.baseURL ? o.baseURL.replace(/\/$/, '') + '/' + String(o.url || '').replace(/^\//, '') : o.url);
      if (o.params) u += (u.includes('?') ? '&' : '?') + query(o.params);
      if (o.auth) h.Authorization = 'Basic ' + b64(utf8(o.auth.username + ':' + o.auth.password));
      if (d != null && typeof d !== 'string') { const ct = Object.keys(h).find((k) => k.toLowerCase() === 'content-type'); if (ct && String(h[ct]).includes('urlencoded')) d = query(d); else { d = JSON.stringify(d); if (!ct) h['Content-Type'] = 'application/json'; } }
      const r = JSON.parse(host.http(JSON.stringify({ url: u, method: (o.method || 'GET').toUpperCase(), headers: h, data: d == null ? '' : d, timeout: o.timeout || 30000 })));
      if (r.error) return Promise.reject(new Error(r.error));
      try { r.data = JSON.parse(r.data); } catch (e) {}
      r.config = o;
      const ok = o.validateStatus ? o.validateStatus(r.status) : r.status >= 200 && r.status < 300;
      if (!ok) { const e = new Error('Request failed with status code ' + r.status); e.response = r; return Promise.reject(e); }
      return Promise.resolve(r);
    };
    const f = (a, b) => request(typeof a === 'string' ? Object.assign({ url: a }, b) : a);
    f.request = request; f.create = (d) => { const g = (a, b) => f(Object.assign({}, d, typeof a === 'string' ? Object.assign({ url: a }, b) : a)); return Object.assign(g, mk2(g)); };
    const mk2 = (g) => { const o = { request: g }; for (const m of ['get', 'delete', 'head', 'options']) o[m] = (u, c) => g(Object.assign({}, c, { url: u, method: m })); for (const m of ['post', 'put', 'patch']) o[m] = (u, d, c) => g(Object.assign({}, c, { url: u, method: m, data: d })); return o; };
    f.default = f;
    return Object.assign(f, mk2(f), { request });
  };
  const cache = {}, small = {
    uuid: () => ({ v4: host.uuid }), btoa: () => G.btoa, atob: () => G.atob, chai: () => ({ expect: G.expect, assert: G.assert }), axios, buffer: () => ({ Buffer: Buf }),
    nanoid: () => ({ nanoid: (l = 21) => (host.uuid() + host.uuid()).replace(/-/g, '').slice(0, l) }), 'ajv-formats': () => G.require('ajv').addFormats,
    path: () => ({ join: (...a) => a.join('/').replace(/\/+/g, '/'), basename: (x) => x.split(/[\\/]/).pop(), extname: (x) => (/\.[^./\\]+$/.exec(x) || [''])[0] }),
    'node-fetch': () => (u, o = {}) => axios().request({ url: u, method: o.method, headers: o.headers, data: o.body, validateStatus: () => true }).then((r) => ({ status: r.status, ok: r.status < 300, json: async () => r.data, text: async () => typeof r.data === 'string' ? r.data : JSON.stringify(r.data) })),
  };
  const load = (dir) => (n) => {
    if (n.startsWith('node:')) n = n.slice(5);
    if (cache[n]) return cache[n].exports;
    if (/^\.{0,2}\//.test(n)) {
      const f = host.read(dir, n); if (f == null) throw new Error("File '" + n + "' tidak ditemukan di dalam collection");
      const [path, d, src] = JSON.parse(f); if (cache[path]) return cache[path].exports;
      const m = cache[path] = { exports: {} };
      if (path.endsWith('.json')) return m.exports = JSON.parse(src);
      (0, eval)('(function(module,exports,require,__dirname){' + src + '\n})')(m, m.exports, load(d), d); return m.exports;
    }
    if (small[n]) return (cache[n] = { exports: small[n]() }).exports;
    const src = host.lib(n); if (src == null) throw new Error("Modul '" + n + "' tidak tersedia di Kancil");
    return (cache[n] = { exports: (0, eval)('(function(){' + src + ';return __m})()') }).exports;
  };
  G.require = load('');

  const list2 = (all, w) => {
    const same = (a, b) => String(a).toLowerCase() === String(b).toLowerCase(), nm = (x) => typeof x === 'string' ? x : x.key || x.name;
    const parse = (x) => typeof x === 'string' ? { key: x.split(':')[0].trim(), value: x.split(':').slice(1).join(':').trim() } : { key: nm(x), value: x.value };
    const one = (n) => all().filter((h) => same(h.key, n)).pop();
    const L = {
      get: (n) => { const h = one(n); return h && h.value; }, one, all, count: () => all().length, idx: (i) => all()[i], has: (n, v) => all().some((h) => same(h.key, nm(n)) && (v === undefined || h.value === v)),
      find: (f, c) => all().find(f, c), filter: (f, c) => all().filter(f, c), each: (f, c) => all().forEach(f, c), map: (f, c) => all().map(f, c), reduce: (f, ...a) => all().reduce(f, ...a),
      indexOf: (x) => all().findIndex((h) => same(h.key, nm(x))), toObject: () => all().reduce((o, h) => (h.disabled || (o[h.key] = h.value), o), {}), toJSON: all, toString: () => all().map((h) => h.key + ': ' + h.value).join('\n'),
    };
    if (w) Object.assign(L, {
      add: (x) => { x = parse(x); w.set(x.key, x.value); }, upsert: (x) => { x = parse(x); w.set(x.key, x.value); }, append: (x) => L.add(x), prepend: (x) => L.add(x),
      remove: (p) => { if (typeof p === 'function') all().filter(p).forEach((h) => w.del(h.key)); else (Array.isArray(p) ? p : [p]).forEach((x) => w.del(nm(x))); }, clear: () => all().forEach((h) => w.del(h.key)),
      populate: (l) => l.forEach((x) => { x = parse(x); if (!L.has(x.key)) w.set(x.key, x.value); }), assimilate: (l, prune) => { l = (l.all ? l.all() : l).map(parse); if (prune) all().forEach((h) => { if (!l.some((x) => same(x.key, h.key))) w.del(h.key); }); l.forEach(L.upsert); },
    });
    return L;
  };
  if (S.req) {
    const q = S.req, find = (n) => Object.keys(q.headers).find((k) => k.toLowerCase() === String(n).toLowerCase());
    const parsed = () => { try { return typeof q.body === 'string' ? JSON.parse(q.body) : q.body; } catch (e) { return q.body; } };
    let live;
    const body = () => live === undefined ? (live = parsed()) : live;
    G.req = {
      getUrl: () => q.url, setUrl: (u) => { q.url = u; }, getMethod: () => q.method, setMethod: (m) => { q.method = m; },
      getName: () => q.name, getAuthMode: () => q.authMode, getTags: () => q.tags || [],
      getHeader: (n) => q.headers[find(n)], getHeaders: () => q.headers,
      setHeader: (n, v) => { const k = find(n); if (k && k !== n) delete q.headers[k]; q.headers[n] = String(v); },
      setHeaders: (h) => { for (const k in h) G.req.setHeader(k, h[k]); },
      deleteHeader: (n) => { const k = find(n); if (k) delete q.headers[k]; }, deleteHeaders: (l) => l.forEach(G.req.deleteHeader),
      getBody: (o) => o && o.raw ? q.body : body(), setBody: (b) => { live = b; q.bodySet = true; },
      getTimeout: () => q.timeout, setTimeout: (t) => { q.timeout = t; }, setMaxRedirects: (n) => { q.maxRedirects = n; },
      getHost: () => (q.url.split('://')[1] || q.url).split('/')[0], getQueryString: () => q.url.split('?').slice(1).join('?').split('#')[0], getPathParams: () => q.pathParams || [], getPath: () => '/' + (q.url.split('://')[1] || q.url).split('?')[0].split('/').slice(1).join('/'),
      disableParsingResponseJson: () => {}, getExecutionMode: () => 'standalone', onFail: () => {},
      get url() { return q.url; }, set url(u) { q.url = u; }, get method() { return q.method; }, set method(m) { q.method = m; },
      get headers() { return q.headers; }, set headers(h) { q.headers = h; }, get body() { return body(); }, set body(b) { G.req.setBody(b); },
      get name() { return q.name; }, get tags() { return q.tags || []; }, get authMode() { return q.authMode; }, get timeout() { return q.timeout; }, set timeout(t) { q.timeout = t; },
    };
    const items = () => Object.keys(q.headers).map((k) => ({ key: k, value: q.headers[k] })).concat((q.disabled || []).map((h) => ({ key: h[0], value: h[1], disabled: true })));
    G.req.headerList = list2(items, { set: G.req.setHeader, del: G.req.deleteHeader });
    out.finishReq = () => {
      const ct = find('content-type');
      if ((q.form || (ct && String(q.headers[ct]).includes('urlencoded'))) && live && typeof live === 'object') {
        const l = Array.isArray(live) ? live.map((x) => [x.name, x.value]) : Object.keys(live).flatMap((k) => Array.isArray(live[k]) ? live[k].map((v) => [k, v]) : [[k, live[k]]]);
        live = l.map(([k, v]) => encodeURIComponent(k || '') + '=' + (v == null ? '' : encodeURIComponent(v))).join('&'); q.bodySet = true;
      }
      if (live !== undefined && (q.bodySet || typeof live === 'object')) {
        const s = typeof live === 'string' ? live : JSON.stringify(live, null, 2);
        if (q.bodySet || s !== JSON.stringify(parsed(), null, 2)) { q.body = s; q.bodySet = true; }
      }
      return q;
    };
  }
  const query = (o, p) => parts(p).reduce((a, k) => a == null ? undefined : (Array.isArray(a) && !/^\d+$/.test(k) ? a.map((x) => x == null ? undefined : x[k]) : a[k]), o);
  if (S.res) {
    const r = S.res;
    let b = r.text;
    if (r.json) { try { b = JSON.parse(r.text); } catch (e) {} }
    const f = (p) => query(b, p);
    const h = (n) => { const k = Object.keys(r.headers).find((k) => k.toLowerCase() === String(n).toLowerCase()); return k && r.headers[k]; };
    const props = {
      status: r.status, statusText: r.statusText, headers: r.headers, body: b, responseTime: r.time, url: r.url,
      getStatus: () => r.status, getStatusText: () => r.statusText, getHeader: h, getHeaders: () => r.headers, getBody: () => f.body,
      getResponseTime: () => r.time, getUrl: () => r.url, getSize: () => ({ body: r.size, header: 0, total: r.size }), getDataBuffer: no('res.getDataBuffer'),
      setBody: (x) => { f.body = x; b = x; },
    };
    for (const k in props) Object.defineProperty(f, k, { value: props[k], writable: true, configurable: true, enumerable: true });
    f.headerList = list2(() => Object.keys(r.headers).map((k) => ({ key: k, value: r.headers[k] })));
    G.res = f;
  }

  const eq = (a, b) => {
    if (Object.is(a, b)) return true;
    if (typeof a !== 'object' || typeof b !== 'object' || !a || !b) return false;
    if (Array.isArray(a) !== Array.isArray(b)) return false;
    if (a instanceof Date && b instanceof Date) return +a === +b;
    const x = Object.keys(a), y = Object.keys(b);
    return x.length === y.length && x.every((k) => eq(a[k], b[k]));
  };
  const type = (x) => x === null ? 'null' : Array.isArray(x) ? 'array' : x instanceof Date ? 'date' : x instanceof RegExp ? 'regexp' : typeof x === 'function' && x === G.res ? 'object' : typeof x;
  const br = (x) => { const s = typeof x === 'string' ? JSON.stringify(x) : typeof x === 'function' ? 'function' : show(x); return s.length > 120 ? s.slice(0, 117) + '...' : s; };
  class AssertionError extends Error { constructor(m) { super(m); this.name = 'AssertionError'; } toString() { return this.message; } }
  const mk = (v, msg, fl) => {
    const chk = (ok, t) => { if (fl.not ? ok : !ok) throw new AssertionError((msg ? msg + ': ' : '') + 'expected ' + br(v) + (fl.not ? ' not ' : ' ') + t); return self; };
    const same = (a, b) => fl.deep ? eq(a, b) : a === b;
    const len = (x) => x == null ? undefined : typeof x === 'object' && !Array.isArray(x) && x.length === undefined ? (x.size !== undefined ? x.size : Object.keys(x).length) : x.length;
    const n = () => fl.len ? len(v) : v;
    const inc = (x) => chk(typeof v === 'string' ? v.includes(x) : Array.isArray(v) ? v.some((y) => same(y, x)) : v && typeof x === 'object' ? Object.keys(x).every((k) => same(v[k], x[k])) : !!v && x in v, 'to include ' + br(x));
    const keys = (...k) => { k = Array.isArray(k[0]) ? k[0] : k.length === 1 && typeof k[0] === 'object' ? Object.keys(k[0]) : k; const o = Object.keys(v || {}); return chk(fl.any ? k.some((x) => o.includes(x)) : k.every((x) => o.includes(x)) && (fl.contains || o.length === k.length), 'to have keys ' + br(k)); };
    const lenf = (x) => chk(len(v) === x, 'to have length ' + x + ' but got ' + len(v));
    const isA = (t) => chk(type(v) === String(t).toLowerCase(), 'to be ' + (/^[aeiou]/.test(t) ? 'an ' : 'a ') + t);
    const M = {
      equal: (x) => chk(same(v, x), (fl.deep ? 'to deeply equal ' : 'to equal ') + br(x)), eql: (x) => chk(eq(v, x), 'to deeply equal ' + br(x)),
      above: (x) => chk(n() > x, 'to be above ' + x), least: (x) => chk(n() >= x, 'to be at least ' + x), below: (x) => chk(n() < x, 'to be below ' + x), most: (x) => chk(n() <= x, 'to be at most ' + x),
      within: (a, b) => chk(n() >= a && n() <= b, 'to be within ' + a + '..' + b), closeTo: (x, d) => chk(Math.abs(v - x) <= d, 'to be close to ' + x + ' +/- ' + d),
      property: (k, x) => { const p = fl.nested ? query(v, k) : v == null ? undefined : v[k]; const has = fl.nested ? p !== undefined : v != null && k in Object(v); chk(has && (x === undefined || same(p, x)), 'to have property ' + br(k) + (x === undefined ? '' : ' of ' + br(x) + ', got ' + br(p))); return mk(p, msg, {}); },
      match: (r) => chk(r.test(v), 'to match ' + r), string: (x) => chk(String(v).includes(x), 'to contain string ' + br(x)), keys, key: keys,
      oneOf: (l) => chk(l.some((x) => same(x, v)), 'to be one of ' + br(l)), jsonSchema: (sc, o) => { const Aj = G.require('ajv'), a = new Aj(Object.assign({ allErrors: true }, o)); Aj.addFormats(a); let f; try { f = a.compile(sc); } catch (e) { throw new AssertionError('JSON schema compile error: ' + e.message); } return chk(f(v), 'to match JSON schema' + (f.errors ? ': ' + a.errorsText(f.errors) : '')); },
      jsonBody: (...a) => { if (!a.length) return chk(typeof v === 'object' && v !== null, 'to be JSON'); const x = typeof a[0] === 'string' ? query(v, a[0]) : v; return a.length === 1 ? chk(typeof a[0] === 'string' ? x !== undefined : eq(v, a[0]), 'to have JSON body ' + br(a[0])) : chk(eq(x, a[1]), 'to have ' + a[0] + ' equal to ' + br(a[1])); }, satisfy: (f) => chk(!!f(v), 'to satisfy the given function'),
      members: (l) => chk(l.every((x) => v.some((y) => same(x, y))) && (fl.contains || l.length === v.length), 'to have members ' + br(l)),
      instanceof: (c) => chk(v instanceof c, 'to be an instance of ' + c.name),
      throw: (x) => { let e; try { v(); } catch (y) { e = y; } return chk(!!e && (x === undefined || typeof x === 'function' ? !x || e instanceof x : x instanceof RegExp ? x.test(e.message) : e.message.includes(x)), 'to throw'); },
    };
    Object.assign(M, { equals: M.equal, eq: M.equal, eqls: M.eql, gt: M.above, greaterThan: M.above, gte: M.least, lt: M.below, lessThan: M.below, lte: M.most, instanceOf: M.instanceof, throws: M.throw, approximately: M.closeTo, matches: M.match });
    const P = {
      ok: () => chk(!!v, 'to be truthy'), true: () => chk(v === true, 'to be true'), false: () => chk(v === false, 'to be false'), null: () => chk(v === null, 'to be null'),
      undefined: () => chk(v === undefined, 'to be undefined'), exist: () => chk(v != null, 'to exist'), empty: () => chk(len(v) === 0, 'to be empty'), NaN: () => chk(Number.isNaN(v), 'to be NaN'), json: () => chk(typeof v === 'object' && v !== null, 'to be JSON'),
    };
    const F = { a: isA, an: isA, include: inc, includes: inc, contain: inc, contains: inc, length: lenf, lengthOf: lenf };
    const FL = { a: {}, an: {}, include: { contains: 1 }, includes: { contains: 1 }, contain: { contains: 1 }, contains: { contains: 1 }, length: { len: 1 }, lengthOf: { len: 1 } };
    const self = new Proxy(function () {}, {
      get: (_, k) => {
        if (k in P) return P[k](); if (k in M) return M[k];
        if (['not', 'deep', 'any', 'nested'].includes(k)) return mk(v, msg, Object.assign({}, fl, { [k]: true }));
        if (k in F) return new Proxy(F[k], { get: (_, j) => mk(v, msg, Object.assign({}, fl, FL[k]))[j], apply: (t, _, a) => t(...a) });
        if (typeof k === 'symbol' || k === 'then') return undefined;
        if (['to', 'be', 'been', 'is', 'that', 'which', 'and', 'has', 'have', 'with', 'at', 'of', 'same', 'but', 'does', 'still', 'also', 'all', 'own', 'itself'].includes(k)) return self;
        throw new Error('expect: "' + k + '" tidak dikenal');
      },
    });
    return self;
  };
  G.expect = (v, m) => mk(v, m, {});
  G.assert = Object.assign((c, m) => { if (!c) throw new AssertionError(m || 'assertion failed'); }, {
    equal: (a, b, m) => { if (a != b) mk(a, m, {}).equal(b); }, strictEqual: (a, b, m) => mk(a, m, {}).equal(b), deepEqual: (a, b, m) => mk(a, m, {}).eql(b), isOk: (a, m) => mk(a, m, {}).ok,
    isTrue: (a, m) => mk(a, m, {}).true, isFalse: (a, m) => mk(a, m, {}).false, include: (a, b, m) => mk(a, m, {}).include(b), exists: (a, m) => mk(a, m, {}).exist, isString: (a, m) => mk(a, m, {}).a('string'), isArray: (a, m) => mk(a, m, {}).an('array'),
  });
  const pend = [];
  G.test = (name, f) => {
    const t = { name: String(name), ok: true, error: '' }; out.tests.push(t);
    const bad = (e) => { t.ok = false; t.error = e && e.message !== undefined ? e.message : String(e); };
    try { const p = f(); if (p && typeof p.then === 'function') { const q = p.then(() => {}, bad); pend.push(q); return q; } } catch (e) { bad(e); }
  };

  const ops = {
    eq: (a, b) => b !== null && typeof a !== typeof b && typeof a !== 'object' ? String(a) === String(b) : eq(a, b), neq: (a, b) => !ops.eq(a, b), gt: (a, b) => a > b, gte: (a, b) => a >= b, lt: (a, b) => a < b, lte: (a, b) => a <= b,
    in: (a, b) => list(b).some((x) => ops.eq(a, x)), notIn: (a, b) => !ops.in(a, b), contains: (a, b) => typeof a === 'string' ? a.includes(String(b)) : Array.isArray(a) ? a.some((x) => ops.eq(x, b)) : !!a && b in a, notContains: (a, b) => !ops.contains(a, b),
    length: (a, b) => a != null && a.length === Number(b), matches: (a, b) => rx(b).test(a), notMatches: (a, b) => !rx(b).test(a), startsWith: (a, b) => String(a).startsWith(b), endsWith: (a, b) => String(a).endsWith(b),
    between: (a, b) => { const [x, y] = list(b); return a >= x && a <= y; }, isEmpty: (a) => a == null || (typeof a === 'object' ? Object.keys(a).length === 0 : a === ''), isNotEmpty: (a) => !ops.isEmpty(a),
    isNull: (a) => a === null, isUndefined: (a) => a === undefined, isDefined: (a) => a !== undefined, isTruthy: (a) => !!a, isFalsy: (a) => !a, isJson: (a) => typeof a === 'object' && a !== null,
    isNumber: (a) => typeof a === 'number', isString: (a) => typeof a === 'string', isBoolean: (a) => typeof a === 'boolean', isArray: (a) => Array.isArray(a),
  };
  const rx = (s) => { const m = /^\/(.*)\/([a-z]*)$/.exec(s); return m ? new RegExp(m[1], m[2]) : new RegExp(s); };
  const coerce = (s) => { s = s.trim(); if (s === 'true') return true; if (s === 'false') return false; if (s === 'null') return null; if (s === 'undefined') return undefined; if (s !== '' && !isNaN(s)) return Number(s); const m = /^(["'])(.*)\1$/s.exec(s); return m ? m[2] : s; };
  const list = (b) => (Array.isArray(b) ? b : String(b).replace(/^\[|\]$/g, '').split(',').map(coerce));
  // variabel bisa dipakai langsung sebagai nama di dalam assert, seperti di Bruno
  const scope = new Proxy({}, { has: (_, k) => typeof k === 'string' && !(k in G) && lookup(k) !== undefined, get: (_, k) => typeof k === 'string' ? val(lookup(k)) : undefined });
  const evalx = (x) => (0, eval)('(function($v){with($v){return (' + x + '\n)}})')(scope);

  return {
    run: (code, where) => {
      let f;
      try { f = (0, eval)('(async () => {' + code + '\n})'); } catch (e) { out.logs.push(['error', where + ': ' + e]); out.error = where + ': ' + e; return; }
      f().then(() => {}, (e) => { const m = where + ': ' + (e && e.message !== undefined ? (e.name || 'Error') + ': ' + e.message : String(e)); out.error = m; out.logs.push(['error', m]); });
    },
    postVars: (l) => { for (const [k, x, local] of JSON.parse(l)) { try { const v = evalx(fill(x)); if (v !== undefined) (local ? S.request : S.runtime)[k] = v; } catch (e) { out.logs.push(['error', 'vars ' + k + ': ' + e]); } } },
    asserts: (l) => { for (const [x, op, rhs] of JSON.parse(l)) {
      const t = { name: x + ' ' + op + (rhs == null ? '' : ' ' + rhs), ok: false, error: '', assert: true }; out.tests.push(t);
      try { const a = evalx(fill(x)); const b = rhs == null ? undefined : ['matches', 'notMatches', 'startsWith', 'endsWith'].includes(op) ? String(fill(rhs)) : ['in', 'notIn', 'between'].includes(op) ? fill(rhs) : coerce(String(fill(rhs))); t.ok = !!ops[op](a, b); if (!t.ok) t.error = 'nilai sebenarnya: ' + br(a); } catch (e) { t.error = String(e); }
    } },
    finish: () => JSON.stringify({ logs: out.logs, tests: out.tests, persist: out.persist, next: out.next, skip: out.skip, error: out.error, runtime: S.runtime, env: S.env, global: S.global, request: S.request, collection: S.collection, req: out.finishReq ? out.finishReq() : undefined }),
  };
})
