'use strict';

const __apilogue = (() => {
  const state = {
    tests: [],
    logs: [],
    mutations: [],
    error: null,
    _completed: false,
    nextRequestSet: false,
    nextRequest: null,
    skipRequest: false,
  };
  const pendingTests = [];
  const timers = [];
  let timerSeq = 1;

  globalThis.setTimeout = (fn, ms, ...args) => {
    const id = timerSeq++;
    timers.push({ id: id, fn: fn, args: args, due: Date.now() + Math.max(0, Number(ms) || 0), interval: null });
    return id;
  };
  globalThis.clearTimeout = (id) => {
    const idx = timers.findIndex((t) => t.id === id);
    if (idx >= 0) timers.splice(idx, 1);
  };
  globalThis.setInterval = (fn, ms, ...args) => {
    const id = timerSeq++;
    const delay = Math.max(1, Number(ms) || 0);
    timers.push({ id: id, fn: fn, args: args, due: Date.now() + delay, interval: delay });
    return id;
  };
  globalThis.clearInterval = globalThis.clearTimeout;
  globalThis.__apilogueNextTimerDelay = () => {
    if (timers.length === 0) return -1;
    let min = Infinity;
    for (const t of timers) {
      if (t.due < min) min = t.due;
    }
    const diff = min - Date.now();
    return diff > 0 ? Math.ceil(diff) : 0;
  };
  globalThis.__apilogueRunDueTimers = () => {
    const now = Date.now();
    const due = timers.filter((t) => t.due <= now).sort((a, b) => a.due - b.due);
    for (const t of due) {
      if (!timers.includes(t)) continue;
      if (t.interval == null) {
        const idx = timers.indexOf(t);
        if (idx >= 0) timers.splice(idx, 1);
      } else {
        t.due = now + t.interval;
      }
      try {
        t.fn(...t.args);
      } catch (e) {
        if (!state.error) state.error = e && e.message ? String(e.message) : String(e);
        return;
      }
    }
  };

  const input = JSON.parse(__apilogueInput);
  const env = Object.assign({}, input.environment || {});
  const globals = Object.assign({}, input.globals || {});
  const collection = Object.assign({}, input.collection || {});
  const iterationData = Object.assign({}, input.iterationData || {});
  const local = Object.assign({}, input.variables || {});

  const fmt = (v) => {
    if (typeof v === 'string') return v;
    try {
      const s = JSON.stringify(v);
      return s === undefined ? String(v) : s;
    } catch (e) {
      return String(v);
    }
  };
  const pushLog = (level, args) => {
    state.logs.push({ level: level, message: args.map(fmt).join(' ') });
  };
  globalThis.console = {
    log: (...a) => pushLog('log', a),
    info: (...a) => pushLog('info', a),
    warn: (...a) => pushLog('warn', a),
    error: (...a) => pushLog('error', a),
    debug: (...a) => pushLog('debug', a),
  };

  const record = (scope, key, value) => {
    state.mutations.push({ scope: scope, key: String(key), value: value === null ? null : String(value) });
  };
  const scopeApi = (scope, store) => ({
    get: (key) => (Object.prototype.hasOwnProperty.call(store, key) ? store[key] : undefined),
    set: (key, value) => {
      const val = String(value);
      store[key] = val;
      record(scope, key, val);
    },
    unset: (key) => {
      delete store[key];
      record(scope, key, null);
    },
    has: (key) => Object.prototype.hasOwnProperty.call(store, key),
    clear: () => {
      Object.keys(store).forEach((k) => {
        delete store[k];
        record(scope, k, null);
      });
    },
  });

  const envApi = scopeApi('environment', env);
  const globalsApi = scopeApi('globals', globals);
  const collectionApi = scopeApi('collection', collection);
  const localApi = scopeApi('variables', local);
  const variablesApi = {
    get: (key) => {
      if (Object.prototype.hasOwnProperty.call(local, key)) return local[key];
      if (Object.prototype.hasOwnProperty.call(iterationData, key)) return iterationData[key];
      if (Object.prototype.hasOwnProperty.call(env, key)) return env[key];
      if (Object.prototype.hasOwnProperty.call(collection, key)) return collection[key];
      if (Object.prototype.hasOwnProperty.call(globals, key)) return globals[key];
      return undefined;
    },
    set: (key, value) => localApi.set(key, value),
    unset: (key) => localApi.unset(key),
    has: (key) => variablesApi.get(key) !== undefined,
    replaceIn: (tpl) =>
      String(tpl).replace(/\{\{\s*([^{}]+?)\s*\}\}/g, (match, key) => {
        const v = variablesApi.get(key);
        return v === undefined ? match : v;
      }),
    toObject: () => Object.assign({}, globals, collection, env, iterationData, local),
  };

  const makeHeaders = (pairs) => {
    const list = (pairs || []).map((p) => [String(p[0]), String(p[1])]);
    const find = (name) => {
      const lower = String(name).toLowerCase();
      for (const pair of list) {
        if (pair[0].toLowerCase() === lower) return pair;
      }
      return null;
    };
    const api = {
      get: (name) => {
        const hit = find(name);
        return hit ? hit[1] : undefined;
      },
      has: (name) => !!find(name),
      all: () => list.map((p) => ({ key: p[0], value: p[1] })),
      toObject: () => {
        const out = {};
        list.forEach((p) => {
          out[p[0]] = p[1];
        });
        return out;
      },
      each: (cb) => list.forEach((p) => cb({ key: p[0], value: p[1] })),
      count: () => list.length,
    };
    list.forEach((p) => {
      api[p[0]] = p[1];
    });
    return api;
  };

  /* ----------------------------- chai-like expect ----------------------------- */

  function deepEqual(a, b) {
    if (Object.is(a, b)) return true;
    if (typeof a !== typeof b) return false;
    if (a === null || b === null || typeof a !== 'object') return false;
    if (Array.isArray(a) !== Array.isArray(b)) return false;
    if (Array.isArray(a)) {
      if (a.length !== b.length) return false;
      for (let i = 0; i < a.length; i++) {
        if (!deepEqual(a[i], b[i])) return false;
      }
      return true;
    }
    const ka = Object.keys(a);
    const kb = Object.keys(b);
    if (ka.length !== kb.length) return false;
    for (const k of ka) {
      if (!Object.prototype.hasOwnProperty.call(b, k) || !deepEqual(a[k], b[k])) return false;
    }
    return true;
  }

  function expect(actual, msg) {
    const flags = { negate: false, deep: false, own: false };
    let current = actual;
    const show = (v) => {
      try {
        const s = JSON.stringify(v);
        return s === undefined ? String(v) : s;
      } catch (e) {
        return String(v);
      }
    };
    const fail = (text) => {
      throw new Error((flags.negate ? '不' : '') + text + (msg ? '：' + msg : ''));
    };
    const assert = (cond, text) => {
      if (flags.negate ? cond : !cond) fail(text);
    };
    const api = {
      get to() { return api; },
      get be() { return api; },
      get been() { return api; },
      get is() { return api; },
      get that() { return api; },
      get which() { return api; },
      get and() { return api; },
      get has() { return api; },
      get have() { return api; },
      get with() { return api; },
      get at() { return api; },
      get of() { return api; },
      get same() { return api; },
      get but() { return api; },
      get does() { return api; },
      get still() { return api; },
      get also() { return api; },
      get any() { return api; },
      get all() { return api; },
      get not() { flags.negate = !flags.negate; return api; },
      get deep() { flags.deep = true; return api; },
      get own() { flags.own = true; return api; },

      equal(expected) { assert(flags.deep ? deepEqual(current, expected) : current === expected, `期望 ${show(current)} 等于 ${show(expected)}`); return api; },
      equals(expected) { return api.equal(expected); },
      eq(expected) { return api.equal(expected); },
      eql(expected) { assert(deepEqual(current, expected), `期望 ${show(current)} 深等于 ${show(expected)}`); return api; },
      eqls(expected) { return api.eql(expected); },
      above(n) { assert(typeof current === 'number' && current > n, `期望 ${show(current)} 大于 ${n}`); return api; },
      gt(n) { return api.above(n); },
      greaterThan(n) { return api.above(n); },
      least(n) { assert(typeof current === 'number' && current >= n, `期望 ${show(current)} 大于等于 ${n}`); return api; },
      gte(n) { return api.least(n); },
      below(n) { assert(typeof current === 'number' && current < n, `期望 ${show(current)} 小于 ${n}`); return api; },
      lt(n) { return api.below(n); },
      lessThan(n) { return api.below(n); },
      most(n) { assert(typeof current === 'number' && current <= n, `期望 ${show(current)} 小于等于 ${n}`); return api; },
      lte(n) { return api.most(n); },
      within(a, b) { assert(typeof current === 'number' && current >= a && current <= b, `期望 ${show(current)} 在 ${a}..${b} 之间`); return api; },
      closeTo(expected, delta) { assert(typeof current === 'number' && Math.abs(current - expected) <= delta, `期望 ${show(current)} 接近 ${expected}`); return api; },
      include(v) {
        let ok = false;
        if (typeof current === 'string') ok = current.includes(String(v));
        else if (Array.isArray(current)) ok = current.some((x) => (flags.deep ? deepEqual(x, v) : x === v));
        else if (current && typeof current === 'object' && v && typeof v === 'object') {
          ok = Object.keys(v).every((k) => (flags.deep ? deepEqual(current[k], v[k]) : current[k] === v[k]));
        } else if (current && typeof current === 'object') ok = Object.prototype.hasOwnProperty.call(current, v);
        assert(ok, `期望 ${show(current)} 包含 ${show(v)}`);
        return api;
      },
      includes(v) { return api.include(v); },
      contain(v) { return api.include(v); },
      contains(v) { return api.include(v); },
      match(re) {
        const r = re instanceof RegExp ? re : new RegExp(String(re));
        assert(typeof current === 'string' && r.test(current), `期望 ${show(current)} 匹配 ${String(re)}`);
        return api;
      },
      matches(re) { return api.match(re); },
      string(s) { assert(typeof current === 'string' && current.includes(String(s)), `期望 ${show(current)} 包含字符串 ${show(s)}`); return api; },
      property(name, value) {
        const subject = current;
        const has = subject != null && (flags.own ? Object.prototype.hasOwnProperty.call(subject, name) : name in Object(subject));
        assert(has, `期望 ${show(subject)} 拥有属性 ${name}`);
        if (has) current = subject[name];
        if (arguments.length >= 2 && has) {
          const got = subject[name];
          const ok = flags.deep ? deepEqual(got, value) : got === value;
          assert(ok, `期望属性 ${name} 的值 ${show(got)} 等于 ${show(value)}`);
        }
        return api;
      },
      ownProperty(name, value) {
        flags.own = true;
        return arguments.length >= 2 ? api.property(name, value) : api.property(name);
      },
      lengthOf(n) {
        const len = current == null ? undefined : current.length !== undefined ? current.length : Object.keys(Object(current)).length;
        assert(len === n, `期望 ${show(current)} 长度为 ${n}`);
        return api;
      },
      length(n) { return api.lengthOf(n); },
      oneOf(arr) { assert(Array.isArray(arr) && arr.some((x) => x === current || deepEqual(x, current)), `期望 ${show(current)} 是 ${show(arr)} 之一`); return api; },
      members(arr) {
        const ok = Array.isArray(current) && Array.isArray(arr) && current.length === arr.length && arr.every((x) => current.some((y) => deepEqual(x, y)));
        assert(ok, `期望 ${show(current)} 与 ${show(arr)} 成员一致`);
        return api;
      },
      keys(...names) {
        const list = names.length === 1 && Array.isArray(names[0]) ? names[0] : names;
        const ks = current && typeof current === 'object' ? Object.keys(current) : [];
        assert(list.every((k) => ks.includes(k)), `期望 ${show(current)} 拥有键 ${show(list)}`);
        return api;
      },
      a(type) {
        const t = String(type).toLowerCase();
        let got = current === null ? 'null' : Array.isArray(current) ? 'array' : typeof current;
        if (t === 'regexp') got = current instanceof RegExp ? 'regexp' : got;
        if (t === 'date') got = current instanceof Date ? 'date' : got;
        assert(got === t, `期望 ${show(current)} 类型为 ${type}`);
        return api;
      },
      an(type) { return api.a(type); },
      satisfy(fn) { assert(!!fn(current), `期望 ${show(current)} 满足条件`); return api; },
      throw() {
        let thrown = null;
        try {
          current();
        } catch (e) {
          thrown = e;
        }
        assert(thrown !== null, `期望函数抛出异常`);
        return api;
      },
      respondTo() { return api; },
    };
    const def = (name, fn) => Object.defineProperty(api, name, {
      get() {
        fn();
        return api;
      },
      configurable: true,
    });
    def('true', () => assert(current === true, `期望 ${show(current)} 为 true`));
    def('false', () => assert(current === false, `期望 ${show(current)} 为 false`));
    def('null', () => assert(current === null, `期望 ${show(current)} 为 null`));
    def('undefined', () => assert(current === undefined, `期望 ${show(current)} 为 undefined`));
    def('NaN', () => assert(typeof current === 'number' && Number.isNaN(current), `期望 ${show(current)} 为 NaN`));
    def('ok', () => assert(!!current, `期望 ${show(current)} 为真值`));
    def('exist', () => assert(current !== null && current !== undefined, `期望 ${show(current)} 存在`));
    def('empty', () => {
      let empty = false;
      if (typeof current === 'string' || Array.isArray(current)) empty = current.length === 0;
      else if (current && typeof current === 'object') empty = Object.keys(current).length === 0;
      assert(empty, `期望 ${show(current)} 为空`);
    });
    return api;
  }
  expect.fail = (msg) => {
    throw new Error(msg || '断言失败');
  };

  /* ----------------------------- pm.test / pm.response ----------------------------- */

  function runTest(name, fn) {
    const entry = { name: String(name), passed: true, error: null, _pending: false, _settled: false };
    const settle = (err) => {
      if (entry._settled) return;
      entry._settled = true;
      entry._pending = false;
      if (err) {
        entry.passed = false;
        entry.error = err && err.message ? String(err.message) : String(err);
      }
    };
    state.tests.push(entry);
    try {
      if (typeof fn !== 'function') throw new Error('pm.test 需要传入函数');
      if (fn.length >= 1) {
        entry._pending = true;
        fn((err) => settle(err || null));
      } else {
        const ret = fn();
        if (ret && typeof ret.then === 'function') {
          entry._pending = true;
          ret.then(
            () => settle(null),
            (err) => settle(err || new Error('异步测试失败'))
          );
        } else {
          settle(null);
        }
      }
    } catch (e) {
      settle(e);
    }
    if (entry._pending && !entry._settled) pendingTests.push(entry);
  }
  runTest.skip = () => {};

  function buildResponse(r) {
    if (!r) return undefined;
    const headers = makeHeaders(r.headers || []);
    const bodyText = r.body == null ? '' : String(r.body);
    const res = {
      code: r.code,
      status: r.status,
      reason: () => r.status,
      responseTime: r.response_time_ms,
      responseSize: r.response_size,
      headers: headers,
      text: () => bodyText,
      json: () => JSON.parse(bodyText),
    };
    const to = {
      have: {
        status: (expected) => {
          if (Number(r.code) !== Number(expected)) {
            throw new Error(`期望响应状态码为 ${expected}，实际为 ${r.code}`);
          }
          return to;
        },
        header: (name) => {
          if (!headers.has(name)) throw new Error(`期望响应包含响应头 ${name}`);
          return to;
        },
        jsonBody: () => {
          try {
            JSON.parse(bodyText);
          } catch (e) {
            throw new Error('期望响应体是合法 JSON');
          }
          return to;
        },
      },
      be: {},
    };
    const expectStatus = (test, desc) => {
      if (!test) throw new Error(`期望响应为 ${desc}，实际为 ${r.code}`);
      return to;
    };
    Object.defineProperties(to.be, {
      ok: { get: () => expectStatus(r.code >= 200 && r.code < 300, '2xx') },
      success: { get: () => expectStatus(r.code >= 200 && r.code < 300, '2xx') },
      clientError: { get: () => expectStatus(r.code >= 400 && r.code < 500, '4xx') },
      serverError: { get: () => expectStatus(r.code >= 500, '5xx') },
      error: { get: () => expectStatus(r.code >= 400, '4xx/5xx') },
      withBody: { get: () => expectStatus(bodyText.length > 0, '带响应体') },
    });
    res.to = to;
    res.be = to.be;
    return res;
  }

  function nativeSend(method, url, headers, body) {
    if (typeof __apilogueSendRequest !== 'function') throw new Error('pm.sendRequest 在当前环境不可用');
    const raw = __apilogueSendRequest(String(method || 'GET'), String(url || ''), JSON.stringify(headers || []), body == null ? null : String(body));
    return JSON.parse(String(raw));
  }

  function pmSendRequest(req, callback) {
    let method = 'GET';
    let url = '';
    let headers = [];
    let body = null;
    if (typeof req === 'string') {
      url = req;
    } else if (req && typeof req === 'object') {
      method = req.method || 'GET';
      if (typeof req.url === 'string') url = req.url;
      else if (req.url && typeof req.url === 'object') url = req.url.raw || (req.url.toString ? req.url.toString() : '');
      const h = req.header != null ? req.header : req.headers;
      if (Array.isArray(h)) headers = h.map((x) => (typeof x === 'string' ? x : `${x.key}: ${x.value}`));
      else if (h && typeof h === 'object') headers = Object.keys(h).map((k) => `${k}: ${h[k]}`);
      else if (typeof h === 'string') headers = h.split(/\r?\n/).filter((x) => x.trim());
      if (req.body != null) {
        if (typeof req.body === 'string') body = req.body;
        else if (typeof req.body.raw === 'string') body = req.body.raw;
        else body = JSON.stringify(req.body);
      }
    }
    const hasCallback = typeof callback === 'function';
    let parsed;
    try {
      parsed = nativeSend(method, url, headers, body);
    } catch (e) {
      const err = new Error(`pm.sendRequest 调用失败：${e && e.message ? e.message : String(e)}`);
      if (hasCallback) {
        callback(err, null);
        return;
      }
      return Promise.reject(err);
    }
    if (parsed.error) {
      const err = new Error(String(parsed.error));
      if (hasCallback) {
        callback(err, null);
        return;
      }
      return Promise.reject(err);
    }
    const headersApi = makeHeaders(parsed.headers || []);
    const text = parsed.body == null ? '' : String(parsed.body);
    const response = {
      code: parsed.code,
      status: parsed.status,
      headers: headersApi,
      responseTime: parsed.response_time_ms,
      responseSize: parsed.response_size,
      text: () => text,
      json: () => JSON.parse(text),
    };
    if (hasCallback) {
      callback(null, response);
      return;
    }
    return Promise.resolve(response);
  }

  const reqData = input.request || {};
  const request = {
    method: reqData.method || 'GET',
    url: {
      raw: reqData.url || '',
      toString: () => reqData.url || '',
    },
    headers: makeHeaders(reqData.headers || []),
    body: reqData.body == null ? undefined : reqData.body,
  };

  const responseCookies = (() => {
    const map = {};
    const headers = (input.response && input.response.headers) || [];
    for (const pair of headers) {
      if (!Array.isArray(pair) || pair.length < 2) continue;
      if (String(pair[0]).toLowerCase() !== 'set-cookie') continue;
      const first = String(pair[1]).split(';')[0];
      const eq = first.indexOf('=');
      if (eq <= 0) continue;
      map[first.slice(0, eq).trim()] = first.slice(eq + 1).trim();
    }
    return map;
  })();
  const cookiesApi = {
    get: (name) =>
      Object.prototype.hasOwnProperty.call(responseCookies, String(name))
        ? responseCookies[String(name)]
        : undefined,
    has: (name) => Object.prototype.hasOwnProperty.call(responseCookies, String(name)),
    toObject: () => Object.assign({}, responseCookies),
  };

  /* ----------------------------- flow control (SCR-09 / RUN-05) ----------------------------- */

  const executionApi = {
    setNextRequest: (name) => {
      state.nextRequestSet = true;
      state.nextRequest = name === null || name === undefined ? null : String(name);
      return undefined;
    },
    skipRequest: () => {
      state.skipRequest = true;
      return undefined;
    },
  };

  const pmApi = {
    environment: envApi,
    globals: globalsApi,
    collectionVariables: collectionApi,
    variables: variablesApi,
    iterationData: {
      get: (key) => (Object.prototype.hasOwnProperty.call(iterationData, key) ? iterationData[key] : undefined),
      has: (key) => Object.prototype.hasOwnProperty.call(iterationData, key),
      toObject: () => Object.assign({}, iterationData),
    },
    request: request,
    response: buildResponse(input.response),
    cookies: cookiesApi,
    test: runTest,
    expect: expect,
    sendRequest: pmSendRequest,
    execution: executionApi,
    info: { eventName: input.phase === 'tests' ? 'test' : 'prerequest', iteration: 0, iterationCount: 1 },
  };

  /* ----------------------------- Postman legacy syntax (SCR-13) ----------------------------- */

  const legacyHeaders = input.response ? makeHeaders(input.response.headers || []) : null;
  if (input.response) {
    const bodyText = input.response.body == null ? '' : String(input.response.body);
    globalThis.responseBody = bodyText;
    globalThis.responseCode = {
      code: input.response.code,
      name: input.response.status || '',
      detail: input.response.status || '',
    };
    globalThis.responseHeaders = (input.response.headers || [])
      .map((p) => `${String(p[0])}: ${String(p[1])}`)
      .join('\n');
    globalThis.responseTime = input.response.response_time_ms;
  } else {
    globalThis.responseBody = undefined;
    globalThis.responseCode = undefined;
  }
  const legacyScope = (scope, store) =>
    new Proxy(store, {
      get(target, prop) {
        if (prop === 'toObject') return () => Object.assign({}, target);
        if (typeof prop === 'symbol') return target[prop];
        return target[prop];
      },
      set(target, prop, value) {
        if (typeof prop === 'symbol') return true;
        const key = String(prop);
        const val = value === null ? '' : String(value);
        target[key] = val;
        record(scope, key, val);
        return true;
      },
      deleteProperty(target, prop) {
        if (typeof prop === 'symbol') return true;
        const key = String(prop);
        delete target[key];
        record(scope, key, null);
        return true;
      },
    });
  globalThis.environment = legacyScope('environment', env);
  globalThis.globals = legacyScope('globals', globals);
  globalThis.request = request;
  globalThis.data = Object.assign({}, iterationData);
  globalThis.tests = {};
  globalThis.postman = {
    setEnvironmentVariable: (key, value) => envApi.set(key, value),
    getEnvironmentVariable: (key) => envApi.get(key),
    clearEnvironmentVariable: (key) => envApi.unset(key),
    setGlobalVariable: (key, value) => globalsApi.set(key, value),
    getGlobalVariable: (key) => globalsApi.get(key),
    clearGlobalVariable: (key) => globalsApi.unset(key),
    getResponseHeader: (name) => (legacyHeaders ? legacyHeaders.get(name) : undefined),
    getResponseCookie: (name) => {
      if (!input.response) return undefined;
      const want = String(name);
      for (const pair of input.response.headers || []) {
        if (String(pair[0]).toLowerCase() !== 'set-cookie') continue;
        const first = String(pair[1]).split(';')[0];
        const eq = first.indexOf('=');
        if (eq > 0 && first.slice(0, eq).trim() === want) {
          return { name: want, value: first.slice(eq + 1).trim() };
        }
      }
      return undefined;
    },
    setNextRequest: (name) => executionApi.setNextRequest(name),
  };

  /* ----------------------------- base64 / require() shims (SCR-18) ----------------------------- */

  const B64_CHARS = 'ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/';
  function btoaImpl(input) {
    const str = String(input);
    let out = '';
    for (let i = 0; i < str.length; i += 3) {
      const c1 = str.charCodeAt(i);
      const c2 = i + 1 < str.length ? str.charCodeAt(i + 1) : NaN;
      const c3 = i + 2 < str.length ? str.charCodeAt(i + 2) : NaN;
      if (c1 > 255 || c2 > 255 || c3 > 255) {
        throw new Error('btoa: The string to be encoded contains characters outside of the Latin1 range.');
      }
      const b1 = c1;
      const b2 = isNaN(c2) ? 0 : c2;
      const b3 = isNaN(c3) ? 0 : c3;
      const triplet = (b1 << 16) | (b2 << 8) | b3;
      out += B64_CHARS[(triplet >> 18) & 0x3f];
      out += B64_CHARS[(triplet >> 12) & 0x3f];
      out += isNaN(c2) ? '=' : B64_CHARS[(triplet >> 6) & 0x3f];
      out += isNaN(c3) ? '=' : B64_CHARS[triplet & 0x3f];
    }
    return out;
  }
  function atobImpl(input) {
    let str = String(input).replace(/[\t\n\f\r ]/g, '').replace(/-/g, '+').replace(/_/g, '/');
    while (str.length % 4) str += '=';
    let out = '';
    for (let i = 0; i < str.length; i += 4) {
      const n1 = B64_CHARS.indexOf(str[i]);
      const n2 = B64_CHARS.indexOf(str[i + 1]);
      const n3 = str[i + 2] === '=' ? null : B64_CHARS.indexOf(str[i + 2]);
      const n4 = str[i + 3] === '=' ? null : B64_CHARS.indexOf(str[i + 3]);
      if (n1 < 0 || n2 < 0 || (n3 !== null && n3 < 0) || (n4 !== null && n4 < 0)) {
        throw new Error('atob: invalid base64 input');
      }
      out += String.fromCharCode((n1 << 2) | (n2 >> 4));
      if (n3 !== null) {
        out += String.fromCharCode(((n2 & 15) << 4) | (n3 >> 2));
        if (n4 !== null) out += String.fromCharCode(((n3 & 3) << 6) | n4);
      }
    }
    return out;
  }
  globalThis.btoa = btoaImpl;
  globalThis.atob = atobImpl;

  function utf8ToBinary(str) {
    const s = String(str);
    let out = '';
    for (let i = 0; i < s.length; i++) {
      let cp = s.codePointAt(i);
      if (cp > 0xffff) i++;
      if (cp < 0x80) out += String.fromCharCode(cp);
      else if (cp < 0x800) out += String.fromCharCode(0xc0 | (cp >> 6), 0x80 | (cp & 0x3f));
      else if (cp < 0x10000) out += String.fromCharCode(0xe0 | (cp >> 12), 0x80 | ((cp >> 6) & 0x3f), 0x80 | (cp & 0x3f));
      else out += String.fromCharCode(0xf0 | (cp >> 18), 0x80 | ((cp >> 12) & 0x3f), 0x80 | ((cp >> 6) & 0x3f), 0x80 | (cp & 0x3f));
    }
    return out;
  }
  function binaryToUtf8(bin) {
    let out = '';
    for (let i = 0; i < bin.length; ) {
      const c = bin.charCodeAt(i++);
      if (c < 0x80) out += String.fromCharCode(c);
      else if (c < 0xe0) {
        const c2 = bin.charCodeAt(i++);
        out += String.fromCharCode(((c & 0x1f) << 6) | (c2 & 0x3f));
      } else if (c < 0xf0) {
        const c2 = bin.charCodeAt(i++);
        const c3 = bin.charCodeAt(i++);
        out += String.fromCharCode(((c & 0x0f) << 12) | ((c2 & 0x3f) << 6) | (c3 & 0x3f));
      } else {
        const c2 = bin.charCodeAt(i++);
        const c3 = bin.charCodeAt(i++);
        const c4 = bin.charCodeAt(i++);
        let cp = ((c & 0x07) << 18) | ((c2 & 0x3f) << 12) | ((c3 & 0x3f) << 6) | (c4 & 0x3f);
        cp -= 0x10000;
        out += String.fromCharCode(0xd800 + (cp >> 10), 0xdc00 + (cp & 0x3ff));
      }
    }
    return out;
  }
  function utf8ToBase64(str) {
    return btoaImpl(utf8ToBinary(str));
  }
  function base64ToUtf8(str) {
    return binaryToUtf8(atobImpl(str));
  }
  function utf8Hex(str) {
    const bin = utf8ToBinary(str);
    let out = '';
    for (let i = 0; i < bin.length; i++) out += bin.charCodeAt(i).toString(16).padStart(2, '0');
    return out;
  }

  // ---- uuid ----
  function uuidV4() {
    const bytes = [];
    for (let i = 0; i < 16; i++) bytes.push(Math.floor(Math.random() * 256));
    bytes[6] = (bytes[6] & 0x0f) | 0x40;
    bytes[8] = (bytes[8] & 0x3f) | 0x80;
    const h = bytes.map((b) => b.toString(16).padStart(2, '0'));
    return (
      h[0] + h[1] + h[2] + h[3] + '-' + h[4] + h[5] + '-' + h[6] + h[7] + '-' + h[8] + h[9] + '-' +
      h[10] + h[11] + h[12] + h[13] + h[14] + h[15]
    );
  }
  const uuidModule = {
    v4: uuidV4,
    validate: (v) =>
      /^[0-9a-f]{8}-[0-9a-f]{4}-[1-5][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i.test(String(v)),
    version: (v) => parseInt(String(v).slice(14, 15), 16),
  };

  // ---- crypto-js (digest / HMAC / encoders subset) ----
  const encHex = {
    stringify: (w) =>
      w && typeof w.__hashValue === 'function'
        ? w.__hashValue(false)
        : w && w.__utf8 !== undefined
          ? utf8Hex(w.__utf8)
          : utf8Hex(String(w)),
  };
  const encBase64 = {
    stringify: (w) =>
      w && typeof w.__hashValue === 'function'
        ? w.__hashValue(true)
        : w && w.__utf8 !== undefined
          ? utf8ToBase64(w.__utf8)
          : utf8ToBase64(String(w)),
  };
  const encUtf8 = {
    parse: (s) => ({
      __utf8: String(s),
      toString: (encoder) =>
        encoder === encBase64 ? utf8ToBase64(String(s)) : encoder === encHex ? utf8Hex(String(s)) : String(s),
    }),
    stringify: (w) => (w && w.__utf8 !== undefined ? w.__utf8 : w && typeof w.toString === 'function' ? w.toString() : String(w)),
  };
  function hashResult(algo, msg, key) {
    const obj = {
      __hashValue: (b64) =>
        typeof __apilogueHash === 'function'
          ? __apilogueHash(algo, String(msg), key === undefined || key === null ? null : String(key), !!b64)
          : '',
      toString: (encoder) => obj.__hashValue(encoder === encBase64),
    };
    return obj;
  }
  const unsupportedCrypto = (what) => () => {
    throw new Error(what + ' 暂未兼容（内置 crypto-js 支持 MD5/SHA1/SHA256/SHA512、Hmac* 与 Hex/Base64/Utf8 编码）');
  };
  const CryptoJS = {
    MD5: (msg) => hashResult('md5', msg),
    SHA1: (msg) => hashResult('sha1', msg),
    SHA256: (msg) => hashResult('sha256', msg),
    SHA512: (msg) => hashResult('sha512', msg),
    HmacMD5: (msg, key) => hashResult('hmac-md5', msg, key),
    HmacSHA1: (msg, key) => hashResult('hmac-sha1', msg, key),
    HmacSHA256: (msg, key) => hashResult('hmac-sha256', msg, key),
    HmacSHA512: (msg, key) => hashResult('hmac-sha512', msg, key),
    enc: { Hex: encHex, Base64: encBase64, Utf8: encUtf8 },
    lib: {},
    algo: {},
    AES: { encrypt: unsupportedCrypto('CryptoJS.AES.encrypt'), decrypt: unsupportedCrypto('CryptoJS.AES.decrypt') },
    TripleDES: { encrypt: unsupportedCrypto('CryptoJS.TripleDES.encrypt'), decrypt: unsupportedCrypto('CryptoJS.TripleDES.decrypt') },
  };

  // ---- lodash (common collection / object helpers subset) ----
  const lodashModule = (() => {
    const isArray = Array.isArray;
    const isObject = (v) => v !== null && (typeof v === 'object' || typeof v === 'function');
    const isPlainObject = (v) => Object.prototype.toString.call(v) === '[object Object]';
    const toPath = (path) => {
      if (Array.isArray(path)) return path.map(String);
      return String(path)
        .replace(/\[(\w+)\]/g, '.$1')
        .replace(/^\./, '')
        .split('.')
        .filter((s) => s.length > 0);
    };
    function isEqual(a, b) {
      if (Object.is(a, b)) return true;
      if (typeof a !== typeof b) return false;
      if (a === null || b === null || typeof a !== 'object') return false;
      if (a instanceof Date && b instanceof Date) return a.getTime() === b.getTime();
      if (isArray(a) !== isArray(b)) return false;
      if (isArray(a)) {
        if (a.length !== b.length) return false;
        for (let i = 0; i < a.length; i++) if (!isEqual(a[i], b[i])) return false;
        return true;
      }
      const ka = Object.keys(a);
      const kb = Object.keys(b);
      if (ka.length !== kb.length) return false;
      for (const k of ka) if (!Object.prototype.hasOwnProperty.call(b, k) || !isEqual(a[k], b[k])) return false;
      return true;
    }
    function cloneDeep(v) {
      if (isArray(v)) return v.map(cloneDeep);
      if (v instanceof Date) return new Date(v.getTime());
      if (isPlainObject(v)) {
        const o = {};
        for (const k of Object.keys(v)) o[k] = cloneDeep(v[k]);
        return o;
      }
      return v;
    }
    function get(obj, path, def) {
      let cur = obj;
      for (const key of toPath(path)) {
        if (cur == null) return def;
        cur = cur[key];
      }
      return cur === undefined ? def : cur;
    }
    function has(obj, path) {
      let cur = obj;
      for (const key of toPath(path)) {
        if (cur == null || !Object.prototype.hasOwnProperty.call(Object(cur), key)) return false;
        cur = cur[key];
      }
      return true;
    }
    function set(obj, path, value) {
      const keys = toPath(path);
      let cur = obj;
      for (let i = 0; i < keys.length; i++) {
        const key = keys[i];
        if (i === keys.length - 1) {
          cur[key] = value;
          return obj;
        }
        if (!isObject(cur[key])) cur[key] = /^\d+$/.test(keys[i + 1]) ? [] : {};
        cur = cur[key];
      }
      return obj;
    }
    function unset(obj, path) {
      const keys = toPath(path);
      let cur = obj;
      for (let i = 0; i < keys.length - 1; i++) {
        if (cur == null) return true;
        cur = cur[keys[i]];
      }
      if (cur != null) delete cur[keys[keys.length - 1]];
      return true;
    }
    function iterateeFn(fn) {
      if (fn == null) return (v) => v;
      if (typeof fn === 'function') return fn;
      if (isArray(fn)) {
        if (fn.length >= 2) return (v) => isEqual(get(v, fn[0]), fn[1]);
        return (v) => get(v, fn);
      }
      if (typeof fn === 'string' || typeof fn === 'number') return (v) => get(v, fn);
      if (isObject(fn)) return (v) => Object.keys(fn).every((k) => isEqual(get(v, k), fn[k]));
      return (v) => v;
    }
    const valuesOf = (coll) => (isArray(coll) ? coll.slice() : coll == null ? [] : Object.keys(coll).map((k) => coll[k]));
    const entriesOf = (coll) => (isArray(coll) ? coll.map((v, i) => [i, v]) : coll == null ? [] : Object.keys(coll).map((k) => [k, coll[k]]));
    const lodash = {
      identity: (v) => v,
      noop: () => {},
      constant: (v) => () => v,
      isArray,
      isObject,
      isPlainObject,
      isString: (v) => typeof v === 'string' || v instanceof String,
      isNumber: (v) => typeof v === 'number' || v instanceof Number,
      isBoolean: (v) => typeof v === 'boolean' || v instanceof Boolean,
      isFunction: (v) => typeof v === 'function',
      isNil: (v) => v === null || v === undefined,
      isNull: (v) => v === null,
      isUndefined: (v) => v === undefined,
      isEqual,
      cloneDeep,
      get,
      has,
      set,
      unset,
      keys: (o) => (o == null ? [] : Object.keys(o)),
      values: (o) => valuesOf(o),
      entries: (o) => entriesOf(o),
      toPairs: (o) => entriesOf(o),
      fromPairs: (pairs) => {
        const o = {};
        (pairs || []).forEach((p) => {
          o[p[0]] = p[1];
        });
        return o;
      },
      zipObject: (keys, vals) => {
        const o = {};
        (keys || []).forEach((k, i) => {
          o[k] = (vals || [])[i];
        });
        return o;
      },
      invert: (o) => {
        const out = {};
        Object.keys(o || {}).forEach((k) => {
          out[String(o[k])] = k;
        });
        return out;
      },
      isEmpty: (v) => {
        if (v == null) return true;
        if (typeof v === 'string' || isArray(v)) return v.length === 0;
        if (typeof v === 'object') return Object.keys(v).length === 0;
        return true;
      },
      map: (coll, fn) => {
        const it = iterateeFn(fn);
        return isArray(coll) ? coll.map((v, i) => it(v, i, coll)) : Object.keys(coll || {}).map((k) => it(coll[k], k, coll));
      },
      mapValues: (obj, fn) => {
        const it = iterateeFn(fn);
        const out = {};
        Object.keys(obj || {}).forEach((k) => {
          out[k] = it(obj[k], k, obj);
        });
        return out;
      },
      filter: (coll, fn) => {
        const it = iterateeFn(fn);
        return valuesOf(coll).filter((v, i, a) => it(v, i, a));
      },
      reject: (coll, fn) => {
        const it = iterateeFn(fn);
        return valuesOf(coll).filter((v, i, a) => !it(v, i, a));
      },
      find: (coll, fn) => {
        const it = iterateeFn(fn);
        const arr = valuesOf(coll);
        for (let i = 0; i < arr.length; i++) if (it(arr[i], i, arr)) return arr[i];
        return undefined;
      },
      findIndex: (coll, fn) => {
        const it = iterateeFn(fn);
        const arr = valuesOf(coll);
        for (let i = 0; i < arr.length; i++) if (it(arr[i], i, arr)) return i;
        return -1;
      },
      some: (coll, fn) => {
        const it = iterateeFn(fn);
        return valuesOf(coll).some((v, i, a) => it(v, i, a));
      },
      every: (coll, fn) => {
        const it = iterateeFn(fn);
        return valuesOf(coll).every((v, i, a) => it(v, i, a));
      },
      forEach: (coll, fn) => {
        entriesOf(coll).forEach((p) => fn(p[1], p[0], coll));
        return coll;
      },
      each: (coll, fn) => lodash.forEach(coll, fn),
      reduce(coll, fn, acc) {
        const arr = valuesOf(coll);
        let start = 0;
        if (arguments.length < 3) {
          acc = arr[0];
          start = 1;
        }
        for (let i = start; i < arr.length; i++) acc = fn(acc, arr[i], i, arr);
        return acc;
      },
      includes: (coll, value, fromIndex) => {
        if (typeof coll === 'string') return coll.indexOf(String(value)) >= (fromIndex || 0);
        const arr = valuesOf(coll);
        return arr.slice(fromIndex || 0).some((v) => v === value || isEqual(v, value));
      },
      assign: (target, ...sources) => Object.assign(target, ...sources),
      extend: (target, ...sources) => Object.assign(target, ...sources),
      defaults: (target, ...sources) => {
        for (const src of sources) {
          if (!src) continue;
          for (const k of Object.keys(src)) if (target[k] === undefined) target[k] = src[k];
        }
        return target;
      },
      merge: (target, ...sources) => {
        for (const src of sources) {
          if (!isObject(src)) continue;
          for (const k of Object.keys(src)) {
            const sv = src[k];
            if (isPlainObject(sv) && isPlainObject(target[k])) lodash.merge(target[k], sv);
            else if (isArray(sv)) target[k] = cloneDeep(sv);
            else if (sv !== undefined) target[k] = sv;
          }
        }
        return target;
      },
      pick: (obj, ...keys) => {
        const flat = keys.flat ? keys.flat() : [].concat(...keys);
        const out = {};
        flat.forEach((k) => {
          if (obj != null && Object.prototype.hasOwnProperty.call(obj, k)) out[k] = obj[k];
        });
        return out;
      },
      omit: (obj, ...keys) => {
        const flat = keys.flat ? keys.flat() : [].concat(...keys);
        const out = Object.assign({}, obj);
        flat.forEach((k) => delete out[k]);
        return out;
      },
      uniq: (arr) => {
        const out = [];
        valuesOf(arr).forEach((v) => {
          if (!out.some((x) => x === v || isEqual(x, v))) out.push(v);
        });
        return out;
      },
      uniqBy: (arr, fn) => {
        const it = iterateeFn(fn);
        const seen = [];
        const out = [];
        valuesOf(arr).forEach((v) => {
          const key = it(v);
          if (!seen.some((x) => isEqual(x, key))) {
            seen.push(key);
            out.push(v);
          }
        });
        return out;
      },
      sortBy: (coll, ...iteratees) => {
        const fns = iteratees.length ? iteratees.map(iterateeFn) : [(v) => v];
        return valuesOf(coll)
          .map((v, i) => ({ v, i, keys: fns.map((fn) => fn(v)) }))
          .sort((a, b) => {
            for (let i = 0; i < a.keys.length; i++) {
              const x = a.keys[i];
              const y = b.keys[i];
              if (x < y) return -1;
              if (x > y) return 1;
            }
            return a.i - b.i;
          })
          .map((e) => e.v);
      },
      groupBy: (coll, fn) => {
        const it = iterateeFn(fn);
        const out = {};
        valuesOf(coll).forEach((v) => {
          const k = String(it(v));
          (out[k] = out[k] || []).push(v);
        });
        return out;
      },
      keyBy: (coll, fn) => {
        const it = iterateeFn(fn);
        const out = {};
        valuesOf(coll).forEach((v) => {
          out[String(it(v))] = v;
        });
        return out;
      },
      flatten: (arr) => {
        const out = [];
        valuesOf(arr).forEach((v) => (isArray(v) ? v.forEach((x) => out.push(x)) : out.push(v)));
        return out;
      },
      flattenDeep: (arr) => {
        const out = [];
        (function walk(list) {
          valuesOf(list).forEach((v) => (isArray(v) ? walk(v) : out.push(v)));
        })(arr);
        return out;
      },
      compact: (arr) => valuesOf(arr).filter(Boolean),
      difference: (arr, ...others) => {
        const ban = others.flat ? others.flat() : [].concat(...others);
        return valuesOf(arr).filter((v) => !ban.some((x) => x === v || isEqual(x, v)));
      },
      intersection: (arr, ...others) => {
        const lists = others.map(valuesOf);
        return valuesOf(arr).filter((v) => lists.every((list) => list.some((x) => x === v || isEqual(x, v))));
      },
      union: (...arrays) => lodash.uniq((arrays.flat ? arrays.flat() : [].concat(...arrays))),
      without: (arr, ...values) => valuesOf(arr).filter((v) => !values.some((x) => x === v || isEqual(x, v))),
      first: (arr) => (arr == null ? undefined : arr[0]),
      head: (arr) => (arr == null ? undefined : arr[0]),
      last: (arr) => (arr == null ? undefined : arr[arr.length - 1]),
      nth: (arr, n) => {
        if (arr == null) return undefined;
        return n < 0 ? arr[arr.length + n] : arr[n];
      },
      take: (arr, n) => valuesOf(arr).slice(0, n == null ? 1 : n),
      drop: (arr, n) => valuesOf(arr).slice(n == null ? 1 : n),
      chunk: (arr, size) => {
        const list = valuesOf(arr);
        const n = size == null ? 1 : size;
        const out = [];
        for (let i = 0; i < list.length; i += n) out.push(list.slice(i, i + n));
        return out;
      },
      join: (arr, sep) => valuesOf(arr).join(sep === undefined ? ',' : sep),
      split: (str, sep, limit) => String(str).split(sep).slice(0, limit == null ? undefined : limit),
      trim: (str) => String(str == null ? '' : str).trim(),
      trimStart: (str) => String(str == null ? '' : str).replace(/^\s+/, ''),
      trimEnd: (str) => String(str == null ? '' : str).replace(/\s+$/, ''),
      toLower: (str) => String(str == null ? '' : str).toLowerCase(),
      toUpper: (str) => String(str == null ? '' : str).toUpperCase(),
      lowerCase: (str) => String(str == null ? '' : str).toLowerCase(),
      upperCase: (str) => String(str == null ? '' : str).toUpperCase(),
      capitalize: (str) => {
        const s = String(str == null ? '' : str);
        return s.length ? s[0].toUpperCase() + s.slice(1).toLowerCase() : s;
      },
      camelCase: (str) =>
        String(str == null ? '' : str)
          .replace(/[-_\s]+(.)?/g, (_, c) => (c ? c.toUpperCase() : ''))
          .replace(/^(.)/, (c) => c.toLowerCase()),
      snakeCase: (str) =>
        String(str == null ? '' : str)
          .replace(/([a-z0-9])([A-Z])/g, '$1_$2')
          .replace(/[-\s]+/g, '_')
          .toLowerCase(),
      kebabCase: (str) =>
        String(str == null ? '' : str)
          .replace(/([a-z0-9])([A-Z])/g, '$1-$2')
          .replace(/[_\s]+/g, '-')
          .toLowerCase(),
      startsWith: (str, target) => String(str == null ? '' : str).startsWith(String(target)),
      endsWith: (str, target) => String(str == null ? '' : str).endsWith(String(target)),
      padStart: (str, length, chars) => String(str).padStart(length, chars === undefined ? ' ' : chars),
      padEnd: (str, length, chars) => String(str).padEnd(length, chars === undefined ? ' ' : chars),
      repeat: (str, n) => String(str).repeat(n),
      replace: (str, pattern, replacement) => String(str).replace(pattern, replacement),
      sum: (arr) => valuesOf(arr).reduce((a, b) => a + Number(b || 0), 0),
      sumBy: (arr, fn) => {
        const it = iterateeFn(fn);
        return valuesOf(arr).reduce((a, v) => a + Number(it(v) || 0), 0);
      },
      max: (arr) => {
        const list = valuesOf(arr);
        return list.length ? Math.max.apply(null, list) : undefined;
      },
      min: (arr) => {
        const list = valuesOf(arr);
        return list.length ? Math.min.apply(null, list) : undefined;
      },
      mean: (arr) => {
        const list = valuesOf(arr);
        return list.length ? lodash.sum(list) / list.length : NaN;
      },
      range: (start, end, step) => {
        if (end === undefined) {
          end = start;
          start = 0;
        }
        const out = [];
        const s = step === undefined ? (start < end ? 1 : -1) : step;
        if (s === 0) return out;
        for (let i = start; s > 0 ? i < end : i > end; i += s) out.push(i);
        return out;
      },
      times: (n, fn) => {
        const out = [];
        for (let i = 0; i < n; i++) out.push(typeof fn === 'function' ? fn(i) : undefined);
        return out;
      },
      clamp: (n, lower, upper) => {
        if (upper === undefined) {
          upper = lower;
          lower = undefined;
        }
        return Math.min(Math.max(n, lower === undefined ? -Infinity : lower), upper);
      },
      round: (n, precision) => {
        const p = precision || 0;
        const f = Math.pow(10, p);
        return Math.round(n * f) / f;
      },
      floor: (n) => Math.floor(n),
      ceil: (n) => Math.ceil(n),
      random: (lower, upper) => {
        if (upper === undefined) {
          upper = lower === undefined ? 1 : lower;
          lower = 0;
        }
        return Math.floor(Math.random() * (upper - lower + 1)) + lower;
      },
      debounce: (fn) => {
        const wrapped = (...args) => fn(...args);
        wrapped.cancel = () => {};
        wrapped.flush = () => {};
        return wrapped;
      },
      throttle: (fn) => {
        const wrapped = (...args) => fn(...args);
        wrapped.cancel = () => {};
        return wrapped;
      },
      memoize: (fn, resolver) => {
        const cache = {};
        const wrapped = function (...args) {
          const key = resolver ? String(resolver(...args)) : JSON.stringify(args);
          if (!(key in cache)) cache[key] = fn.apply(this, args);
          return cache[key];
        };
        wrapped.cache = cache;
        return wrapped;
      },
    };
    lodash.default = lodash;
    return lodash;
  })();

  // ---- moment (minimal date formatting / arithmetic subset) ----
  const momentModule = (() => {
    const pad = (n, len) => String(n).padStart(len || 2, '0');
    const DAYS = ['Sunday', 'Monday', 'Tuesday', 'Wednesday', 'Thursday', 'Friday', 'Saturday'];
    const MONTHS = ['January', 'February', 'March', 'April', 'May', 'June', 'July', 'August', 'September', 'October', 'November', 'December'];
    function create(input, utcFlag) {
      let date;
      if (input instanceof Date) date = new Date(input.getTime());
      else if (typeof input === 'number') date = new Date(input);
      else if (input == null) date = new Date();
      else date = new Date(input);
      if (isNaN(date.getTime())) date = new Date(NaN);
      let utc = !!utcFlag;
      const p = () => {
        if (utc) {
          return {
            Y: date.getUTCFullYear(), M: date.getUTCMonth() + 1, D: date.getUTCDate(),
            h: date.getUTCHours(), m: date.getUTCMinutes(), s: date.getUTCSeconds(), ms: date.getUTCMilliseconds(), w: date.getUTCDay(),
            off: 0,
          };
        }
        return {
          Y: date.getFullYear(), M: date.getMonth() + 1, D: date.getDate(),
          h: date.getHours(), m: date.getMinutes(), s: date.getSeconds(), ms: date.getMilliseconds(), w: date.getDay(),
          off: -date.getTimezoneOffset(),
        };
      };
      const shift = (amount, unit) => {
        const a = Number(amount || 0);
        const u = String(unit || '').toLowerCase();
        const d = new Date(date.getTime());
        const set = (fn, val) => (utc ? d['setUTC' + fn](val) : d['set' + fn](val));
        const get = (fn) => (utc ? d['getUTC' + fn]() : d['get' + fn]());
        if (u.startsWith('y')) set('FullYear', get('FullYear') + a);
        else if (u.startsWith('month')) set('Month', get('Month') + a);
        else if (u.startsWith('d')) set('Date', get('Date') + a);
        else if (u.startsWith('h')) set('Hours', get('Hours') + a);
        else if (u.startsWith('minute') || u === 'min') set('Minutes', get('Minutes') + a);
        else if (u.startsWith('s')) set('Seconds', get('Seconds') + a);
        date = d;
        return api;
      };
      const api = {
        format(fmt) {
          const v = p();
          return String(fmt).replace(
            /\[([^\]]*)\]|YYYY|YY|MMMM|MMM|MM|M|DD|D|dddd|ddd|dd|d|HH|H|hh|h|mm|m|ss|s|SSS|ZZ|Z|X|x/g,
            (tok, esc) => {
              if (esc !== undefined) return esc;
              switch (tok) {
                case 'YYYY': return String(v.Y);
                case 'YY': return String(v.Y).slice(-2);
                case 'MMMM': return MONTHS[v.M - 1];
                case 'MMM': return MONTHS[v.M - 1].slice(0, 3);
                case 'MM': return pad(v.M);
                case 'M': return String(v.M);
                case 'DD': return pad(v.D);
                case 'D': return String(v.D);
                case 'dddd': return DAYS[v.w];
                case 'ddd': return DAYS[v.w].slice(0, 3);
                case 'dd': return pad(v.w);
                case 'd': return String(v.w);
                case 'HH': return pad(v.h);
                case 'H': return String(v.h);
                case 'hh': return pad(v.h % 12 === 0 ? 12 : v.h % 12);
                case 'h': return String(v.h % 12 === 0 ? 12 : v.h % 12);
                case 'mm': return pad(v.m);
                case 'm': return String(v.m);
                case 'ss': return pad(v.s);
                case 's': return String(v.s);
                case 'SSS': return pad(v.ms, 3);
                case 'Z': return (v.off >= 0 ? '+' : '-') + pad(Math.floor(Math.abs(v.off) / 60)) + ':' + pad(Math.abs(v.off) % 60);
                case 'ZZ': return (v.off >= 0 ? '+' : '-') + pad(Math.floor(Math.abs(v.off) / 60)) + pad(Math.abs(v.off) % 60);
                case 'X': return String(Math.floor(date.getTime() / 1000));
                case 'x': return String(date.getTime());
                default: return tok;
              }
            }
          );
        },
        utc() { utc = true; return api; },
        local() { utc = false; return api; },
        add(amount, unit) { return shift(amount, unit); },
        subtract(amount, unit) { return shift(-Number(amount || 0), unit); },
        toISOString() { return date.toISOString(); },
        toDate() { return new Date(date.getTime()); },
        unix() { return Math.floor(date.getTime() / 1000); },
        valueOf() { return date.getTime(); },
        clone() { return create(date, utc); },
        isBefore(other) { return date.getTime() < toDate(other).getTime(); },
        isAfter(other) { return date.getTime() > toDate(other).getTime(); },
        isSame(other) { return date.getTime() === toDate(other).getTime(); },
        startOf(unit) {
          const u = String(unit || '').toLowerCase();
          const d = new Date(date.getTime());
          if (u === 'year') { if (utc) { d.setUTCMonth(0, 1); d.setUTCHours(0, 0, 0, 0); } else { d.setMonth(0, 1); d.setHours(0, 0, 0, 0); } }
          else if (u === 'month') { if (utc) { d.setUTCDate(1); d.setUTCHours(0, 0, 0, 0); } else { d.setDate(1); d.setHours(0, 0, 0, 0); } }
          else if (u === 'day') { if (utc) d.setUTCHours(0, 0, 0, 0); else d.setHours(0, 0, 0, 0); }
          else if (u === 'hour') { if (utc) d.setUTCMinutes(0, 0, 0); else d.setMinutes(0, 0, 0); }
          date = d;
          return api;
        },
        endOf(unit) {
          const u = String(unit || '').toLowerCase();
          api.startOf(unit);
          const d = new Date(date.getTime());
          if (u === 'year') { if (utc) d.setUTCMonth(11, 31); else { d.setMonth(11, 31); } }
          else if (u === 'month') { const m = utc ? d.getUTCMonth() : d.getMonth(); if (utc) d.setUTCMonth(m + 1, 0); else d.setMonth(m + 1, 0); }
          else if (u === 'day') { if (utc) d.setUTCHours(23, 59, 59, 999); else d.setHours(23, 59, 59, 999); }
          else if (u === 'hour') { if (utc) d.setUTCMinutes(59, 59, 999); else d.setMinutes(59, 59, 999); }
          date = d;
          return api;
        },
      };
      ['year','month','date','hour','minute','second'].forEach((name) => {
        api[name] = (val) => {
          if (val === undefined) {
            const map = { year: 'FullYear', month: ['Month', 1], date: 'Date', hour: 'Hours', minute: 'Minutes', second: 'Seconds' };
            if (name === 'month') return (utc ? date.getUTCMonth() : date.getMonth()) + 1;
            const fn = map[name];
            return utc ? date['getUTC' + fn]() : date['get' + fn]();
          }
          const map = { year: 'FullYear', month: 'Month', date: 'Date', hour: 'Hours', minute: 'Minutes', second: 'Seconds' };
          const fn = map[name];
          const d = new Date(date.getTime());
          const v = name === 'month' ? Number(val) - 1 : Number(val);
          if (utc) d['setUTC' + fn](v); else d['set' + fn](v);
          date = d;
          return api;
        };
      });
      return api;
    }
    function toDate(other) {
      if (other && typeof other.valueOf === 'function') return new Date(other.valueOf());
      return other instanceof Date ? other : new Date(other);
    }
    const m = (input) => create(input, false);
    m.utc = (input) => create(input, true);
    m.unix = (secs) => create(Number(secs) * 1000, false);
    m.isMoment = (v) => !!(v && typeof v.format === 'function' && typeof v.isBefore === 'function');
    return m;
  })();

  const moduleCache = {};
  globalThis.require = function (name) {
    const raw = String(name == null ? '' : name).trim();
    const key = raw.toLowerCase();
    if (moduleCache[key] !== undefined) return moduleCache[key];
    let mod;
    if (key === 'crypto-js' || key === 'cryptojs') mod = CryptoJS;
    else if (key === 'uuid') mod = uuidModule;
    else if (key === 'uuid/v4') mod = uuidModule.v4;
    else if (key === 'lodash' || key === 'lodash/index' || key === '_') mod = lodashModule;
    else if (key.startsWith('lodash/')) {
      const fnName = raw.slice(7);
      const fn = lodashModule[fnName];
      if (typeof fn !== 'function') throw new Error('lodash 模块不包含 "' + fnName + '"');
      mod = fn;
    } else if (key === 'moment') mod = momentModule;
    else {
      throw new Error('require("' + raw + '") 暂不兼容：Apilogue 沙箱内置 crypto-js（摘要/HMAC）、lodash（常用集合与对象函数）、moment（日期格式化/运算）、uuid；cheerio / xml2js / ajv / tv4 等尚未支持');
    }
    moduleCache[key] = mod;
    return mod;
  };

  globalThis.pm = pmApi;
  globalThis.__apilogueState = state;
  globalThis.__apilogueCollect = () => {
    if (!state._completed && !state.error) {
      state.error = '脚本存在未完成的异步操作（await Promise 未结算）';
    }
    for (const entry of pendingTests) {
      if (!entry._settled) {
        entry._settled = true;
        entry._pending = false;
        entry.passed = false;
        entry.error = entry.error || '异步测试未完成：done() 未被调用或 Promise 未结算';
      }
    }
    const legacyTests = globalThis.tests;
    if (legacyTests && typeof legacyTests === 'object' && !Array.isArray(legacyTests)) {
      for (const name of Object.keys(legacyTests)) {
        const entry = { name: String(name), passed: true, error: null };
        try {
          let value = legacyTests[name];
          if (typeof value === 'function') value = value();
          if (value && typeof value.then === 'function') {
            entry.passed = false;
            entry.error = '旧语法 tests[] 不支持异步断言，请改用 pm.test';
          } else {
            entry.passed = !!value;
            if (!entry.passed) entry.error = '旧语法断言返回 false';
          }
        } catch (e) {
          entry.passed = false;
          entry.error = e && e.message ? String(e.message) : String(e);
        }
        state.tests.push(entry);
      }
    }
    return JSON.stringify({
      tests: state.tests.map((t) => ({ name: t.name, passed: t.passed, error: t.error })),
      logs: state.logs,
      mutations: state.mutations,
      error: state.error,
      next_request_set: state.nextRequestSet,
      next_request: state.nextRequest,
      skip_request: state.skipRequest,
    });
  };
  return state;
})();
