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
  // User script starts at wrapper line PADDING + 3 (lib.rs prepends 50000 blank
  // lines plus a newline before the Promise wrapper), so the user line is
  // `stackLine - 50002` (SCR-12).
  const USER_SCRIPT_LINE_OFFSET = 50002;

  function scriptErrorLine(err) {
    const stack = err && err.stack ? String(err.stack) : '';
    const re = /eval_script:(\d+):\d+/g;
    let m;
    while ((m = re.exec(stack))) {
      const line = parseInt(m[1], 10);
      if (line > USER_SCRIPT_LINE_OFFSET) {
        const userLine = line - USER_SCRIPT_LINE_OFFSET;
        if (userLine > 0) return userLine;
      }
    }
    return null;
  }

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
    const entry = {
      name: String(name),
      passed: true,
      skipped: false,
      error: null,
      line: null,
      _pending: false,
      _settled: false,
    };
    const settle = (err) => {
      if (entry._settled) return;
      entry._settled = true;
      entry._pending = false;
      if (err) {
        entry.passed = false;
        entry.error = err && err.message ? String(err.message) : String(err);
        entry.line = scriptErrorLine(err);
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
  runTest.skip = (name) => {
    state.tests.push({
      name: String(name),
      passed: true,
      skipped: true,
      error: null,
      line: null,
      _pending: false,
      _settled: true,
    });
  };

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

  // ---- crypto-js (digest / HMAC / encoders + AES / TripleDES) ----
  const bytesToBinaryStr = (bytes) => {
    let out = '';
    for (let i = 0; i < bytes.length; i++) out += String.fromCharCode(bytes[i] & 0xff);
    return out;
  };
  const binaryStrToBytes = (bin) => {
    const out = [];
    for (let i = 0; i < bin.length; i++) out.push(bin.charCodeAt(i) & 0xff);
    return out;
  };
  const utf8Bytes = (s) => binaryStrToBytes(utf8ToBinary(String(s)));
  const bytesToHex = (bytes) => {
    let out = '';
    for (let i = 0; i < bytes.length; i++) out += (bytes[i] & 0xff).toString(16).padStart(2, '0');
    return out;
  };
  const hexToBytes = (hex) => {
    const s = String(hex).replace(/\s+/g, '');
    if (s.length % 2 !== 0 || /[^0-9a-fA-F]/.test(s)) throw new Error('CryptoJS：无效的 Hex 字符串');
    const out = [];
    for (let i = 0; i < s.length; i += 2) out.push(parseInt(s.slice(i, i + 2), 16));
    return out;
  };
  const bytesToBase64 = (bytes) => btoaImpl(bytesToBinaryStr(bytes));
  const base64ToBytes = (b64) => binaryStrToBytes(atobImpl(String(b64).trim()));
  const randomBytes = (n) => {
    const count = Math.max(0, Number(n) | 0);
    if (typeof __apilogueRandomHex === 'function') {
      const hex = String(__apilogueRandomHex(count) || '');
      if (hex.length >= count * 2) return hexToBytes(hex.slice(0, count * 2));
    }
    const out = [];
    for (let i = 0; i < count; i++) out.push(Math.floor(Math.random() * 256));
    return out;
  };
  const makeWordArray = (bytes, utf8Hint) => {
    const arr = bytes.slice();
    const obj = {
      __bytes: arr,
      sigBytes: arr.length,
      toString: (encoder) => (encoder ? encoder.stringify(obj) : encHex.stringify(obj)),
      concat: (other) => {
        const merged = obj.__bytes.concat(toBytes(other));
        return makeWordArray(merged);
      },
      clone: () => makeWordArray(obj.__bytes),
    };
    if (utf8Hint !== undefined) obj.__utf8 = utf8Hint;
    return obj;
  };
  const toBytes = (value) => {
    if (typeof value === 'string') return utf8Bytes(value);
    if (value && value.__bytes) return value.__bytes.slice();
    if (value && value.__utf8 !== undefined) return utf8Bytes(value.__utf8);
    if (value && typeof value.__hashValue === 'function') return hexToBytes(value.__hashValue(false));
    throw new Error('CryptoJS：无法将值转换为字节数组');
  };
  const encHex = {
    parse: (hex) => makeWordArray(hexToBytes(hex)),
    stringify: (w) =>
      w && typeof w.__hashValue === 'function'
        ? w.__hashValue(false)
        : w && w.__bytes
          ? bytesToHex(w.__bytes)
          : w && w.__utf8 !== undefined
            ? utf8Hex(w.__utf8)
            : utf8Hex(String(w)),
  };
  const encBase64 = {
    parse: (b64) => makeWordArray(base64ToBytes(b64)),
    stringify: (w) =>
      w && typeof w.__hashValue === 'function'
        ? w.__hashValue(true)
        : w && w.__bytes
          ? bytesToBase64(w.__bytes)
          : w && w.__utf8 !== undefined
            ? utf8ToBase64(w.__utf8)
            : utf8ToBase64(String(w)),
  };
  const encUtf8 = {
    parse: (s) => makeWordArray(utf8Bytes(s), String(s)),
    stringify: (w) => {
      if (w && w.__utf8 !== undefined) return w.__utf8;
      if (w && w.__bytes) return binaryToUtf8(bytesToBinaryStr(w.__bytes));
      if (w && typeof w.__hashValue === 'function') {
        return binaryToUtf8(bytesToBinaryStr(hexToBytes(w.__hashValue(false))));
      }
      return w && typeof w.toString === 'function' ? w.toString() : String(w);
    },
  };
  const latin1Bytes = (s) => {
    const str = String(s);
    const out = [];
    for (let i = 0; i < str.length; i++) out.push(str.charCodeAt(i) & 0xff);
    return out;
  };
  const encLatin1 = {
    parse: (s) => makeWordArray(latin1Bytes(s)),
    stringify: (w) => bytesToBinaryStr(toBytes(w)),
  };
  const utf16Bytes = (s, littleEndian) => {
    const str = String(s);
    const out = [];
    for (let i = 0; i < str.length; i++) {
      const code = str.charCodeAt(i) & 0xffff;
      if (littleEndian) out.push(code & 0xff, (code >>> 8) & 0xff);
      else out.push((code >>> 8) & 0xff, code & 0xff);
    }
    return out;
  };
  const bytesToUtf16 = (bytes, littleEndian) => {
    let out = '';
    for (let i = 0; i + 1 < bytes.length; i += 2) {
      const code = littleEndian
        ? (bytes[i] | (bytes[i + 1] << 8))
        : ((bytes[i] << 8) | bytes[i + 1]);
      out += String.fromCharCode(code & 0xffff);
    }
    return out;
  };
  const encUtf16BE = {
    parse: (s) => makeWordArray(utf16Bytes(s, false)),
    stringify: (w) => bytesToUtf16(toBytes(w), false),
  };
  const encUtf16LE = {
    parse: (s) => makeWordArray(utf16Bytes(s, true)),
    stringify: (w) => bytesToUtf16(toBytes(w), true),
  };
  function hashResultFor(algoFor, msg, key) {
    const obj = {
      __hashValue: (b64) =>
        typeof __apilogueHash === 'function'
          ? __apilogueHash(
              algoFor(),
              String(msg),
              key === undefined || key === null ? null : String(key),
              !!b64
            )
          : '',
      toString: (encoder) => obj.__hashValue(encoder === encBase64),
    };
    return obj;
  }
  function hashResult(algo, msg, key) {
    return hashResultFor(() => algo, msg, key);
  }
  const digestAlgo = (algo) => {
    const fn = (msg) => hashResult(algo, msg);
    fn.__algo = algo;
    return fn;
  };
  const hasherAlgorithm = (hasher) => {
    if (!hasher) return 'sha1';
    if (typeof hasher.__algo === 'string') return hasher.__algo;
    if (typeof hasher === 'string') return hasher;
    return 'sha1';
  };
  const CryptoJS = {
    MD5: digestAlgo('md5'),
    SHA1: digestAlgo('sha1'),
    SHA224: digestAlgo('sha224'),
    SHA256: digestAlgo('sha256'),
    SHA384: digestAlgo('sha384'),
    SHA512: digestAlgo('sha512'),
    SHA3: (msg, cfg) => {
      const length = cfg && cfg.outputLength !== undefined ? Number(cfg.outputLength) : 512;
      const algo =
        length === 224
          ? 'sha3-224'
          : length === 256
            ? 'sha3-256'
            : length === 384
              ? 'sha3-384'
              : length === 512
                ? 'sha3-512'
                : null;
      if (!algo) throw new Error('CryptoJS：SHA3 outputLength 必须为 224 / 256 / 384 / 512');
      return hashResultFor(() => algo, msg);
    },
    RIPEMD160: digestAlgo('ripemd160'),
    HmacMD5: (msg, key) => hashResult('hmac-md5', msg, key),
    HmacSHA1: (msg, key) => hashResult('hmac-sha1', msg, key),
    HmacSHA224: (msg, key) => hashResult('hmac-sha224', msg, key),
    HmacSHA256: (msg, key) => hashResult('hmac-sha256', msg, key),
    HmacSHA384: (msg, key) => hashResult('hmac-sha384', msg, key),
    HmacSHA512: (msg, key) => hashResult('hmac-sha512', msg, key),
    enc: {
      Hex: encHex,
      Base64: encBase64,
      Utf8: encUtf8,
      Latin1: encLatin1,
      Utf16: encUtf16BE,
      Utf16BE: encUtf16BE,
      Utf16LE: encUtf16LE,
    },
    lib: {
      WordArray: {
        create: (words, sigBytes) => {
          const bytes = [];
          if (Array.isArray(words)) {
            for (const word of words) {
              const w = Number(word) >>> 0;
              bytes.push((w >>> 24) & 0xff, (w >>> 16) & 0xff, (w >>> 8) & 0xff, w & 0xff);
            }
          }
          const len = typeof sigBytes === 'number' && sigBytes >= 0 ? Math.min(sigBytes, bytes.length) : bytes.length;
          return makeWordArray(bytes.slice(0, len));
        },
        random: (nBytes) => makeWordArray(randomBytes(Math.max(0, Number(nBytes) | 0))),
      },
      CipherParams: {
        create: (params) => Object.assign({ toString: (encoder) => (encoder ? encoder.stringify(params) : bytesToBase64(params.__bytes || [])) }, params),
      },
    },
    mode: {
      CBC: { name: 'CBC' },
      ECB: { name: 'ECB' },
      CFB: { name: 'CFB' },
      OFB: { name: 'OFB' },
      CTR: { name: 'CTR' },
    },
    pad: {
      Pkcs7: { name: 'Pkcs7' },
      NoPadding: { name: 'NoPadding' },
      ZeroPadding: { name: 'ZeroPadding' },
    },
    format: {
      OpenSSL: {
        stringify: (params) => params.toString(),
        parse: (str) => cipherParamsFromBytes(base64ToBytes(str)),
      },
    },
  };
  CryptoJS.algo = {
    MD5: CryptoJS.MD5,
    SHA1: CryptoJS.SHA1,
    SHA224: CryptoJS.SHA224,
    SHA256: CryptoJS.SHA256,
    SHA384: CryptoJS.SHA384,
    SHA512: CryptoJS.SHA512,
    RIPEMD160: CryptoJS.RIPEMD160,
  };
  const parseKdfConfig = (cfg, name, defaultHasher) => {
    cfg = cfg || {};
    const keySize = cfg.keySize === undefined ? 4 : Number(cfg.keySize);
    const iterations = cfg.iterations === undefined ? 1 : Number(cfg.iterations);
    if (!isFinite(keySize) || keySize <= 0 || Math.floor(keySize) <= 0) {
      throw new Error('CryptoJS：' + name + ' keySize 无效');
    }
    if (!isFinite(iterations) || iterations < 1) {
      throw new Error('CryptoJS：' + name + ' iterations 无效');
    }
    return {
      algorithm: hasherAlgorithm(cfg.hasher || defaultHasher),
      keyBytes: Math.floor(keySize) * 4,
      iterations: Math.floor(iterations),
    };
  };
  CryptoJS.PBKDF2 = (password, salt, cfg) => {
    const options = parseKdfConfig(cfg, 'PBKDF2', 'sha1');
    if (typeof __apiloguePbkdf2 !== 'function') {
      throw new Error('CryptoJS：PBKDF2 不可用');
    }
    const hex = String(
      __apiloguePbkdf2(
        options.algorithm,
        bytesToHex(toBytes(password)),
        bytesToHex(toBytes(salt)),
        options.iterations,
        options.keyBytes
      )
    );
    if (!hex) throw new Error('CryptoJS：PBKDF2 不支持算法 ' + options.algorithm);
    return makeWordArray(hexToBytes(hex));
  };
  CryptoJS.EvpKDF = (password, salt, cfg) => {
    const options = parseKdfConfig(cfg, 'EvpKDF', 'md5');
    if (typeof __apilogueEvpKdf !== 'function') {
      throw new Error('CryptoJS：EvpKDF 不可用');
    }
    const hex = String(
      __apilogueEvpKdf(
        options.algorithm,
        bytesToHex(toBytes(password)),
        bytesToHex(toBytes(salt)),
        options.iterations,
        options.keyBytes
      )
    );
    if (!hex) throw new Error('CryptoJS：EvpKDF 不支持算法 ' + options.algorithm);
    return makeWordArray(hexToBytes(hex));
  };

  function nativeCipherCall(request) {
    if (typeof __apilogueCipher !== 'function') {
      throw new Error('CryptoJS 加密 / 解密不可用：缺少原生加密支持');
    }
    const response = JSON.parse(__apilogueCipher(JSON.stringify(request)));
    if (!response.ok) throw new Error(response.error || 'CryptoJS 加密 / 解密失败');
    return hexToBytes(response.hex || '');
  }
  function cipherParamsFromBytes(payloadBytes) {
    let saltBytes = null;
    let cipherBytes = payloadBytes.slice();
    if (
      cipherBytes.length >= 16 &&
      cipherBytes[0] === 0x53 && cipherBytes[1] === 0x61 && cipherBytes[2] === 0x6c && cipherBytes[3] === 0x74 &&
      cipherBytes[4] === 0x65 && cipherBytes[5] === 0x64 && cipherBytes[6] === 0x5f && cipherBytes[7] === 0x5f
    ) {
      saltBytes = cipherBytes.slice(8, 16);
      cipherBytes = cipherBytes.slice(16);
    }
    return { __bytes: payloadBytes.slice(), ciphertext: makeWordArray(cipherBytes), salt: saltBytes ? makeWordArray(saltBytes) : undefined };
  }
  function cipherEncrypt(algorithm, message, key, cfg) {
    cfg = cfg || {};
    const mode = (cfg.mode && cfg.mode.name) || 'CBC';
    const padding = (cfg.padding && cfg.padding.name) || 'Pkcs7';
    const isRc4 = algorithm === 'RC4' || algorithm === 'RC4Drop';
    const isRabbit = algorithm === 'Rabbit' || algorithm === 'RabbitLegacy';
    const dataBytes = toBytes(message);
    const request = {
      op: 'encrypt',
      algorithm,
      mode,
      padding,
      data_hex: bytesToHex(dataBytes),
    };
    if (algorithm === 'RC4Drop') {
      const drop = cfg.drop === undefined ? 192 : Number(cfg.drop);
      if (!isFinite(drop) || drop < 0) throw new Error('CryptoJS：RC4Drop drop 参数无效');
      request.drop = Math.floor(drop);
    }
    let saltBytes = null;
    const isPassphrase = typeof key === 'string';
    if (isPassphrase) {
      request.passphrase = key;
      saltBytes = cfg.salt ? toBytes(cfg.salt) : randomBytes(8);
      request.salt_hex = bytesToHex(saltBytes);
    } else {
      request.key_hex = bytesToHex(toBytes(key));
      if (isRabbit) {
        if (cfg.iv) request.iv_hex = bytesToHex(toBytes(cfg.iv));
      } else if (!isRc4 && mode !== 'ECB') {
        const ivBytes = cfg.iv ? toBytes(cfg.iv) : null;
        if (!ivBytes) throw new Error('CryptoJS：' + mode + ' 模式需要提供 iv');
        request.iv_hex = bytesToHex(ivBytes);
      }
    }
    const cipherBytes = nativeCipherCall(request);
    let payloadBytes = cipherBytes;
    if (saltBytes) {
      payloadBytes = [0x53, 0x61, 0x6c, 0x74, 0x65, 0x64, 0x5f, 0x5f].concat(saltBytes, cipherBytes);
    }
    const params = {
      __bytes: payloadBytes,
      ciphertext: makeWordArray(cipherBytes),
      salt: saltBytes ? makeWordArray(saltBytes) : undefined,
      iv: cfg.iv ? makeWordArray(toBytes(cfg.iv)) : undefined,
      key: isPassphrase ? undefined : makeWordArray(toBytes(key)),
      algorithm,
      mode: cfg.mode || CryptoJS.mode.CBC,
      padding: cfg.padding || CryptoJS.pad.Pkcs7,
      toString: (encoder) => (encoder ? encoder.stringify(params) : bytesToBase64(params.__bytes)),
    };
    return params;
  }
  function cipherDecrypt(algorithm, cipherInput, key, cfg) {
    cfg = cfg || {};
    const mode = (cfg.mode && cfg.mode.name) || 'CBC';
    const padding = (cfg.padding && cfg.padding.name) || 'Pkcs7';
    const isRc4 = algorithm === 'RC4' || algorithm === 'RC4Drop';
    const isRabbit = algorithm === 'Rabbit' || algorithm === 'RabbitLegacy';
    let cipherBytes;
    let saltBytes = null;
    let ivObj = cfg.iv || null;
    if (cipherInput && typeof cipherInput === 'object' && cipherInput.ciphertext) {
      cipherBytes = toBytes(cipherInput.ciphertext);
      if (cipherInput.salt) saltBytes = toBytes(cipherInput.salt);
      if (!ivObj && cipherInput.iv) ivObj = cipherInput.iv;
    } else {
      const payload = typeof cipherInput === 'string' ? base64ToBytes(cipherInput) : toBytes(cipherInput);
      let parsed = cipherParamsFromBytes(payload);
      cipherBytes = parsed.ciphertext.__bytes;
      if (parsed.salt) saltBytes = parsed.salt.__bytes;
    }
    const request = {
      op: 'decrypt',
      algorithm,
      mode,
      padding,
      data_hex: bytesToHex(cipherBytes),
    };
    if (algorithm === 'RC4Drop') {
      const drop = cfg.drop === undefined ? 192 : Number(cfg.drop);
      if (!isFinite(drop) || drop < 0) throw new Error('CryptoJS：RC4Drop drop 参数无效');
      request.drop = Math.floor(drop);
    }
    if (typeof key === 'string') {
      request.passphrase = key;
      if (!saltBytes) throw new Error('CryptoJS：密文缺少 OpenSSL salt，无法使用口令解密');
      request.salt_hex = bytesToHex(saltBytes);
    } else {
      request.key_hex = bytesToHex(toBytes(key));
      if (isRabbit) {
        if (ivObj) request.iv_hex = bytesToHex(toBytes(ivObj));
      } else if (!isRc4 && mode !== 'ECB') {
        if (!ivObj) throw new Error('CryptoJS：' + mode + ' 模式需要提供 iv');
        request.iv_hex = bytesToHex(toBytes(ivObj));
      }
    }
    const plain = nativeCipherCall(request);
    return makeWordArray(plain);
  }
  CryptoJS.AES = {
    encrypt: (message, key, cfg) => cipherEncrypt('AES', message, key, cfg),
    decrypt: (cipherInput, key, cfg) => cipherDecrypt('AES', cipherInput, key, cfg),
  };
  CryptoJS.TripleDES = {
    encrypt: (message, key, cfg) => cipherEncrypt('TripleDES', message, key, cfg),
    decrypt: (cipherInput, key, cfg) => cipherDecrypt('TripleDES', cipherInput, key, cfg),
  };
  CryptoJS.RC4 = {
    encrypt: (message, key, cfg) => cipherEncrypt('RC4', message, key, cfg),
    decrypt: (cipherInput, key, cfg) => cipherDecrypt('RC4', cipherInput, key, cfg),
  };
  CryptoJS.RC4Drop = {
    encrypt: (message, key, cfg) => cipherEncrypt('RC4Drop', message, key, cfg),
    decrypt: (cipherInput, key, cfg) => cipherDecrypt('RC4Drop', cipherInput, key, cfg),
  };
  CryptoJS.Rabbit = {
    encrypt: (message, key, cfg) => cipherEncrypt('Rabbit', message, key, cfg),
    decrypt: (cipherInput, key, cfg) => cipherDecrypt('Rabbit', cipherInput, key, cfg),
  };
  CryptoJS.RabbitLegacy = {
    encrypt: (message, key, cfg) => cipherEncrypt('RabbitLegacy', message, key, cfg),
    decrypt: (cipherInput, key, cfg) => cipherDecrypt('RabbitLegacy', cipherInput, key, cfg),
  };
  CryptoJS.DES = {
    encrypt: (message, key, cfg) => cipherEncrypt('DES', message, key, cfg),
    decrypt: (cipherInput, key, cfg) => cipherDecrypt('DES', cipherInput, key, cfg),
  };
  CryptoJS.Blowfish = {
    encrypt: (message, key, cfg) => cipherEncrypt('Blowfish', message, key, cfg),
    decrypt: (cipherInput, key, cfg) => cipherDecrypt('Blowfish', cipherInput, key, cfg),
  };
  const progressiveBlockSizes = { AES: 16, TripleDES: 8, DES: 8, Blowfish: 8 };
  const progressiveKdfSizes = {
    AES: [32, 16],
    TripleDES: [24, 8],
    DES: [8, 8],
    Blowfish: [16, 8],
    RC4: [32, 0],
    RC4Drop: [32, 0],
    Rabbit: [16, 8],
    RabbitLegacy: [16, 8],
  };
  const incrementCounterBlock = (counter) => {
    for (let i = counter.length - 1; i >= 0; i--) {
      counter[i] = (counter[i] + 1) & 0xff;
      if (counter[i] !== 0) break;
    }
  };
  function makeProgressiveCipher(name, encrypt, key, cfg) {
    cfg = cfg || {};
    const blockSize = progressiveBlockSizes[name] || 0;
    const isStream = blockSize === 0;
    const mode = (cfg.mode && cfg.mode.name) || 'CBC';
    const padding = (cfg.padding && cfg.padding.name) || 'Pkcs7';
    const kdfSizes = progressiveKdfSizes[name] || [32, 0];
    const isPassphrase = typeof key === 'string';
    const pending = [];
    let finished = false;
    let material = null;
    let iv = [];
    let streamOffset = 0;
    let keystreamCache = [];
    let zeroTail = [];

    const deriveMaterial = (saltOverride) => {
      if (material) return;
      if (isPassphrase) {
        const salt = saltOverride
          ? saltOverride
          : cfg.salt
            ? toBytes(cfg.salt)
            : randomBytes(8);
        const total = kdfSizes[0] + kdfSizes[1];
        const derived = toBytes(
          CryptoJS.EvpKDF(key, makeWordArray(salt), {
            keySize: total / 4,
            hasher: CryptoJS.MD5,
          })
        );
        material = {
          key: derived.slice(0, kdfSizes[0]),
          iv: derived.slice(kdfSizes[0], total),
        };
      } else {
        material = {
          key: toBytes(key),
          iv: cfg.iv ? toBytes(cfg.iv) : [],
        };
      }
      if ((name === 'RC4' || name === 'RC4Drop') && material.key.length === 0) {
        throw new Error('CryptoJS：RC4 密钥不能为空');
      }
      if (name === 'RC4Drop') {
        const drop = cfg.drop === undefined ? 192 : Number(cfg.drop);
        if (!isFinite(drop) || drop < 0) throw new Error('CryptoJS：RC4Drop drop 参数无效');
      }
      if (!isStream) {
        if (mode !== 'ECB' && material.iv.length !== blockSize) {
          if (!isPassphrase && !cfg.iv) {
            throw new Error('CryptoJS：' + mode + ' 模式需要提供 iv');
          }
          throw new Error(
            'CryptoJS：' +
              mode +
              ' 模式 IV 长度必须为 ' +
              blockSize +
              ' 字节（实际 ' +
              material.iv.length +
              ' 字节）'
          );
        }
        iv = material.iv.slice();
      }
    };

    const ensureMaterial = (flush) => {
      if (material) return true;
      if (!(isPassphrase && !encrypt)) {
        deriveMaterial();
        return true;
      }
      if (cfg.salt) {
        deriveMaterial(toBytes(cfg.salt));
        return true;
      }
      if (pending.length < 16) {
        if (flush) throw new Error('CryptoJS：密文缺少 OpenSSL salt，无法使用口令解密');
        return false;
      }
      const magic = [0x53, 0x61, 0x6c, 0x74, 0x65, 0x64, 0x5f, 0x5f];
      for (let i = 0; i < 8; i++) {
        if (pending[i] !== magic[i]) {
          throw new Error('CryptoJS：密文缺少 OpenSSL salt，无法使用口令解密');
        }
      }
      const salt = pending.slice(8, 16);
      pending.splice(0, 16);
      deriveMaterial(salt);
      return true;
    };

    const streamKeystream = (length) => {
      const zeros = [];
      for (let i = 0; i < length; i++) zeros.push(0);
      const request = {
        op: 'encrypt',
        algorithm: name,
        mode: '',
        padding: '',
        key_hex: bytesToHex(material.key),
        data_hex: bytesToHex(zeros),
      };
      if (name === 'RC4Drop') {
        const drop = cfg.drop === undefined ? 192 : Number(cfg.drop);
        request.drop = Math.floor(drop);
      }
      if ((name === 'Rabbit' || name === 'RabbitLegacy') && material.iv.length > 0) {
        request.iv_hex = bytesToHex(material.iv);
      }
      return nativeCipherCall(request);
    };

    const xorStream = (bytes) => {
      if (bytes.length === 0) return [];
      const needed = streamOffset + bytes.length;
      if (keystreamCache.length < needed) {
        keystreamCache = streamKeystream(needed);
      }
      const out = [];
      for (let i = 0; i < bytes.length; i++) {
        out.push((bytes[i] ^ keystreamCache[streamOffset + i]) & 0xff);
      }
      streamOffset += bytes.length;
      return out;
    };

    const transformBlock = (block) => {
      const request = {
        op: encrypt ? 'encrypt' : 'decrypt',
        algorithm: name,
        mode,
        padding: 'NoPadding',
        key_hex: bytesToHex(material.key),
        data_hex: bytesToHex(block),
      };
      if (mode !== 'ECB') request.iv_hex = bytesToHex(iv);
      const output = nativeCipherCall(request);
      if (mode === 'CBC' || mode === 'CFB') {
        iv = encrypt ? output.slice() : block.slice();
      } else if (mode === 'OFB') {
        iv = [];
        for (let i = 0; i < block.length; i++) iv.push((block[i] ^ output[i]) & 0xff);
      } else if (mode === 'CTR') {
        incrementCounterBlock(iv);
      }
      return output;
    };

    const emitZeroTrimmed = (plain, out) => {
      let last = plain.length - 1;
      while (last >= 0 && plain[last] === 0) last--;
      if (last < 0) {
        for (let i = 0; i < plain.length; i++) zeroTail.push(plain[i]);
        return;
      }
      for (let i = 0; i < zeroTail.length; i++) out.push(zeroTail[i]);
      zeroTail = [];
      for (let i = 0; i <= last; i++) out.push(plain[i]);
      for (let i = last + 1; i < plain.length; i++) zeroTail.push(plain[i]);
    };

    const processQueued = (flush) => {
      const out = [];
      if (!ensureMaterial(flush)) return out;
      if (isStream) {
        const bytes = pending.splice(0, pending.length);
        const transformed = xorStream(bytes);
        for (let i = 0; i < transformed.length; i++) out.push(transformed[i]);
        return out;
      }
      const paddingLower = padding.toLowerCase();
      if (encrypt) {
        while (pending.length >= blockSize) {
          const block = pending.splice(0, blockSize);
          const transformed = transformBlock(block);
          for (let i = 0; i < transformed.length; i++) out.push(transformed[i]);
        }
        if (flush) {
          const tail = pending.splice(0, pending.length);
          if (paddingLower === 'pkcs7' || padding === '') {
            const pad = blockSize - (tail.length % blockSize);
            for (let i = 0; i < pad; i++) tail.push(pad);
          } else if (paddingLower === 'nopadding') {
            if (tail.length !== 0) {
              throw new Error(
                'CryptoJS：NoPadding 数据长度必须是块大小 ' + blockSize + ' 的整数倍'
              );
            }
          } else if (paddingLower === 'zeropadding') {
            const rem = tail.length % blockSize;
            if (rem !== 0) for (let i = 0; i < blockSize - rem; i++) tail.push(0);
          } else {
            throw new Error('CryptoJS：不支持的填充方式 `' + padding + '`');
          }
          while (tail.length >= blockSize) {
            const block = tail.splice(0, blockSize);
            const transformed = transformBlock(block);
            for (let i = 0; i < transformed.length; i++) out.push(transformed[i]);
          }
        }
        return out;
      }
      const padded = paddingLower === 'pkcs7' || padding === '';
      while (pending.length >= (padded ? blockSize + 1 : blockSize)) {
        const block = pending.splice(0, blockSize);
        const plain = transformBlock(block);
        if (paddingLower === 'zeropadding') {
          emitZeroTrimmed(plain, out);
        } else {
          for (let i = 0; i < plain.length; i++) out.push(plain[i]);
        }
      }
      if (!flush) return out;
      if (pending.length > 0 && pending.length < blockSize) {
        throw new Error('CryptoJS：数据长度必须是块大小 ' + blockSize + ' 的整数倍');
      }
      if (paddingLower === 'nopadding') {
        return out;
      }
      if (padded) {
        if (pending.length === 0) throw new Error('CryptoJS：Pkcs7 填充数据为空');
        const block = pending.splice(0, blockSize);
        const plain = transformBlock(block);
        const pad = plain[plain.length - 1];
        if (pad === 0 || pad > blockSize || pad > plain.length) {
          throw new Error('CryptoJS：Pkcs7 填充无效（密钥或 IV 错误？）');
        }
        for (let i = plain.length - pad; i < plain.length; i++) {
          if (plain[i] !== pad) {
            throw new Error('CryptoJS：Pkcs7 填充无效（密钥或 IV 错误？）');
          }
        }
        for (let i = 0; i < plain.length - pad; i++) out.push(plain[i]);
        return out;
      }
      if (paddingLower !== 'zeropadding') {
        throw new Error('CryptoJS：不支持的填充方式 `' + padding + '`');
      }
      return out;
    };

    return {
      process: (data) => {
        if (finished) throw new Error('CryptoJS：Cipher 已结束');
        const bytes = toBytes(data);
        for (let i = 0; i < bytes.length; i++) pending.push(bytes[i]);
        return makeWordArray(processQueued(false));
      },
      finalize: () => {
        if (finished) throw new Error('CryptoJS：Cipher 已结束');
        const out = processQueued(true);
        finished = true;
        return makeWordArray(out);
      },
    };
  }
  function makeStreamCipher(name) {
    return {
      createEncryptor: (key, cfg) => makeProgressiveCipher(name, true, key, cfg),
      createDecryptor: (key, cfg) => makeProgressiveCipher(name, false, key, cfg),
    };
  }
  CryptoJS.algo.AES = makeStreamCipher('AES');
  CryptoJS.algo.TripleDES = makeStreamCipher('TripleDES');
  CryptoJS.algo.RC4 = makeStreamCipher('RC4');
  CryptoJS.algo.RC4Drop = makeStreamCipher('RC4Drop');
  CryptoJS.algo.Rabbit = makeStreamCipher('Rabbit');
  CryptoJS.algo.RabbitLegacy = makeStreamCipher('RabbitLegacy');
  CryptoJS.algo.DES = makeStreamCipher('DES');
  CryptoJS.algo.Blowfish = makeStreamCipher('Blowfish');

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

  /* ----------------------------- built-in require() modules (SCR-18) ----------------------------- */

  function decodeXmlEntities(s) {
    return String(s).replace(/&(#x[0-9a-fA-F]+|#[0-9]+|[a-zA-Z][a-zA-Z0-9]+);/g, (m, e) => {
      if (e[0] === '#') {
        const cp = e[1] === 'x' || e[1] === 'X' ? parseInt(e.slice(2), 16) : parseInt(e.slice(1), 10);
        if (Number.isFinite(cp)) {
          try {
            return String.fromCodePoint(cp);
          } catch (err) {
            return m;
          }
        }
        return m;
      }
      const named = { amp: '&', lt: '<', gt: '>', quot: '"', apos: "'", nbsp: '\u00a0' };
      return Object.prototype.hasOwnProperty.call(named, e) ? named[e] : m;
    });
  }
  function xmlEscapeText(s) {
    return String(s).replace(/&/g, '&amp;').replace(/</g, '&lt;').replace(/>/g, '&gt;');
  }
  function xmlEscapeAttr(s) {
    return xmlEscapeText(s).replace(/"/g, '&quot;').replace(/'/g, '&apos;');
  }

  // ---- cheerio (HTML parsing + CSS selector subset) ----
  const cheerioModule = (() => {
    const VOID_TAGS = new Set(['area', 'base', 'br', 'col', 'embed', 'hr', 'img', 'input', 'link', 'meta', 'param', 'source', 'track', 'wbr']);
    const RAW_TAGS = new Set(['script', 'style']);

    function parseAttributes(raw) {
      const attrs = {};
      const re = /([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;
      let m;
      while ((m = re.exec(raw))) {
        const name = m[1].toLowerCase();
        const val = m[2] !== undefined ? m[2] : m[3] !== undefined ? m[3] : m[4] !== undefined ? m[4] : '';
        attrs[name] = decodeXmlEntities(val);
      }
      return attrs;
    }
    function parseHtml(html) {
      const root = { type: 'root', name: '#root', attribs: {}, children: [], parent: null };
      const input = String(html == null ? '' : html);
      const stack = [root];
      let pos = 0;
      const len = input.length;
      const pushText = (text) => {
        if (!text) return;
        const parent = stack[stack.length - 1];
        const decoded = decodeXmlEntities(text);
        const last = parent.children[parent.children.length - 1];
        if (last && last.type === 'text') last.data += decoded;
        else parent.children.push({ type: 'text', data: decoded, parent });
      };
      while (pos < len) {
        const lt = input.indexOf('<', pos);
        if (lt < 0) {
          pushText(input.slice(pos));
          break;
        }
        if (lt > pos) pushText(input.slice(pos, lt));
        if (input.startsWith('<!--', lt)) {
          const end = input.indexOf('-->', lt + 4);
          pos = end < 0 ? len : end + 3;
          continue;
        }
        if (input.startsWith('<![CDATA[', lt)) {
          const end = input.indexOf(']]>', lt + 9);
          const data = end < 0 ? input.slice(lt + 9) : input.slice(lt + 9, end);
          const parent = stack[stack.length - 1];
          parent.children.push({ type: 'text', data: data, cdata: true, parent });
          pos = end < 0 ? len : end + 3;
          continue;
        }
        if (input.startsWith('<!', lt) || input.startsWith('<?', lt)) {
          const end = input.indexOf('>', lt + 2);
          pos = end < 0 ? len : end + 1;
          continue;
        }
        const gt = input.indexOf('>', lt + 1);
        if (gt < 0) {
          pushText(input.slice(lt));
          break;
        }
        const raw = input.slice(lt + 1, gt);
        pos = gt + 1;
        if (raw[0] === '/') {
          const name = raw.slice(1).trim().toLowerCase();
          for (let i = stack.length - 1; i > 0; i--) {
            if (stack[i].name === name) {
              stack.length = i;
              break;
            }
          }
          continue;
        }
        const selfClose = /\/\s*$/.test(raw);
        const body = selfClose ? raw.replace(/\/\s*$/, '') : raw;
        const nm = /^([^\s/>]+)/.exec(body);
        if (!nm) {
          pushText('<' + raw + '>');
          continue;
        }
        const name = nm[1].toLowerCase();
        const parent = stack[stack.length - 1];
        const el = { type: 'tag', name: name, attribs: parseAttributes(body.slice(nm[0].length)), children: [], parent: parent };
        parent.children.push(el);
        if (selfClose || VOID_TAGS.has(name)) continue;
        if (RAW_TAGS.has(name)) {
          const closeRe = new RegExp('</\\s*' + name + '\\s*>', 'i');
          closeRe.lastIndex = pos;
          const m = closeRe.exec(input);
          const content = input.slice(pos, m ? m.index : len);
          if (content) el.children.push({ type: 'text', data: content, parent: el });
          pos = m ? m.index + m[0].length : len;
          continue;
        }
        stack.push(el);
      }
      return root;
    }
    function serializeChildren(node) {
      return (node.children || []).map(serializeNode).join('');
    }
    function serializeNode(node) {
      if (!node) return '';
      if (node.type === 'text') return node.cdata ? '<![CDATA[' + node.data + ']]>' : xmlEscapeText(node.data || '');
      if (node.type === 'root') return serializeChildren(node);
      if (node.type !== 'tag') return '';
      let out = '<' + node.name;
      for (const k of Object.keys(node.attribs || {})) out += ' ' + k + '="' + xmlEscapeAttr(node.attribs[k]) + '"';
      out += '>';
      if (VOID_TAGS.has(node.name)) return out;
      return out + serializeChildren(node) + '</' + node.name + '>';
    }
    function textOf(node) {
      if (!node) return '';
      if (node.type === 'text') return node.data || '';
      if (node.type === 'root' || node.type === 'tag') return (node.children || []).map(textOf).join('');
      return '';
    }
    function allElements(node, out) {
      const list = out || [];
      if (!node) return list;
      if (node.type === 'tag') list.push(node);
      if (node.children) for (const c of node.children) allElements(c, list);
      return list;
    }
    function descendants(node) {
      const out = [];
      if (node && node.children) for (const c of node.children) allElements(c, out);
      return out;
    }
    function attrValue(el, name) {
      return el && el.attribs && Object.prototype.hasOwnProperty.call(el.attribs, name) ? el.attribs[name] : undefined;
    }
    function hasClass(el, cls) {
      const c = attrValue(el, 'class');
      return c !== undefined && String(c).split(/\s+/).indexOf(cls) >= 0;
    }
    function elementSiblings(el) {
      if (!el || !el.parent) return [];
      return (el.parent.children || []).filter((n) => n.type === 'tag');
    }
    function splitTopLevel(str, sep) {
      const out = [];
      let cur = '', depthBracket = 0, depthParen = 0, quote = null;
      for (let i = 0; i < str.length; i++) {
        const ch = str[i];
        if (quote) {
          cur += ch;
          if (ch === quote) quote = null;
          continue;
        }
        if (ch === '"' || ch === "'") {
          quote = ch;
          cur += ch;
          continue;
        }
        if (ch === '[') depthBracket++;
        else if (ch === ']') depthBracket = Math.max(0, depthBracket - 1);
        else if (ch === '(') depthParen++;
        else if (ch === ')') depthParen = Math.max(0, depthParen - 1);
        if (ch === sep && depthBracket === 0 && depthParen === 0) {
          out.push(cur);
          cur = '';
          continue;
        }
        cur += ch;
      }
      out.push(cur);
      return out.map((s) => s.trim()).filter(Boolean);
    }
    function decodeAttrValue(raw) {
      const v = raw.trim();
      if ((v.startsWith('"') && v.endsWith('"')) || (v.startsWith("'") && v.endsWith("'"))) return decodeXmlEntities(v.slice(1, -1));
      return decodeXmlEntities(v);
    }
    function parseCompound(text) {
      const compound = { tag: null, id: null, classes: [], attrs: [], pseudos: [], setPseudos: [] };
      let i = 0;
      const n = text.length;
      while (i < n) {
        const ch = text[i];
        if (ch === '*') {
          compound.tag = '*';
          i++;
        } else if (ch === '#') {
          let j = i + 1;
          while (j < n && !/[\s.#\[\]:>+~,()]/.test(text[j])) j++;
          compound.id = text.slice(i + 1, j);
          i = j;
        } else if (ch === '.') {
          let j = i + 1;
          while (j < n && !/[\s.#\[\]:>+~,()]/.test(text[j])) j++;
          compound.classes.push(text.slice(i + 1, j));
          i = j;
        } else if (ch === '[') {
          let j = i + 1, quote = null;
          for (; j < n; j++) {
            const c = text[j];
            if (quote) {
              if (c === quote) quote = null;
              continue;
            }
            if (c === '"' || c === "'") quote = c;
            else if (c === ']') break;
          }
          const inner = text.slice(i + 1, j).trim();
          const am = /^([^\s~|^$*!=]+)\s*(?:([~|^$*!]?=)\s*(.*))?$/.exec(inner);
          if (am) {
            compound.attrs.push({
              name: am[1].toLowerCase(),
              op: am[2] || null,
              value: am[3] !== undefined ? decodeAttrValue(am[3]) : null,
            });
          }
          i = j + 1;
        } else if (ch === ':') {
          let j = i + 1;
          while (j < n && /[a-zA-Z0-9_-]/.test(text[j])) j++;
          const name = text.slice(i + 1, j).toLowerCase();
          let arg = null;
          if (text[j] === '(') {
            let depth = 0, quote = null, k = j;
            for (; k < n; k++) {
              const c = text[k];
              if (quote) {
                if (c === quote) quote = null;
                continue;
              }
              if (c === '"' || c === "'") quote = c;
              else if (c === '(') depth++;
              else if (c === ')') {
                depth--;
                if (depth === 0) break;
              }
            }
            arg = text.slice(j + 1, k).trim();
            i = k + 1;
          } else {
            i = j;
          }
          if (name === 'first' || name === 'last' || name === 'eq' || name === 'lt' || name === 'gt') {
            compound.setPseudos.push({ name: name, arg: arg });
          } else {
            compound.pseudos.push({ name: name, arg: arg });
          }
        } else {
          let j = i;
          while (j < n && !/[\s.#\[\]:>+~,()]/.test(text[j])) j++;
          if (j === i) {
            i++;
            continue;
          }
          compound.tag = text.slice(i, j).toLowerCase();
          i = j;
        }
      }
      return compound;
    }
    function parseGroup(group) {
      const steps = [];
      let buf = '', comb = null, i = 0;
      const flush = (nextComb) => {
        const s = buf.trim();
        if (s) {
          steps.push({ compound: parseCompound(s), combinator: steps.length === 0 ? null : comb || ' ' });
          buf = '';
          comb = nextComb;
        } else if (nextComb === '>' || nextComb === '+' || nextComb === '~') {
          comb = nextComb;
        } else if (comb === null) {
          comb = nextComb;
        }
      };
      while (i < group.length) {
        const ch = group[i];
        if (ch === '[' || ch === '(') {
          const open = ch, close = ch === '[' ? ']' : ')';
          let depth = 0, quote = null, j = i;
          for (; j < group.length; j++) {
            const c = group[j];
            if (quote) {
              if (c === quote) quote = null;
              continue;
            }
            if (c === '"' || c === "'") {
              quote = c;
              continue;
            }
            if (c === open) depth++;
            else if (c === close) {
              depth--;
              if (depth === 0) {
                j++;
                break;
              }
            }
          }
          buf += group.slice(i, j);
          i = j;
          continue;
        }
        if (/\s/.test(ch)) {
          if (buf.trim()) flush(' ');
          i++;
          continue;
        }
        if (ch === '>' || ch === '+' || ch === '~') {
          if (buf.trim()) flush(ch);
          else comb = ch;
          i++;
          continue;
        }
        buf += ch;
        i++;
      }
      if (buf.trim()) flush(null);
      return steps;
    }
    function nthMatches(expr, indexOneBased) {
      const e = String(expr || '').trim().toLowerCase();
      if (!e) return false;
      if (e === 'odd') return indexOneBased % 2 === 1;
      if (e === 'even') return indexOneBased % 2 === 0;
      if (/^-?\d+$/.test(e)) return indexOneBased === parseInt(e, 10);
      const m = /^([+-]?\d*)n(?:\s*([+-])\s*(\d+))?$/.exec(e);
      if (m) {
        const a = m[1] === '' || m[1] === '+' ? 1 : m[1] === '-' ? -1 : parseInt(m[1], 10);
        const b = m[3] ? (m[2] === '-' ? -parseInt(m[3], 10) : parseInt(m[3], 10)) : 0;
        if (a === 0) return indexOneBased === b;
        const diff = indexOneBased - b;
        return diff % a === 0 && diff / a >= 0;
      }
      return false;
    }
    function matchesSelector(el, selector, docRoot) {
      if (!el || el.type !== 'tag') return false;
      const root = docRoot || rootOf(el);
      for (const group of splitTopLevel(String(selector || ''), ',')) {
        const steps = parseGroup(group);
        if (steps.length && matchSteps(el, steps, steps.length - 1, root)) return true;
      }
      return false;
    }
    function rootOf(node) {
      let n = node;
      while (n && n.parent) n = n.parent;
      return n || { type: 'root', children: node ? [node] : [], parent: null };
    }
    function matchSteps(el, steps, idx, docRoot) {
      const step = steps[idx];
      if (!matchesCompound(el, step.compound, docRoot)) return false;
      if (idx === 0) return true;
      const comb = step.combinator;
      if (comb === '>') {
        const p = el.parent;
        return p && p.type === 'tag' && matchSteps(p, steps, idx - 1, docRoot);
      }
      if (comb === ' ') {
        let p = el.parent;
        while (p && p.type === 'tag') {
          if (matchSteps(p, steps, idx - 1, docRoot)) return true;
          p = p.parent;
        }
        return false;
      }
      if (comb === '+') {
        const sib = elementSiblings(el);
        const i = sib.indexOf(el);
        return i > 0 && matchSteps(sib[i - 1], steps, idx - 1, docRoot);
      }
      if (comb === '~') {
        const sib = elementSiblings(el);
        const i = sib.indexOf(el);
        for (let k = i - 1; k >= 0; k--) if (matchSteps(sib[k], steps, idx - 1, docRoot)) return true;
        return false;
      }
      return false;
    }
    function matchesCompound(el, c) {
      if (!el || el.type !== 'tag') return false;
      if (c.tag && c.tag !== '*' && el.name !== c.tag) return false;
      if (c.id !== null && attrValue(el, 'id') !== c.id) return false;
      for (const cls of c.classes) if (!hasClass(el, cls)) return false;
      for (const a of c.attrs) {
        const val = attrValue(el, a.name);
        if (a.op === null) {
          if (val === undefined) return false;
          continue;
        }
        if (val === undefined) return false;
        const v = String(val), wanted = a.value;
        if (a.op === '=' && v !== wanted) return false;
        if (a.op === '!=' && v === wanted) return false;
        if (a.op === '^=' && !v.startsWith(wanted)) return false;
        if (a.op === '$=' && !v.endsWith(wanted)) return false;
        if (a.op === '*=' && v.indexOf(wanted) < 0) return false;
        if (a.op === '~=' && v.split(/\s+/).indexOf(wanted) < 0) return false;
        if (a.op === '|=' && !(v === wanted || v.startsWith(wanted + '-'))) return false;
      }
      const siblings = elementSiblings(el);
      const idx = siblings.indexOf(el);
      for (const p of c.pseudos) {
        const name = p.name, arg = p.arg;
        if (name === 'first-child') {
          if (idx !== 0) return false;
        } else if (name === 'last-child') {
          if (idx !== siblings.length - 1) return false;
        } else if (name === 'only-child') {
          if (siblings.length !== 1) return false;
        } else if (name === 'nth-child') {
          if (!nthMatches(arg, idx + 1)) return false;
        } else if (name === 'nth-last-child') {
          if (!nthMatches(arg, siblings.length - idx)) return false;
        } else if (name === 'empty') {
          if ((el.children || []).some((ch) => ch.type === 'tag' || (ch.type === 'text' && ch.data))) return false;
        } else if (name === 'checked') {
          if (attrValue(el, 'checked') === undefined) return false;
        } else if (name === 'selected') {
          if (attrValue(el, 'selected') === undefined) return false;
        } else if (name === 'disabled') {
          if (attrValue(el, 'disabled') === undefined) return false;
        } else if (name === 'enabled') {
          if (attrValue(el, 'disabled') !== undefined) return false;
        } else if (name === 'not') {
          if (matchesSelector(el, arg || '', rootOf(el))) return false;
        } else if (name === 'contains') {
          if (textOf(el).indexOf(arg || '') < 0) return false;
        } else if (name === 'has') {
          if (!descendants(el).some((d) => matchesSelector(d, arg || '', rootOf(el)))) return false;
        }
      }
      return true;
    }
    function applySetPseudos(list, compound) {
      let res = list;
      for (const p of compound.setPseudos || []) {
        if (p.name === 'first') res = res.slice(0, 1);
        else if (p.name === 'last') res = res.length ? [res[res.length - 1]] : [];
        else if (p.name === 'eq') {
          const raw = Number(p.arg || 0);
          const i = raw < 0 ? res.length + raw : raw;
          res = i >= 0 && i < res.length ? [res[i]] : [];
        } else if (p.name === 'lt') {
          const raw = Number(p.arg || 0);
          const i = raw < 0 ? res.length + raw : raw;
          res = res.slice(0, Math.max(0, Math.min(res.length, i)));
        } else if (p.name === 'gt') {
          const raw = Number(p.arg || 0);
          const i = raw < 0 ? res.length + raw : raw;
          res = res.slice(Math.max(0, i + 1));
        }
      }
      return res;
    }
    function queryFromContexts(contexts, selector, docRoot) {
      const order = allElements(docRoot);
      const resultSet = new Set();
      for (const group of splitTopLevel(String(selector || ''), ',')) {
        const steps = parseGroup(group);
        if (!steps.length) continue;
        const first = steps[0];
        let current = [];
        for (const ctx of contexts) {
          const candidates = ctx.type === 'root' ? allElements(ctx) : descendants(ctx);
          for (const el of candidates) if (matchesCompound(el, first.compound)) current.push(el);
        }
        current = applySetPseudos(current, first.compound);
        for (let si = 1; si < steps.length; si++) {
          const step = steps[si];
          const pool = [];
          for (const el of current) {
            if (step.combinator === ' ') pool.push.apply(pool, descendants(el));
            else if (step.combinator === '>') pool.push.apply(pool, (el.children || []).filter((c) => c.type === 'tag'));
            else if (step.combinator === '+') {
              const sib = elementSiblings(el);
              const idx = sib.indexOf(el);
              if (idx >= 0 && idx + 1 < sib.length) pool.push(sib[idx + 1]);
            } else if (step.combinator === '~') {
              const sib = elementSiblings(el);
              const idx = sib.indexOf(el);
              for (let k = idx + 1; k < sib.length; k++) pool.push(sib[k]);
            }
          }
          const seen = new Set();
          const uniq = [];
          for (const el of pool) {
            if (!seen.has(el)) {
              seen.add(el);
              uniq.push(el);
            }
          }
          let next = uniq.filter((el) => matchesCompound(el, step.compound));
          next = applySetPseudos(next, step.compound);
          current = next;
        }
        for (const el of current) resultSet.add(el);
      }
      const res = Array.from(resultSet);
      res.sort((a, b) => order.indexOf(a) - order.indexOf(b));
      return res;
    }
    function Wrapper(nodes, root) {
      this.nodes = (nodes || []).filter(Boolean);
      this.root = root;
      this.length = this.nodes.length;
      for (let i = 0; i < this.nodes.length; i++) this[i] = this.nodes[i];
      this.cheerio = '[cheerio object]';
    }
    Wrapper.prototype._wrap = function (nodes) {
      return new Wrapper(nodes, this.root);
    };
    Wrapper.prototype.get = function (i) {
      if (i === undefined) return this.nodes.slice();
      const idx = i < 0 ? this.nodes.length + i : i;
      return this.nodes[idx];
    };
    Wrapper.prototype.toArray = function () {
      return this.nodes.slice();
    };
    Wrapper.prototype.eq = function (i) {
      const n = this.get(i);
      return this._wrap(n ? [n] : []);
    };
    Wrapper.prototype.first = function () {
      return this._wrap(this.nodes.slice(0, 1));
    };
    Wrapper.prototype.last = function () {
      return this._wrap(this.nodes.length ? [this.nodes[this.nodes.length - 1]] : []);
    };
    Wrapper.prototype.slice = function (a, b) {
      return this._wrap(this.nodes.slice(a, b));
    };
    Wrapper.prototype.each = function (fn) {
      for (let i = 0; i < this.nodes.length; i++) {
        if (fn.call(this.nodes[i], i, this.nodes[i]) === false) break;
      }
      return this;
    };
    Wrapper.prototype.map = function (fn) {
      const out = [];
      for (let i = 0; i < this.nodes.length; i++) {
        const v = fn.call(this.nodes[i], i, this.nodes[i]);
        if (v === null || v === undefined) continue;
        if (Array.isArray(v)) {
          for (const x of v) if (x !== null && x !== undefined) out.push(x);
        } else {
          out.push(v);
        }
      }
      const result = { length: out.length, get: () => out.slice(), toArray: () => out.slice() };
      for (let i = 0; i < out.length; i++) result[i] = out[i];
      return result;
    };
    Wrapper.prototype.find = function (selector) {
      return this._wrap(queryFromContexts(this.nodes, selector, this.root));
    };
    Wrapper.prototype.filter = function (sel) {
      const self = this;
      return this._wrap(
        this.nodes.filter((node, i) => {
          if (typeof sel === 'function') return !!sel.call(node, i, node);
          return node.type === 'tag' && matchesSelector(node, sel, self.root);
        })
      );
    };
    Wrapper.prototype.not = function (sel) {
      const self = this;
      return this._wrap(
        this.nodes.filter((node, i) => {
          if (typeof sel === 'function') return !sel.call(node, i, node);
          return !(node.type === 'tag' && matchesSelector(node, sel, self.root));
        })
      );
    };
    Wrapper.prototype.is = function (sel) {
      if (typeof sel === 'function') return this.nodes.some((n, i) => !!sel.call(n, i, n));
      return this.nodes.some((n) => n.type === 'tag' && matchesSelector(n, sel, this.root));
    };
    Wrapper.prototype.has = function (selector) {
      const self = this;
      return this._wrap(
        this.nodes.filter((node) => node.type === 'tag' && queryFromContexts([node], selector, self.root).length > 0)
      );
    };
    Wrapper.prototype.children = function (selector) {
      let list = [];
      for (const node of this.nodes) {
        if (node.type !== 'tag') continue;
        for (const c of node.children || []) if (c.type === 'tag') list.push(c);
      }
      if (selector) list = list.filter((el) => matchesSelector(el, selector, this.root));
      return this._wrap(list);
    };
    Wrapper.prototype.parent = function () {
      const list = [];
      for (const node of this.nodes) {
        if (node && node.parent && node.parent.type === 'tag' && list.indexOf(node.parent) < 0) list.push(node.parent);
      }
      return this._wrap(list);
    };
    Wrapper.prototype.parents = function (selector) {
      const list = [];
      for (const node of this.nodes) {
        let p = node ? node.parent : null;
        while (p && p.type === 'tag') {
          if (list.indexOf(p) < 0) list.push(p);
          p = p.parent;
        }
      }
      return this._wrap(selector ? list.filter((el) => matchesSelector(el, selector, this.root)) : list);
    };
    Wrapper.prototype.closest = function (selector) {
      const list = [];
      for (const node of this.nodes) {
        let p = node;
        while (p) {
          if (p.type === 'tag' && matchesSelector(p, selector, this.root)) {
            if (list.indexOf(p) < 0) list.push(p);
            break;
          }
          p = p.parent;
        }
      }
      return this._wrap(list);
    };
    Wrapper.prototype.siblings = function (selector) {
      const list = [];
      for (const node of this.nodes) {
        if (!node || !node.parent) continue;
        for (const sib of node.parent.children || []) {
          if (sib.type === 'tag' && sib !== node && list.indexOf(sib) < 0) list.push(sib);
        }
      }
      return this._wrap(selector ? list.filter((el) => matchesSelector(el, selector, this.root)) : list);
    };
    Wrapper.prototype.next = function () {
      const list = [];
      for (const node of this.nodes) {
        const sib = elementSiblings(node);
        const i = sib.indexOf(node);
        if (i >= 0 && i + 1 < sib.length && list.indexOf(sib[i + 1]) < 0) list.push(sib[i + 1]);
      }
      return this._wrap(list);
    };
    Wrapper.prototype.prev = function () {
      const list = [];
      for (const node of this.nodes) {
        const sib = elementSiblings(node);
        const i = sib.indexOf(node);
        if (i > 0 && list.indexOf(sib[i - 1]) < 0) list.push(sib[i - 1]);
      }
      return this._wrap(list);
    };
    Wrapper.prototype.nextAll = function () {
      const list = [];
      for (const node of this.nodes) {
        const sib = elementSiblings(node);
        const i = sib.indexOf(node);
        for (let k = i + 1; k < sib.length; k++) if (list.indexOf(sib[k]) < 0) list.push(sib[k]);
      }
      return this._wrap(list);
    };
    Wrapper.prototype.prevAll = function () {
      const list = [];
      for (const node of this.nodes) {
        const sib = elementSiblings(node);
        const i = sib.indexOf(node);
        for (let k = i - 1; k >= 0; k--) if (list.indexOf(sib[k]) < 0) list.push(sib[k]);
      }
      return this._wrap(list);
    };
    Wrapper.prototype.text = function (value) {
      if (value === undefined) return this.nodes.map((n) => textOf(n)).join('');
      for (const node of this.nodes) {
        if (node.type === 'tag' || node.type === 'root') {
          node.children = [];
          if (String(value) !== '') node.children.push({ type: 'text', data: String(value), parent: node });
        } else if (node.type === 'text') {
          node.data = String(value);
        }
      }
      return this;
    };
    Wrapper.prototype.html = function (value) {
      if (value === undefined) {
        const node = this.nodes[0];
        if (!node) return null;
        if (node.type === 'tag' || node.type === 'root') return serializeChildren(node);
        if (node.type === 'text') return node.data || '';
        return '';
      }
      for (const node of this.nodes) {
        if (node.type === 'tag' || node.type === 'root') {
          const frag = parseHtml(String(value));
          node.children = frag.children || [];
          for (const c of node.children) c.parent = node;
        }
      }
      return this;
    };
    Wrapper.prototype.outerHtml = function () {
      return this.nodes.map((n) => serializeNode(n)).join('');
    };
    Wrapper.prototype.toString = function () {
      return this.outerHtml();
    };
    Wrapper.prototype.attr = function (name, value) {
      if (name && typeof name === 'object') {
        for (const k of Object.keys(name)) this.attr(k, name[k]);
        return this;
      }
      const key = String(name).toLowerCase();
      if (value === undefined) {
        for (const node of this.nodes) {
          if (node.type === 'tag' && Object.prototype.hasOwnProperty.call(node.attribs, key)) return node.attribs[key];
        }
        return undefined;
      }
      for (const node of this.nodes) {
        if (node.type !== 'tag') continue;
        if (value === null) delete node.attribs[key];
        else node.attribs[key] = String(value);
      }
      return this;
    };
    Wrapper.prototype.removeAttr = function (name) {
      const key = String(name).toLowerCase();
      for (const node of this.nodes) if (node.type === 'tag') delete node.attribs[key];
      return this;
    };
    Wrapper.prototype.hasClass = function (cls) {
      return this.nodes.some((node) => node.type === 'tag' && hasClass(node, String(cls)));
    };
    Wrapper.prototype.addClass = function (cls) {
      const add = String(cls).split(/\s+/).filter(Boolean);
      for (const node of this.nodes) {
        if (node.type !== 'tag') continue;
        const cur = String(attrValue(node, 'class') || '').split(/\s+/).filter(Boolean);
        for (const c of add) if (cur.indexOf(c) < 0) cur.push(c);
        node.attribs['class'] = cur.join(' ');
      }
      return this;
    };
    Wrapper.prototype.removeClass = function (cls) {
      const remove = String(cls).split(/\s+/).filter(Boolean);
      for (const node of this.nodes) {
        if (node.type !== 'tag') continue;
        const cur = String(attrValue(node, 'class') || '').split(/\s+/).filter((c) => c && remove.indexOf(c) < 0);
        if (cur.length) node.attribs['class'] = cur.join(' ');
        else delete node.attribs['class'];
      }
      return this;
    };
    Wrapper.prototype.toggleClass = function (cls) {
      return this.hasClass(cls) ? this.removeClass(cls) : this.addClass(cls);
    };
    Wrapper.prototype.prop = function (name, value) {
      const bools = ['checked', 'selected', 'disabled', 'readonly', 'required', 'multiple', 'hidden', 'autofocus'];
      const key = String(name).toLowerCase();
      if (value === undefined) {
        const node = this.nodes.find((n) => n.type === 'tag');
        if (!node) return undefined;
        if (bools.indexOf(key) >= 0) return attrValue(node, key) !== undefined;
        if (key === 'value') return attrValue(node, 'value') !== undefined ? attrValue(node, 'value') : '';
        return attrValue(node, key);
      }
      for (const node of this.nodes) {
        if (node.type !== 'tag') continue;
        if (bools.indexOf(key) >= 0) {
          if (value) node.attribs[key] = key;
          else delete node.attribs[key];
        } else if (value === null) delete node.attribs[key];
        else node.attribs[key] = String(value);
      }
      return this;
    };
    Wrapper.prototype.data = function (name) {
      const raw = this.attr('data-' + String(name));
      if (raw === undefined) return undefined;
      const text = String(raw);
      if (text === 'true') return true;
      if (text === 'false') return false;
      if (text === 'null') return null;
      if (/^-?\d+(\.\d+)?$/.test(text)) return Number(text);
      if ((text.startsWith('{') && text.endsWith('}')) || (text.startsWith('[') && text.endsWith(']'))) {
        try {
          return JSON.parse(text);
        } catch (e) {
          return text;
        }
      }
      return text;
    };
    Wrapper.prototype.val = function (value) {
      if (value === undefined) {
        for (const node of this.nodes) {
          if (node.type !== 'tag') continue;
          if (node.name === 'textarea') return textOf(node);
          return attrValue(node, 'value') !== undefined ? attrValue(node, 'value') : '';
        }
        return undefined;
      }
      for (const node of this.nodes) {
        if (node.type !== 'tag') continue;
        if (node.name === 'textarea') {
          node.children = String(value) === '' ? [] : [{ type: 'text', data: String(value), parent: node }];
        } else {
          node.attribs.value = String(value);
        }
      }
      return this;
    };
    Wrapper.prototype.css = function (name) {
      const node = this.nodes.find((n) => n.type === 'tag');
      if (!node) return undefined;
      const style = String(attrValue(node, 'style') || '');
      for (const part of style.split(';')) {
        const idx = part.indexOf(':');
        if (idx < 0) continue;
        if (part.slice(0, idx).trim().toLowerCase() === String(name).toLowerCase()) return part.slice(idx + 1).trim();
      }
      return undefined;
    };
    function load(html) {
      const root = parseHtml(html);
      function $(arg, context) {
        if (arg === undefined || arg === null || arg === '') return new Wrapper([], root);
        if (arg instanceof Wrapper) return arg;
        if (typeof arg === 'string') {
          const trimmed = arg.trim();
          if (trimmed.startsWith('<')) {
            const frag = parseHtml(trimmed);
            const top = [];
            for (const c of frag.children || []) if (c.type === 'tag') top.push(c);
            return new Wrapper(top, root);
          }
          if (context !== undefined && context !== null) {
            const ctx = $(context);
            return new Wrapper(queryFromContexts(ctx.nodes, trimmed, root), root);
          }
          return new Wrapper(queryFromContexts([root], trimmed, root), root);
        }
        if (Array.isArray(arg)) return new Wrapper(arg.filter((n) => n && (n.type === 'tag' || n.type === 'text')), root);
        if (typeof arg === 'object' && arg.type) return new Wrapper([arg], root);
        return new Wrapper([], root);
      }
      $.root = () => new Wrapper([root], root);
      $.html = (selector) => {
        if (selector === undefined) return serializeNode(root);
        const first = $(selector).get(0);
        return first ? serializeNode(first) : null;
      };
      $.text = () => textOf(root);
      $.contains = (container, contained) => {
        const c = container && container.type ? container : $(container).get(0);
        const d = contained && contained.type ? contained : $(contained).get(0);
        if (!c || !d) return false;
        let p = d.parent;
        while (p) {
          if (p === c) return true;
          p = p.parent;
        }
        return false;
      };
      $.fn = Wrapper.prototype;
      return $;
    }
    load.load = load;
    return load;
  })();

  // ---- xml2js (XML parsing / building subset) ----
  const xml2jsModule = (() => {
    function parseAttributes(raw) {
      const attrs = {};
      const re = /([^\s=/>]+)(?:\s*=\s*(?:"([^"]*)"|'([^']*)'|([^\s"'=<>`]+)))?/g;
      let m;
      while ((m = re.exec(raw))) {
        const val = m[2] !== undefined ? m[2] : m[3] !== undefined ? m[3] : m[4] !== undefined ? m[4] : '';
        attrs[m[1]] = decodeXmlEntities(val);
      }
      return attrs;
    }
    function parseTree(xml) {
      const root = { name: '#root', attrs: {}, children: [], text: '' };
      const stack = [root];
      const input = String(xml == null ? '' : xml);
      let pos = 0;
      const len = input.length;
      const appendText = (text, raw) => {
        if (!text) return;
        stack[stack.length - 1].text += raw ? text : decodeXmlEntities(text);
      };
      while (pos < len) {
        const lt = input.indexOf('<', pos);
        if (lt < 0) {
          appendText(input.slice(pos));
          break;
        }
        if (lt > pos) appendText(input.slice(pos, lt));
        if (input.startsWith('<!--', lt)) {
          const end = input.indexOf('-->', lt + 4);
          pos = end < 0 ? len : end + 3;
          continue;
        }
        if (input.startsWith('<![CDATA[', lt)) {
          const end = input.indexOf(']]>', lt + 9);
          const content = end < 0 ? input.slice(lt + 9) : input.slice(lt + 9, end);
          appendText(content, true);
          pos = end < 0 ? len : end + 3;
          continue;
        }
        if (input.startsWith('<?', lt) || input.startsWith('<!', lt)) {
          const end = input.indexOf('>', lt + 2);
          pos = end < 0 ? len : end + 1;
          continue;
        }
        const gt = input.indexOf('>', lt + 1);
        if (gt < 0) throw new Error('Invalid XML: unclosed tag at position ' + lt);
        const raw = input.slice(lt + 1, gt);
        pos = gt + 1;
        if (raw[0] === '/') {
          const name = raw.slice(1).trim();
          if (stack.length <= 1 || stack[stack.length - 1].name !== name) {
            throw new Error('Invalid XML: unexpected closing tag </' + name + '>');
          }
          stack.pop();
          continue;
        }
        const selfClose = /\/\s*$/.test(raw);
        const body = selfClose ? raw.replace(/\/\s*$/, '') : raw;
        const nm = /^([^\s/>]+)/.exec(body);
        if (!nm) throw new Error('Invalid XML: malformed tag');
        const node = { name: nm[1], attrs: parseAttributes(body.slice(nm[0].length)), children: [], text: '' };
        stack[stack.length - 1].children.push(node);
        if (!selfClose) stack.push(node);
      }
      if (stack.length > 1) throw new Error('Invalid XML: unclosed tag <' + stack[stack.length - 1].name + '>');
      if (!root.children.length) throw new Error('Invalid XML: no root element');
      return root.children[0];
    }
    function normalizeOptions(options) {
      const o = Object.assign(
        {
          explicitArray: true,
          explicitRoot: true,
          explicitCharkey: false,
          mergeAttrs: false,
          attrkey: '$',
          charkey: '_',
          trim: false,
        },
        options || {}
      );
      if (o.attrkey === undefined) o.attrkey = '$';
      if (o.charkey === undefined) o.charkey = '_';
      return o;
    }
    function nodeToValue(node, o) {
      const attrKeys = Object.keys(node.attrs || {});
      const hasAttrs = attrKeys.length > 0;
      const hasChildren = node.children.length > 0;
      let text = node.text || '';
      if (o.trim) text = text.trim();
      if (!hasChildren) {
        if (hasAttrs) {
          const obj = {};
          if (o.mergeAttrs) Object.assign(obj, node.attrs);
          else obj[o.attrkey] = Object.assign({}, node.attrs);
          if (text.trim() !== '' || o.explicitCharkey) obj[o.charkey] = text;
          return obj;
        }
        return text;
      }
      const obj = {};
      if (hasAttrs) {
        if (o.mergeAttrs) Object.assign(obj, node.attrs);
        else obj[o.attrkey] = Object.assign({}, node.attrs);
      }
      if (text.trim() !== '' || o.explicitCharkey) obj[o.charkey] = text;
      for (const child of node.children) {
        const v = nodeToValue(child, o);
        if (o.explicitArray !== false) {
          if (!Array.isArray(obj[child.name])) obj[child.name] = [];
          obj[child.name].push(v);
        } else if (obj[child.name] === undefined) {
          obj[child.name] = v;
        } else if (Array.isArray(obj[child.name])) {
          obj[child.name].push(v);
        } else {
          obj[child.name] = [obj[child.name], v];
        }
      }
      return obj;
    }
    function parseString(xml, options, callback) {
      let opts = options, cb = callback;
      if (typeof options === 'function') {
        cb = options;
        opts = {};
      }
      let result, err = null;
      try {
        const root = parseTree(xml);
        const o = normalizeOptions(opts);
        const value = nodeToValue(root, o);
        if (o.explicitRoot === false) result = value;
        else {
          result = {};
          result[root.name] = value;
        }
      } catch (e) {
        err = e instanceof Error ? e : new Error(String(e));
      }
      if (typeof cb === 'function') {
        cb(err, result);
        return undefined;
      }
      if (err) throw err;
      return result;
    }
    function parseStringPromise(xml, options) {
      return new Promise((resolve, reject) => {
        parseString(xml, options || {}, (err, result) => {
          if (err) reject(err);
          else resolve(result);
        });
      });
    }
    class Builder {
      constructor(options) {
        this.options = Object.assign({ headless: false, rootName: 'root' }, options || {});
      }
      buildObject(obj) {
        const data = obj || {};
        const keys = Object.keys(data);
        let rootName = this.options.rootName || 'root';
        let rootValue = data;
        if (keys.length === 1 && keys[0] !== '$' && keys[0] !== '_' && data[keys[0]] && typeof data[keys[0]] === 'object') {
          rootName = keys[0];
          rootValue = data[rootName];
        }
        const render = (name, value) => {
          if (Array.isArray(value)) return value.map((v) => render(name, v)).join('');
          if (value instanceof Date) return '<' + name + '>' + xmlEscapeText(value.toISOString()) + '</' + name + '>';
          if (value !== null && typeof value === 'object') {
            let attrs = '', text = '', kids = '';
            for (const k of Object.keys(value)) {
              if (k === '$') {
                const a = value[k] || {};
                for (const ak of Object.keys(a)) attrs += ' ' + ak + '="' + xmlEscapeAttr(a[ak]) + '"';
              } else if (k === '_') {
                text = xmlEscapeText(value[k]);
              } else if (value[k] !== undefined && value[k] !== null) {
                const v = value[k];
                if (Array.isArray(v)) for (const item of v) kids += render(k, item);
                else kids += render(k, v);
              }
            }
            return '<' + name + attrs + '>' + text + kids + '</' + name + '>';
          }
          if (value === undefined || value === null) return '<' + name + '/>';
          return '<' + name + '>' + xmlEscapeText(value) + '</' + name + '>';
        };
        const head = this.options.headless ? '' : '<?xml version="1.0" encoding="UTF-8" standalone="yes"?>';
        return head + render(rootName, rootValue);
      }
    }
    return {
      parseString: parseString,
      parseStringPromise: parseStringPromise,
      Builder: Builder,
      Parser: function () {},
    };
  })();

  // ---- JSON Schema validation core shared by ajv / tv4 ----
  const jsonSchemaCore = (() => {
    const BUILTIN_FORMATS = {
      email: /^[^\s@]+@[^\s@]+\.[^\s@]+$/,
      uri: /^[a-zA-Z][a-zA-Z0-9+.-]*:/,
      'uri-reference': /^\S*$/,
      date: /^\d{4}-\d{2}-\d{2}$/,
      time: /^\d{2}:\d{2}:\d{2}(\.\d+)?([Zz]|[+-]\d{2}:?\d{2})?$/,
      'date-time': /^\d{4}-\d{2}-\d{2}[Tt ]\d{2}:\d{2}:\d{2}(\.\d+)?([Zz]|[+-]\d{2}:?\d{2})$/,
      uuid: /^[0-9a-f]{8}-[0-9a-f]{4}-[1-5][0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/i,
      ipv4: /^(\d{1,3}\.){3}\d{1,3}$/,
    };
    function typeOf(data) {
      if (data === null) return 'null';
      if (Array.isArray(data)) return 'array';
      if (typeof data === 'number') return Number.isInteger(data) ? 'integer' : 'number';
      return typeof data;
    }
    function typeMatches(data, type) {
      const t = typeOf(data);
      if (type === 'number') return t === 'number' || t === 'integer';
      if (type === 'integer') return t === 'integer';
      return t === type;
    }
    function pointerEscape(part) {
      return String(part).replace(/~/g, '~0').replace(/\//g, '~1');
    }
    function formatValid(name, value, formats) {
      let def = formats && Object.prototype.hasOwnProperty.call(formats, name) ? formats[name] : BUILTIN_FORMATS[name];
      if (def === undefined) return true;
      if (typeof def === 'function') {
        const res = def(value);
        if (res === false) return false;
        if (typeof res === 'string') return res;
        return true;
      }
      if (def instanceof RegExp) return def.test(String(value));
      return true;
    }
    function resolveRef(ref, root, registry) {
      if (ref === '#') return { value: root, root: root };
      if (ref.startsWith('#/')) {
        const parts = ref.slice(2).split('/').map((p) => decodeURIComponent(p).replace(/~1/g, '/').replace(/~0/g, '~'));
        let cur = root;
        for (const p of parts) {
          if (cur === null || cur === undefined || (typeof cur !== 'object' && typeof cur !== 'function')) return null;
          cur = cur[p];
        }
        return cur === undefined ? null : { value: cur, root: root };
      }
      if (registry && Object.prototype.hasOwnProperty.call(registry, ref)) return { value: registry[ref], root: registry[ref] };
      return null;
    }
    function error(errors, instancePath, schemaPath, keyword, message, params) {
      errors.push({
        instancePath: instancePath,
        schemaPath: schemaPath + '/' + keyword,
        keyword: keyword,
        params: params || {},
        message: message,
      });
    }
    function pushSubErrors(target, sub) {
      for (const e of sub) target.push(e);
    }
    function validateNode(schema, data, root, instancePath, schemaPath, errors, ctx, depth) {
      if (depth > 64) return;
      if (schema === true || schema === undefined || schema === null) return;
      if (schema === false) {
        error(errors, instancePath, schemaPath, 'false schema', 'boolean schema is false');
        return;
      }
      if (typeof schema !== 'object') return;
      if (typeof schema.$ref === 'string') {
        const resolved = resolveRef(schema.$ref, root, ctx.registry);
        if (!resolved) {
          error(errors, instancePath, schemaPath, '$ref', "can't resolve reference " + schema.$ref, { ref: schema.$ref });
        } else {
          validateNode(resolved.value, data, resolved.root, instancePath, schemaPath + '/$ref', errors, ctx, depth + 1);
        }
        return;
      }
      if (schema.nullable === true && data === null) return;
      if (schema.type !== undefined) {
        const types = Array.isArray(schema.type) ? schema.type : [schema.type];
        if (!types.some((t) => typeMatches(data, t))) {
          error(errors, instancePath, schemaPath, 'type', 'must be ' + types.join(','), { type: types.join(',') });
          return;
        }
      }
      if (Array.isArray(schema.enum)) {
        if (!schema.enum.some((v) => deepEqual(v, data))) {
          error(errors, instancePath, schemaPath, 'enum', 'must be equal to one of the allowed values', { allowedValues: schema.enum });
        }
      }
      if (Object.prototype.hasOwnProperty.call(schema, 'const')) {
        if (!deepEqual(schema.const, data)) {
          error(errors, instancePath, schemaPath, 'const', 'must be equal to constant', { allowedValue: schema.const });
        }
      }
      if (Array.isArray(schema.allOf)) {
        for (const sub of schema.allOf) validateNode(sub, data, root, instancePath, schemaPath, errors, ctx, depth + 1);
      }
      if (Array.isArray(schema.anyOf)) {
        let ok = false;
        for (const sub of schema.anyOf) {
          const test = [];
          validateNode(sub, data, root, instancePath, schemaPath, test, ctx, depth + 1);
          if (!test.length) {
            ok = true;
            break;
          }
        }
        if (!ok) error(errors, instancePath, schemaPath, 'anyOf', 'must match a schema in anyOf');
      }
      if (Array.isArray(schema.oneOf)) {
        let count = 0;
        for (const sub of schema.oneOf) {
          const test = [];
          validateNode(sub, data, root, instancePath, schemaPath, test, ctx, depth + 1);
          if (!test.length) count++;
        }
        if (count !== 1) {
          error(errors, instancePath, schemaPath, 'oneOf', 'must match exactly one schema in oneOf', { passingSchemas: count });
        }
      }
      if (schema.not !== undefined) {
        const test = [];
        validateNode(schema.not, data, root, instancePath, schemaPath, test, ctx, depth + 1);
        if (!test.length) error(errors, instancePath, schemaPath, 'not', 'must NOT be valid');
      }
      if (schema.if !== undefined) {
        const test = [];
        validateNode(schema.if, data, root, instancePath, schemaPath, test, ctx, depth + 1);
        if (!test.length) {
          if (schema.then !== undefined) validateNode(schema.then, data, root, instancePath, schemaPath, errors, ctx, depth + 1);
        } else if (schema.else !== undefined) {
          validateNode(schema.else, data, root, instancePath, schemaPath, errors, ctx, depth + 1);
        }
      }
      if (typeof data === 'string') {
        const len = Array.from(data).length;
        if (schema.minLength !== undefined && len < schema.minLength) {
          error(errors, instancePath, schemaPath, 'minLength', 'must NOT have fewer than ' + schema.minLength + ' characters', { limit: schema.minLength });
        }
        if (schema.maxLength !== undefined && len > schema.maxLength) {
          error(errors, instancePath, schemaPath, 'maxLength', 'must NOT have more than ' + schema.maxLength + ' characters', { limit: schema.maxLength });
        }
        if (schema.pattern !== undefined) {
          let re;
          try {
            re = new RegExp(schema.pattern);
          } catch (e) {
            re = null;
          }
          if (re && !re.test(data)) {
            error(errors, instancePath, schemaPath, 'pattern', 'must match pattern "' + schema.pattern + '"', { pattern: schema.pattern });
          }
        }
        if (schema.format !== undefined) {
          const fv = formatValid(schema.format, data, ctx.formats);
          if (fv === false) {
            error(errors, instancePath, schemaPath, 'format', 'must match format "' + schema.format + '"', { format: schema.format });
          } else if (typeof fv === 'string') {
            error(errors, instancePath, schemaPath, 'format', fv, { format: schema.format });
          }
        }
      }
      if (typeof data === 'number') {
        const exclMin = typeof schema.exclusiveMinimum === 'number' ? schema.exclusiveMinimum : schema.exclusiveMinimum === true ? schema.minimum : undefined;
        const exclMax = typeof schema.exclusiveMaximum === 'number' ? schema.exclusiveMaximum : schema.exclusiveMaximum === true ? schema.maximum : undefined;
        const min = typeof schema.exclusiveMinimum === 'number' ? undefined : schema.exclusiveMinimum === true ? undefined : schema.minimum;
        const max = typeof schema.exclusiveMaximum === 'number' ? undefined : schema.exclusiveMaximum === true ? undefined : schema.maximum;
        if (min !== undefined && data < min) error(errors, instancePath, schemaPath, 'minimum', 'must be >= ' + min, { comparison: '>=', limit: min });
        if (max !== undefined && data > max) error(errors, instancePath, schemaPath, 'maximum', 'must be <= ' + max, { comparison: '<=', limit: max });
        if (exclMin !== undefined && data <= exclMin) error(errors, instancePath, schemaPath, 'exclusiveMinimum', 'must be > ' + exclMin, { comparison: '>', limit: exclMin });
        if (exclMax !== undefined && data >= exclMax) error(errors, instancePath, schemaPath, 'exclusiveMaximum', 'must be < ' + exclMax, { comparison: '<', limit: exclMax });
        if (schema.multipleOf !== undefined) {
          const q = data / schema.multipleOf;
          if (schema.multipleOf <= 0 || Math.abs(q - Math.round(q)) > 1e-9) {
            error(errors, instancePath, schemaPath, 'multipleOf', 'must be multiple of ' + schema.multipleOf, { multipleOf: schema.multipleOf });
          }
        }
      }
      if (Array.isArray(data)) {
        if (schema.minItems !== undefined && data.length < schema.minItems) {
          error(errors, instancePath, schemaPath, 'minItems', 'must NOT have fewer than ' + schema.minItems + ' items', { limit: schema.minItems });
        }
        if (schema.maxItems !== undefined && data.length > schema.maxItems) {
          error(errors, instancePath, schemaPath, 'maxItems', 'must NOT have more than ' + schema.maxItems + ' items', { limit: schema.maxItems });
        }
        if (schema.uniqueItems === true) {
          let dup = false;
          for (let i = 0; i < data.length && !dup; i++) for (let j = i + 1; j < data.length; j++) if (deepEqual(data[i], data[j])) { dup = true; break; }
          if (dup) error(errors, instancePath, schemaPath, 'uniqueItems', 'must NOT have duplicate items', { i: 0, j: 0 });
        }
        const items = schema.items !== undefined ? schema.items : schema.prefixItems;
        if (Array.isArray(items)) {
          for (let i = 0; i < data.length; i++) {
            const ip = instancePath + '/' + i;
            if (i < items.length) validateNode(items[i], data[i], root, ip, schemaPath + '/items/' + i, errors, ctx, depth + 1);
            else if (schema.additionalItems === false) error(errors, ip, schemaPath, 'additionalItems', 'must NOT have more than ' + items.length + ' items', { limit: items.length });
            else if (schema.additionalItems && typeof schema.additionalItems === 'object') validateNode(schema.additionalItems, data[i], root, ip, schemaPath + '/additionalItems', errors, ctx, depth + 1);
          }
        } else if (items !== undefined) {
          for (let i = 0; i < data.length; i++) validateNode(items, data[i], root, instancePath + '/' + i, schemaPath + '/items', errors, ctx, depth + 1);
        }
        if (schema.contains !== undefined) {
          let found = false;
          for (let i = 0; i < data.length; i++) {
            const test = [];
            validateNode(schema.contains, data[i], root, instancePath + '/' + i, schemaPath + '/contains', test, ctx, depth + 1);
            if (!test.length) { found = true; break; }
          }
          if (!found) error(errors, instancePath, schemaPath, 'contains', 'must contain at least 1 valid item(s)', { minContains: 1 });
        }
      }
      if (data !== null && typeof data === 'object' && !Array.isArray(data)) {
        const keys = Object.keys(data);
        if (schema.minProperties !== undefined && keys.length < schema.minProperties) {
          error(errors, instancePath, schemaPath, 'minProperties', 'must NOT have fewer than ' + schema.minProperties + ' properties', { limit: schema.minProperties });
        }
        if (schema.maxProperties !== undefined && keys.length > schema.maxProperties) {
          error(errors, instancePath, schemaPath, 'maxProperties', 'must NOT have more than ' + schema.maxProperties + ' properties', { limit: schema.maxProperties });
        }
        if (Array.isArray(schema.required)) {
          for (const req of schema.required) {
            if (!Object.prototype.hasOwnProperty.call(data, req)) {
              error(errors, instancePath, schemaPath, 'required', "must have required property '" + req + "'", { missingProperty: req });
            }
          }
        }
        const props = schema.properties || {};
        const patterns = schema.patternProperties || {};
        const matched = new Set();
        const checkProp = (key, subschema, schemaSubPath) => {
          if (matched.has(key)) return;
          matched.add(key);
          validateNode(subschema, data[key], root, instancePath + '/' + pointerEscape(key), schemaPath + schemaSubPath, errors, ctx, depth + 1);
        };
        for (const key of Object.keys(props)) {
          if (Object.prototype.hasOwnProperty.call(data, key)) checkProp(key, props[key], '/properties/' + pointerEscape(key));
        }
        for (const pat of Object.keys(patterns)) {
          let re;
          try {
            re = new RegExp(pat);
          } catch (e) {
            re = null;
          }
          if (!re) continue;
          for (const key of keys) if (re.test(key) && !matched.has(key)) checkProp(key, patterns[pat], '/patternProperties/' + pointerEscape(pat));
        }
        for (const key of keys) {
          if (matched.has(key)) continue;
          if (schema.additionalProperties === false) {
            error(errors, instancePath, schemaPath, 'additionalProperties', 'must NOT have additional properties', { additionalProperty: key });
          } else if (schema.additionalProperties && typeof schema.additionalProperties === 'object') {
            validateNode(schema.additionalProperties, data[key], root, instancePath + '/' + pointerEscape(key), schemaPath + '/additionalProperties', errors, ctx, depth + 1);
          }
          matched.add(key);
        }
        if (schema.propertyNames !== undefined) {
          for (const key of keys) validateNode(schema.propertyNames, key, root, instancePath + '/' + pointerEscape(key), schemaPath + '/propertyNames', errors, ctx, depth + 1);
        }
        if (schema.dependencies && typeof schema.dependencies === 'object') {
          for (const key of Object.keys(schema.dependencies)) {
            if (!Object.prototype.hasOwnProperty.call(data, key)) continue;
            const dep = schema.dependencies[key];
            if (Array.isArray(dep)) {
              for (const need of dep) {
                if (!Object.prototype.hasOwnProperty.call(data, need)) {
                  error(errors, instancePath, schemaPath, 'dependencies', "must have property " + need + " when property " + key + ' is present', { property: key, missingProperty: need, depsCount: dep.length, deps: dep.join(', ') });
                }
              }
            } else {
              validateNode(dep, data, root, instancePath, schemaPath + '/dependencies/' + pointerEscape(key), errors, ctx, depth + 1);
            }
          }
        }
        if (schema.dependentRequired && typeof schema.dependentRequired === 'object') {
          for (const key of Object.keys(schema.dependentRequired)) {
            if (!Object.prototype.hasOwnProperty.call(data, key)) continue;
            for (const need of schema.dependentRequired[key]) {
              if (!Object.prototype.hasOwnProperty.call(data, need)) {
                error(errors, instancePath, schemaPath, 'dependentRequired', "must have property " + need + " when property " + key + ' is present', { property: key, missingProperty: need });
              }
            }
          }
        }
      }
      if (ctx.keywords) {
        for (const name of Object.keys(ctx.keywords)) {
          if (!Object.prototype.hasOwnProperty.call(schema, name)) continue;
          const def = ctx.keywords[name];
          try {
            if (typeof def === 'function') {
              if (def(schema[name], data, schema, { instancePath: instancePath, rootData: ctx.rootData }) === false) {
                error(errors, instancePath, schemaPath, name, 'must pass "' + name + '" keyword validation');
              }
            } else if (def && typeof def.validate === 'function') {
              if (def.validate(schema[name], data, schema, { instancePath: instancePath, rootData: ctx.rootData }) === false) {
                error(errors, instancePath, schemaPath, name, 'must pass "' + name + '" keyword validation');
              }
            } else if (def && def.compile) {
              const fn = def.compile(schema[name], schema, !!(def.metaSchema));
              if (fn(data, { instancePath: instancePath, rootData: ctx.rootData }) === false) {
                error(errors, instancePath, schemaPath, name, 'must pass "' + name + '" keyword validation');
              }
            }
          } catch (e) {
            error(errors, instancePath, schemaPath, name, e && e.message ? String(e.message) : String(e));
          }
        }
      }
    }
    function validateRoot(schema, data, root, formats, keywords, registry) {
      const errors = [];
      validateNode(schema, data, root, '', '#', errors, { formats: formats || {}, keywords: keywords || {}, registry: registry || {}, rootData: data }, 0);
      return errors;
    }
    return { validateRoot: validateRoot };
  })();

  // ---- ajv (JSON Schema validator subset) ----
  const ajvModule = (() => {
    class Ajv {
      constructor(options) {
        this.opts = options || {};
        this.errors = null;
        this._formats = Object.assign({}, (options && options.formats) || {});
        this._schemas = {};
        this._keywords = {};
      }
      addFormat(name, format) {
        this._formats[name] = format;
        return this;
      }
      addKeyword(name, def) {
        this._keywords[name] = def;
        return this;
      }
      removeKeyword(name) {
        delete this._keywords[name];
        return this;
      }
      addSchema(schema, key) {
        const id = key || (schema && (schema.$id || schema.id));
        if (id) this._schemas[id] = schema;
        if (schema && (schema.$id || schema.id)) this._schemas[schema.$id || schema.id] = schema;
        return this;
      }
      getSchema(key) {
        const schema = this._schemas[key];
        return schema ? this.compile(schema) : undefined;
      }
      compile(schema) {
        const ajv = this;
        const validate = function (data) {
          const errors = jsonSchemaCore.validateRoot(schema, data, schema, ajv._formats, ajv._keywords, ajv._schemas);
          validate.errors = errors.length ? errors : null;
          return errors.length === 0;
        };
        validate.schema = schema;
        validate.errors = null;
        return validate;
      }
      validate(schemaOrKey, data) {
        let schema = schemaOrKey;
        if (typeof schemaOrKey === 'string') {
          schema = this._schemas[schemaOrKey];
          if (!schema) throw new Error('no schema with key or ref "' + schemaOrKey + '"');
        }
        const v = this.compile(schema);
        const ok = v(data);
        this.errors = v.errors;
        return ok;
      }
      errorsText(errors, opts) {
        const list = errors || this.errors;
        if (!list || !list.length) return opts && opts.dataVar ? opts.dataVar + ' data is valid' : 'No errors';
        const sep = (opts && opts.separator) || ', ';
        return list.map((e) => (e.instancePath || '') + ' ' + e.message).join(sep);
      }
    }
    Ajv.default = Ajv;
    Ajv.Ajv = Ajv;
    return Ajv;
  })();

  // ---- tv4 (JSON Schema validator subset) ----
  const tv4Module = (() => {
    const schemas = {};
    const formats = {};
    const tv4 = {
      error: null,
      missing: [],
      language: 'en',
      addSchema(urlOrKey, schema) {
        if (typeof urlOrKey === 'string') {
          schemas[urlOrKey] = schema;
        } else if (urlOrKey) {
          const id = urlOrKey.id || urlOrKey.$id;
          if (id) schemas[id] = urlOrKey;
        }
        return tv4;
      },
      getSchema(url) {
        return schemas[url];
      },
      addFormat(name, fn) {
        formats[name] = fn;
        return tv4;
      },
      validateMultiple(data, schema) {
        let s = schema;
        let root = schema;
        if (typeof schema === 'string') {
          s = schemas[schema];
          root = s;
          if (!s) {
            const err = { message: 'Schema not found: ' + schema, dataPath: '', schemaPath: '', code: 0 };
            tv4.error = err;
            tv4.missing = [schema];
            return { valid: false, errors: [err], missing: [schema] };
          }
        }
        const errors = jsonSchemaCore.validateRoot(s, data, root || s, formats, {}, schemas);
        const mapped = errors.map((e) => ({
          message: e.message,
          dataPath: e.instancePath,
          schemaPath: e.schemaPath,
          code: 0,
        }));
        tv4.error = mapped[0] || null;
        tv4.missing = [];
        return { valid: mapped.length === 0, errors: mapped, missing: [] };
      },
      validateResult(data, schema) {
        const res = tv4.validateMultiple(data, schema);
        return { valid: res.valid, error: res.errors[0] || null, missing: res.missing || [] };
      },
      validate(data, schema) {
        const res = tv4.validateMultiple(data, schema);
        return res.valid;
      },
      freshApi() {
        return tv4Module;
      },
    };
    return tv4;
  })();

  // ---- qs (query string parse / stringify subset) ----
  const qsModule = (() => {
    const has = (obj, key) => Object.prototype.hasOwnProperty.call(obj, key);
    const isObject = (v) => v !== null && typeof v === 'object';
    const isPlainObject = (v) => isObject(v) && !Array.isArray(v);
    const isArrayIndex = (seg) => /^(?:0|[1-9]\d*)$/.test(seg) && Number(seg) <= 9007199254740991;
    const decodeComponent = (raw) => decodeURIComponent(String(raw).replace(/\+/g, ' '));
    const encodeComponent = (raw) =>
      encodeURIComponent(String(raw)).replace(/[!'()*]/g, (c) => '%' + c.charCodeAt(0).toString(16).toUpperCase());
    const forbidden = (seg, opts) =>
      !opts.allowPrototypes && (seg === '__proto__' || seg === 'constructor' || seg === 'prototype');
    const newContainer = (nextSeg, opts) => {
      if (opts.plainObjects) return Object.create(null);
      if (opts.parseArrays !== false && (nextSeg === '' || isArrayIndex(nextSeg))) return [];
      return {};
    };
    const mergeValue = (holder, key, value) => {
      const existing = holder[key];
      if (existing === undefined) {
        holder[key] = value;
        return;
      }
      if (Array.isArray(existing)) {
        if (Array.isArray(value)) {
          for (let i = 0; i < value.length; i++) existing.push(value[i]);
        } else {
          existing.push(value);
        }
        return;
      }
      if (isPlainObject(existing) && isPlainObject(value)) {
        for (const k of Object.keys(value)) mergeValue(existing, k, value[k]);
        return;
      }
      holder[key] = Array.isArray(value) ? [existing].concat(value) : [existing, value];
    };
    const parsePath = (rawKey, opts) => {
      let key;
      if (typeof opts.decoder === 'function') {
        key = String(opts.decoder(String(rawKey), decodeComponent, opts.charset || 'utf-8', 'key'));
      } else {
        key = decodeComponent(rawKey);
      }
      if (key === '') return [];
      const segments = [];
      let cur = '';
      let depth = 0;
      const pushSegment = (value) => {
        if (opts.allowDots) {
          const parts = value.split('.');
          for (let i = 0; i < parts.length; i++) segments.push(parts[i]);
        } else {
          segments.push(value);
        }
      };
      for (let i = 0; i < key.length; i++) {
        const ch = key[i];
        if (ch === '[') {
          if (depth === 0) {
            if (cur !== '') pushSegment(cur);
            cur = '';
          } else {
            cur += ch;
          }
          depth++;
        } else if (ch === ']') {
          if (depth > 0) {
            depth--;
            if (depth === 0) {
              segments.push(cur);
              cur = '';
            } else {
              cur += ch;
            }
          } else {
            cur += ch;
          }
        } else if (ch === '.' && depth === 0 && opts.allowDots) {
          if (cur !== '') {
            segments.push(cur);
            cur = '';
          }
        } else {
          cur += ch;
        }
      }
      if (cur !== '') pushSegment(cur);
      return segments;
    };
    const setPath = (root, path, value, opts) => {
      if (path.length === 0) return;
      const arrayLimit = opts.arrayLimit === undefined ? 20 : Number(opts.arrayLimit);
      let current = root;
      for (let i = 0; i < path.length; i++) {
        const seg = path[i];
        if (forbidden(seg, opts)) return;
        const last = i === path.length - 1;
        if (last) {
          if (Array.isArray(current)) {
            if (seg === '') {
              current.push(value);
            } else if (isArrayIndex(seg) && Number(seg) <= arrayLimit) {
              const idx = Number(seg);
              if (idx >= current.length) current.length = idx + 1;
              if (current[idx] === undefined) current[idx] = value;
              else mergeValue(current, String(idx), value);
            } else {
              mergeValue(current, seg, value);
            }
          } else {
            mergeValue(current, seg, value);
          }
          return;
        }
        const nextSeg = path[i + 1];
        if (Array.isArray(current)) {
          if (seg === '') {
            const idx = current.length;
            current.push(newContainer(nextSeg, opts));
            current = current[idx];
          } else if (isArrayIndex(seg) && Number(seg) <= arrayLimit) {
            const idx = Number(seg);
            if (!isObject(current[idx])) current[idx] = newContainer(nextSeg, opts);
            current = current[idx];
          } else {
            if (!isObject(current[seg])) current[seg] = newContainer(nextSeg, opts);
            current = current[seg];
          }
        } else {
          if (!isObject(current[seg])) current[seg] = newContainer(nextSeg, opts);
          current = current[seg];
        }
      }
    };
    const parse = (input, options) => {
      const opts = Object.assign({}, options || {});
      const root = opts.plainObjects ? Object.create(null) : {};
      let str = String(input == null ? '' : input);
      if (str === '') return root;
      if (opts.ignoreQueryPrefix && str.charAt(0) === '?') str = str.slice(1);
      if (str === '') return root;
      const delimiter = opts.delimiter === undefined ? '&' : opts.delimiter;
      const pairs = str.split(delimiter);
      const limit = opts.parameterLimit === undefined ? 1000 : Number(opts.parameterLimit);
      if (isFinite(limit) && limit > 0 && pairs.length > limit) pairs.length = limit;
      const maxDepth = opts.depth === undefined ? 5 : Number(opts.depth);
      for (let i = 0; i < pairs.length; i++) {
        const pair = pairs[i];
        if (pair === '') continue;
        const eq = pair.indexOf('=');
        const rawKey = eq >= 0 ? pair.slice(0, eq) : pair;
        const rawValue = eq >= 0 ? pair.slice(eq + 1) : '';
        if (rawKey === '') continue;
        let path = parsePath(rawKey, opts);
        if (path.length === 0) continue;
        if (isFinite(maxDepth) && maxDepth >= 0 && path.length > maxDepth + 1) {
          path = path.slice(0, maxDepth + 1);
          path.push(
            parsePath(rawKey, opts)
              .slice(maxDepth + 1)
              .map((s) => '[' + s + ']')
              .join('')
          );
        }
        let value;
        if (eq < 0 && opts.strictNullHandling) value = null;
        else if (typeof opts.decoder === 'function') {
          value = String(opts.decoder(String(rawValue), decodeComponent, opts.charset || 'utf-8', 'value'));
        } else {
          value = decodeComponent(rawValue);
        }
        if (opts.comma && typeof value === 'string' && value.indexOf(',') >= 0) {
          value = value.split(',');
        }
        setPath(root, path, value, opts);
      }
      return root;
    };
    const stringify = (input, options) => {
      const opts = Object.assign({}, options || {});
      const delimiter = opts.delimiter === undefined ? '&' : opts.delimiter;
      const encode = opts.encode !== false;
      const charset = opts.charset || 'utf-8';
      const customEncoder = typeof opts.encoder === 'function' ? opts.encoder : null;
      const defaultEncoder = (v) => (encode ? encodeComponent(v) : String(v));
      const encodeValue = (v, type) => {
        if (!encode && !customEncoder) return String(v);
        if (customEncoder) {
          const out = customEncoder(String(v), defaultEncoder, charset, type);
          return out === undefined ? String(v) : String(out);
        }
        return defaultEncoder(v);
      };
      const formatKey = (key) => {
        if (opts.encodeValuesOnly) return String(key);
        if (!encode && !customEncoder) return String(key);
        if (customEncoder) {
          const out = customEncoder(String(key), defaultEncoder, charset, 'key');
          return out === undefined ? String(key) : String(out);
        }
        return defaultEncoder(key);
      };
      const pairs = [];
      const visit = (prefix, value, isArrayItem) => {
        if (value === undefined) return;
        if (value === null) {
          if (opts.skipNulls) return;
          if (opts.strictNullHandling) {
            pairs.push(formatKey(prefix));
            return;
          }
          value = '';
        }
        if (value instanceof Date) value = value.toISOString();
        if (typeof value === 'string' || typeof value === 'number' || typeof value === 'boolean' || typeof value === 'bigint') {
          pairs.push(formatKey(prefix) + '=' + encodeValue(value, 'value'));
          return;
        }
        if (Array.isArray(value)) {
          if (value.length === 0) return;
          if (opts.arrayFormat === 'comma' && value.every((v) => v === null || typeof v !== 'object')) {
            const parts = [];
            for (let i = 0; i < value.length; i++) {
              const v = value[i];
              if (v === undefined) continue;
              parts.push(v === null ? '' : encodeValue(v, 'value'));
            }
            if (parts.length > 0) pairs.push(formatKey(prefix) + '=' + parts.join(','));
            return;
          }
          const format = opts.arrayFormat || 'indices';
          for (let i = 0; i < value.length; i++) {
            const item = value[i];
            if (item === undefined) continue;
            let child;
            if (format === 'brackets') child = prefix + '[]';
            else if (format === 'repeat') child = prefix;
            else child = prefix === '' ? String(i) : prefix + '[' + i + ']';
            visit(child, item, true);
          }
          return;
        }
        if (isObject(value)) {
          const keys = Object.keys(value);
          if (keys.length === 0) return;
          for (let i = 0; i < keys.length; i++) {
            const key = keys[i];
            const segment = prefix === '' ? key : opts.allowDots ? '.' + key : '[' + key + ']';
            visit(prefix + segment, value[key], false);
          }
          return;
        }
        pairs.push(formatKey(prefix) + '=' + encodeValue(String(value), 'value'));
      };
      if (Array.isArray(input)) {
        for (let i = 0; i < input.length; i++) visit(String(i), input[i], true);
      } else if (isObject(input)) {
        const keys = Object.keys(input);
        for (let i = 0; i < keys.length; i++) visit(keys[i], input[keys[i]], false);
      } else if (input !== undefined) {
        visit('', input, false);
      }
      return pairs.join(delimiter);
    };
    return { parse, stringify };
  })();

  // ---- he (HTML entity encode / decode subset) ----
  const heModule = (() => {
    const namedList = [
      ['amp', 38], ['lt', 60], ['gt', 62], ['quot', 34], ['apos', 39], ['nbsp', 160],
      ['copy', 169], ['reg', 174], ['trade', 8482], ['euro', 8364], ['pound', 163], ['yen', 165], ['cent', 162],
      ['sect', 167], ['deg', 176], ['plusmn', 177], ['times', 215], ['divide', 247], ['middot', 183],
      ['hellip', 8230], ['mdash', 8212], ['ndash', 8211], ['lsquo', 8216], ['rsquo', 8217], ['ldquo', 8220], ['rdquo', 8221],
      ['laquo', 171], ['raquo', 187], ['bull', 8226], ['dagger', 8224], ['Dagger', 8225], ['permil', 8240],
      ['iexcl', 161], ['curren', 164], ['brvbar', 166], ['uml', 168], ['ordf', 170], ['not', 172], ['shy', 173],
      ['macr', 175], ['sup2', 178], ['sup3', 179], ['acute', 180], ['micro', 181], ['para', 182], ['cedil', 184],
      ['sup1', 185], ['ordm', 186], ['frac14', 188], ['frac12', 189], ['frac34', 190], ['iquest', 191],
      ['Agrave', 192], ['Aacute', 193], ['Acirc', 194], ['Atilde', 195], ['Auml', 196], ['Aring', 197], ['AElig', 198],
      ['Ccedil', 199], ['Egrave', 200], ['Eacute', 201], ['Ecirc', 202], ['Euml', 203], ['Igrave', 204], ['Iacute', 205],
      ['Icirc', 206], ['Iuml', 207], ['ETH', 208], ['Ntilde', 209], ['Ograve', 210], ['Oacute', 211], ['Ocirc', 212],
      ['Otilde', 213], ['Ouml', 214], ['Oslash', 216], ['Ugrave', 217], ['Uacute', 218], ['Ucirc', 219], ['Uuml', 220],
      ['Yacute', 221], ['THORN', 222], ['szlig', 223], ['agrave', 224], ['aacute', 225], ['acirc', 226], ['atilde', 227],
      ['auml', 228], ['aring', 229], ['aelig', 230], ['ccedil', 231], ['egrave', 232], ['eacute', 233], ['ecirc', 234],
      ['euml', 235], ['igrave', 236], ['iacute', 237], ['icirc', 238], ['iuml', 239], ['eth', 240], ['ntilde', 241],
      ['ograve', 242], ['oacute', 243], ['ocirc', 244], ['otilde', 245], ['ouml', 246], ['oslash', 248], ['ugrave', 249],
      ['uacute', 250], ['ucirc', 251], ['uuml', 252], ['yacute', 253], ['thorn', 254], ['yuml', 255],
      ['OElig', 338], ['oelig', 339], ['Scaron', 352], ['scaron', 353], ['Yuml', 376], ['fnof', 402],
      ['circ', 710], ['tilde', 732], ['Alpha', 913], ['Beta', 914], ['Gamma', 915], ['Delta', 916], ['Epsilon', 917],
      ['Zeta', 918], ['Eta', 919], ['Theta', 920], ['Iota', 921], ['Kappa', 922], ['Lambda', 923], ['Mu', 924],
      ['Nu', 925], ['Xi', 926], ['Omicron', 927], ['Pi', 928], ['Rho', 929], ['Sigma', 931], ['Tau', 932],
      ['Upsilon', 933], ['Phi', 934], ['Chi', 935], ['Psi', 936], ['Omega', 937], ['alpha', 945], ['beta', 946],
      ['gamma', 947], ['delta', 948], ['epsilon', 949], ['zeta', 950], ['eta', 951], ['theta', 952], ['iota', 953],
      ['kappa', 954], ['lambda', 955], ['mu', 956], ['nu', 957], ['xi', 958], ['omicron', 959], ['pi', 960],
      ['rho', 961], ['sigmaf', 962], ['sigma', 963], ['tau', 964], ['upsilon', 965], ['phi', 966], ['chi', 967],
      ['psi', 968], ['omega', 969], ['thetasym', 977], ['upsih', 978], ['piv', 982],
      ['ensp', 8194], ['emsp', 8195], ['thinsp', 8201], ['zwnj', 8204], ['zwj', 8205], ['lrm', 8206], ['rlm', 8207],
      ['sbquo', 8218], ['bdquo', 8222], ['prime', 8242], ['Prime', 8243], ['lsaquo', 8249], ['rsaquo', 8250],
      ['oline', 8254], ['frasl', 8260], ['image', 8465], ['weierp', 8472], ['real', 8476], ['alefsym', 8501],
      ['larr', 8592], ['uarr', 8593], ['rarr', 8594], ['darr', 8595], ['harr', 8596], ['crarr', 8629],
      ['lArr', 8656], ['uArr', 8657], ['rArr', 8658], ['dArr', 8659], ['hArr', 8660], ['forall', 8704], ['part', 8706],
      ['exist', 8707], ['empty', 8709], ['nabla', 8711], ['isin', 8712], ['notin', 8713], ['ni', 8715], ['prod', 8719],
      ['sum', 8721], ['minus', 8722], ['lowast', 8727], ['radic', 8730], ['prop', 8733], ['infin', 8734], ['ang', 8736],
      ['and', 8743], ['or', 8744], ['cap', 8745], ['cup', 8746], ['int', 8747], ['there4', 8756], ['sim', 8764],
      ['cong', 8773], ['asymp', 8776], ['ne', 8800], ['equiv', 8801], ['le', 8804], ['ge', 8805], ['sub', 8834],
      ['sup', 8835], ['nsub', 8836], ['sube', 8838], ['supe', 8839], ['oplus', 8853], ['otimes', 8855], ['perp', 8869],
      ['sdot', 8901], ['lceil', 8968], ['rceil', 8969], ['lfloor', 8970], ['rfloor', 8971], ['lang', 9001],
      ['rang', 9002], ['loz', 9674], ['spades', 9824], ['clubs', 9827], ['hearts', 9829], ['diams', 9830],
    ];
    const named = Object.create(null);
    const reverse = Object.create(null);
    for (let i = 0; i < namedList.length; i++) {
      const pair = namedList[i];
      named[pair[0]] = pair[1];
      if (reverse[pair[1]] === undefined) reverse[pair[1]] = pair[0];
    }
    named.AMP = 38;
    named.LT = 60;
    named.GT = 62;
    named.QUOT = 34;
    named.COPY = 169;
    named.REG = 174;
    const noSemicolon = Object.create(null);
    for (const n of ['amp', 'AMP', 'lt', 'LT', 'gt', 'GT', 'quot', 'QUOT', 'apos', 'nbsp']) noSemicolon[n] = true;
    const validCodePoint = (cp) =>
      Number.isFinite(cp) && cp > 0 && cp <= 0x10ffff && !(cp >= 0xd800 && cp <= 0xdfff);
    const decode = (input, options) => {
      const opts = options || {};
      const attr = !!opts.isAttributeValue;
      return String(input == null ? '' : input).replace(
        /&(?:#([0-9]+)|#[xX]([0-9a-fA-F]+)|([a-zA-Z][a-zA-Z0-9]*))(;?)/g,
        (match, dec, hex, name, semi, offset, whole) => {
          if (name) {
            if (!semi) {
              if (!noSemicolon[name]) return match;
              if (attr) {
                const next = whole.charAt(offset + match.length);
                if (next === '=' || /[a-zA-Z0-9]/.test(next)) return match;
              }
            }
            const cp = named[name];
            return cp === undefined ? match : String.fromCodePoint(cp);
          }
          const cp = dec !== undefined ? parseInt(dec, 10) : parseInt(hex, 16);
          return validCodePoint(cp) ? String.fromCodePoint(cp) : '\uFFFD';
        }
      );
    };
    const encodeChar = (ch, cp, options) => {
      if (cp === 38) return '&amp;';
      if (cp === 60) return '&lt;';
      if (cp === 62) return '&gt;';
      if (cp === 34) return '&quot;';
      if (cp === 39) return '&#x27;';
      const needs = cp > 0x7e || cp < 0x20;
      if (!needs) return ch;
      if (options.useNamedReferences) {
        const name = reverse[cp];
        if (name) return '&' + name + ';';
      }
      if (options.decimal) return '&#' + cp + ';';
      return '&#x' + cp.toString(16).toUpperCase() + ';';
    };
    const encode = (input, options) => {
      const opts = options || {};
      let out = '';
      for (const ch of String(input == null ? '' : input)) {
        out += encodeChar(ch, ch.codePointAt(0), opts);
      }
      return out;
    };
    const escapeHtml = (input) => {
      let out = '';
      for (const ch of String(input == null ? '' : input)) {
        const cp = ch.codePointAt(0);
        if (cp === 38) out += '&amp;';
        else if (cp === 60) out += '&lt;';
        else if (cp === 62) out += '&gt;';
        else if (cp === 34) out += '&quot;';
        else if (cp === 39) out += '&#x27;';
        else out += ch;
      }
      return out;
    };
    return {
      version: '1.2.0-apilogue',
      decode,
      encode,
      escape: escapeHtml,
      unescape: (input) => decode(input),
    };
  })();

  // ---- chai (expect / assert subset) ----
  const chaiModule = (() => {
    const show = (v) => {
      try {
        const s = JSON.stringify(v);
        return s === undefined ? String(v) : s;
      } catch (e) {
        return String(v);
      }
    };
    const chaiExpect = (actual, msg) => expect(actual, msg);
    chaiExpect.fail = (actual, expected, message) => {
      throw new Error(message === undefined ? 'expect.fail()' : String(message));
    };
    const assertFn = (value, message) => {
      if (!value) throw new Error(message === undefined ? 'Assertion failed' : String(message));
    };
    const messageOr = (message, fallback) => (message === undefined ? fallback : String(message));
    assertFn.ok = assertFn;
    assertFn.equal = (actual, expected, message) => {
      if (actual != expected) throw new Error(messageOr(message, 'Expected ' + show(actual) + ' to equal ' + show(expected)));
    };
    assertFn.notEqual = (actual, expected, message) => {
      if (actual == expected) throw new Error(messageOr(message, 'Expected ' + show(actual) + ' not to equal ' + show(expected)));
    };
    assertFn.strictEqual = (actual, expected, message) => {
      if (actual !== expected) throw new Error(messageOr(message, 'Expected ' + show(actual) + ' to strictly equal ' + show(expected)));
    };
    assertFn.notStrictEqual = (actual, expected, message) => {
      if (actual === expected) throw new Error(messageOr(message, 'Expected ' + show(actual) + ' not to strictly equal ' + show(expected)));
    };
    assertFn.deepEqual = (actual, expected, message) => {
      if (!deepEqual(actual, expected)) throw new Error(messageOr(message, 'Expected ' + show(actual) + ' to deeply equal ' + show(expected)));
    };
    assertFn.deepStrictEqual = assertFn.deepEqual;
    assertFn.notDeepEqual = (actual, expected, message) => {
      if (deepEqual(actual, expected)) throw new Error(messageOr(message, 'Expected values not to deeply equal'));
    };
    assertFn.isTrue = (value, message) => {
      if (value !== true) throw new Error(messageOr(message, 'Expected ' + show(value) + ' to be true'));
    };
    assertFn.isFalse = (value, message) => {
      if (value !== false) throw new Error(messageOr(message, 'Expected ' + show(value) + ' to be false'));
    };
    assertFn.isOk = assertFn;
    assertFn.isNotOk = (value, message) => {
      if (value) throw new Error(messageOr(message, 'Expected ' + show(value) + ' to be falsy'));
    };
    assertFn.isNull = (value, message) => {
      if (value !== null) throw new Error(messageOr(message, 'Expected ' + show(value) + ' to be null'));
    };
    assertFn.isNotNull = (value, message) => {
      if (value === null) throw new Error(messageOr(message, 'Expected value not to be null'));
    };
    assertFn.isUndefined = (value, message) => {
      if (value !== undefined) throw new Error(messageOr(message, 'Expected ' + show(value) + ' to be undefined'));
    };
    assertFn.isDefined = (value, message) => {
      if (value === undefined) throw new Error(messageOr(message, 'Expected value to be defined'));
    };
    assertFn.isFunction = (value, message) => {
      if (typeof value !== 'function') throw new Error(messageOr(message, 'Expected ' + show(value) + ' to be a function'));
    };
    assertFn.isArray = (value, message) => {
      if (!Array.isArray(value)) throw new Error(messageOr(message, 'Expected ' + show(value) + ' to be an array'));
    };
    assertFn.isObject = (value, message) => {
      if (value === null || typeof value !== 'object') throw new Error(messageOr(message, 'Expected ' + show(value) + ' to be an object'));
    };
    assertFn.isString = (value, message) => {
      if (typeof value !== 'string') throw new Error(messageOr(message, 'Expected ' + show(value) + ' to be a string'));
    };
    assertFn.isNumber = (value, message) => {
      if (typeof value !== 'number') throw new Error(messageOr(message, 'Expected ' + show(value) + ' to be a number'));
    };
    assertFn.isBoolean = (value, message) => {
      if (typeof value !== 'boolean') throw new Error(messageOr(message, 'Expected ' + show(value) + ' to be a boolean'));
    };
    assertFn.include = (haystack, needle, message) => {
      let ok = false;
      if (typeof haystack === 'string') ok = haystack.includes(String(needle));
      else if (Array.isArray(haystack)) ok = haystack.some((item) => item === needle || deepEqual(item, needle));
      else if (haystack && typeof haystack === 'object' && needle && typeof needle === 'object') {
        ok = Object.keys(needle).every((key) => deepEqual(haystack[key], needle[key]));
      }
      if (!ok) throw new Error(messageOr(message, 'Expected ' + show(haystack) + ' to include ' + show(needle)));
    };
    assertFn.match = (text, re, message) => {
      const pattern = re instanceof RegExp ? re : new RegExp(String(re));
      if (typeof text !== 'string' || !pattern.test(text)) {
        throw new Error(messageOr(message, 'Expected ' + show(text) + ' to match ' + String(re)));
      }
    };
    assertFn.throws = (fn, expected, message) => {
      let threw = false;
      let caught;
      try {
        fn();
      } catch (e) {
        threw = true;
        caught = e;
      }
      if (!threw) throw new Error(messageOr(message, 'Expected function to throw'));
      if (expected instanceof RegExp) {
        const text = caught && caught.message !== undefined ? String(caught.message) : String(caught);
        if (!expected.test(text)) throw new Error(messageOr(message, 'Thrown error did not match ' + String(expected)));
      } else if (typeof expected === 'function' && !(caught instanceof expected)) {
        throw new Error(messageOr(message, 'Thrown error does not match expected type'));
      }
      return caught;
    };
    assertFn.fail = (message) => {
      throw new Error(message === undefined ? 'Assertion failed' : String(message));
    };
    return { expect: chaiExpect, assert: assertFn, use: () => {}, should: () => {} };
  })();

  // ---- csv-parse/lib/sync (synchronous CSV parser subset) ----
  const csvParseModule = (() => {
    function parseCsv(input, options) {
      const opts = options || {};
      let text = String(input == null ? '' : input);
      if (opts.bom && text.charCodeAt(0) === 0xfeff) text = text.slice(1);
      const delimiter = opts.delimiter === undefined ? ',' : String(opts.delimiter);
      if (delimiter === '') throw new Error('Invalid CSV: empty delimiter');
      const quote = opts.quote === undefined ? '"' : String(opts.quote);
      const escape = opts.escape === undefined ? quote : String(opts.escape);
      const recordDelimiter =
        opts.record_delimiter === undefined || opts.record_delimiter === 'auto'
          ? null
          : String(opts.record_delimiter);
      const skipEmptyLines = opts.skip_empty_lines === true;
      const relaxQuotes = opts.relax_quotes === true;
      const relaxColumnCount = opts.relax_column_count === true;
      const trim = opts.trim === true || opts.ltrim === true || opts.rtrim === true;
      const cast = opts.cast;
      const rows = [];
      let row = [];
      let field = '';
      let inQuotes = false;
      let afterQuote = false;
      let fieldStarted = false;
      let quotedField = false;
      let lineHasContent = false;
      let i = 0;
      const pushField = () => {
        let value = field;
        if (!quotedField) {
          if (opts.trim === true) value = value.trim();
          else {
            if (opts.ltrim === true) value = value.replace(/^\s+/, '');
            if (opts.rtrim === true) value = value.replace(/\s+$/, '');
          }
        }
        row.push(value);
        field = '';
        afterQuote = false;
        fieldStarted = false;
        quotedField = false;
      };
      const pushRow = () => {
        pushField();
        if (skipEmptyLines && row.length === 1 && row[0] === '' && !lineHasContent) {
          row = [];
          lineHasContent = false;
          return;
        }
        rows.push(row);
        row = [];
        lineHasContent = false;
      };
      const recordDelimiterLength = (idx) => {
        if (recordDelimiter !== null) {
          return text.startsWith(recordDelimiter, idx) ? recordDelimiter.length : 0;
        }
        const ch = text.charAt(idx);
        if (ch === '\r') return text.charAt(idx + 1) === '\n' ? 2 : 1;
        if (ch === '\n') return 1;
        return 0;
      };
      while (i < text.length) {
        const ch = text.charAt(i);
        if (inQuotes) {
          if (escape !== quote && text.startsWith(escape, i) && text.startsWith(quote, i + escape.length)) {
            field += quote;
            i += escape.length + quote.length;
            continue;
          }
          if (quote !== '' && text.startsWith(quote, i)) {
            if (text.startsWith(quote + quote, i)) {
              field += quote;
              i += quote.length * 2;
              continue;
            }
            inQuotes = false;
            afterQuote = true;
            i += quote.length;
            continue;
          }
          field += ch;
          i += 1;
          continue;
        }
        if (afterQuote) {
          if (delimiter !== '' && text.startsWith(delimiter, i)) {
            pushField();
            lineHasContent = true;
            i += delimiter.length;
            continue;
          }
          const rdl = recordDelimiterLength(i);
          if (rdl > 0) {
            pushRow();
            i += rdl;
            continue;
          }
          if (trim && (ch === ' ' || ch === '\t')) {
            i += 1;
            continue;
          }
          if (relaxQuotes) {
            field += ch;
            afterQuote = false;
            i += 1;
            continue;
          }
          throw new Error('Invalid CSV: unexpected character after closing quote at position ' + i);
        }
        if (quote !== '' && text.startsWith(quote, i)) {
          if (!fieldStarted) {
            inQuotes = true;
            fieldStarted = true;
            quotedField = true;
            lineHasContent = true;
            i += quote.length;
            continue;
          }
          if (relaxQuotes) {
            field += quote;
            i += quote.length;
            continue;
          }
          throw new Error('Invalid CSV: unexpected quote inside field at position ' + i);
        }
        if (delimiter !== '' && text.startsWith(delimiter, i)) {
          pushField();
          lineHasContent = true;
          i += delimiter.length;
          continue;
        }
        const rdl = recordDelimiterLength(i);
        if (rdl > 0) {
          pushRow();
          i += rdl;
          continue;
        }
        field += ch;
        fieldStarted = true;
        lineHasContent = true;
        i += 1;
      }
      if (inQuotes) throw new Error('Invalid CSV: unclosed quote');
      if (field.length > 0 || row.length > 0 || fieldStarted || quotedField || lineHasContent || afterQuote) {
        pushRow();
      }
      if (rows.length === 0) return [];
      let headers = null;
      let start = 0;
      if (opts.columns === true) {
        headers = rows[0].map((value) => (trim ? String(value).trim() : String(value)));
        start = 1;
      } else if (Array.isArray(opts.columns)) {
        headers = opts.columns.map((value) => String(value));
      }
      const expected = headers ? headers.length : rows[start] ? rows[start].length : 0;
      if (!relaxColumnCount) {
        for (let r = start; r < rows.length; r++) {
          if (rows[r].length !== expected) {
            throw new Error(
              'Invalid CSV: column count mismatch at row ' +
                (r + 1) +
                ' (expected ' +
                expected +
                ', got ' +
                rows[r].length +
                ')'
            );
          }
        }
      }
      const castValue = (value, column, rowIndex) => {
        if (cast === undefined || cast === false) return value;
        if (typeof cast === 'function') return cast(value, { column, index: rowIndex });
        const trimmed = trim ? String(value).trim() : String(value);
        if (trimmed === 'true') return true;
        if (trimmed === 'false') return false;
        if (trimmed !== '' && /^[-+]?(?:\d+\.?\d*|\.\d+)(?:[eE][-+]?\d+)?$/.test(trimmed)) {
          return Number(trimmed);
        }
        return value;
      };
      const records = [];
      for (let r = start; r < rows.length; r++) {
        const record = rows[r];
        if (headers) {
          const object = {};
          for (let c = 0; c < headers.length; c++) {
            const raw = c < record.length ? record[c] : undefined;
            object[headers[c]] =
              raw === undefined ? undefined : castValue(raw, headers[c], r - start);
          }
          records.push(object);
        } else {
          const array = [];
          for (let c = 0; c < record.length; c++) {
            array.push(castValue(record[c], c, r - start));
          }
          records.push(array);
        }
      }
      return records;
    }
    return { parse: parseCsv };
  })();

  // ---- Node Buffer / querystring / path / assert compatibility subsets ----
  const nodeBufferModule = (() => {
    const normalizeEncoding = (encoding) => {
      const raw = String(encoding === undefined || encoding === null ? 'utf8' : encoding)
        .trim()
        .toLowerCase();
      if (raw === '' || raw === 'utf8' || raw === 'utf-8') return 'utf8';
      if (raw === 'hex') return 'hex';
      if (raw === 'base64') return 'base64';
      if (raw === 'base64url') return 'base64url';
      if (raw === 'latin1' || raw === 'binary') return 'latin1';
      if (raw === 'ascii') return 'ascii';
      if (raw === 'utf16le' || raw === 'utf-16le' || raw === 'ucs2' || raw === 'ucs-2') {
        return 'utf16le';
      }
      throw new Error('Buffer 不支持的编码：' + encoding);
    };
    const isEncoding = (encoding) => {
      try {
        normalizeEncoding(encoding);
        return true;
      } catch (e) {
        return false;
      }
    };
    const encodeString = (input, encoding) => {
      const enc = normalizeEncoding(encoding);
      const text = String(input);
      if (enc === 'utf8') return utf8Bytes(text);
      if (enc === 'hex') {
        const out = [];
        const clean = text.replace(/\s+/g, '');
        for (let i = 0; i + 1 < clean.length; i += 2) {
          const pair = clean.slice(i, i + 2);
          if (!/^[0-9a-fA-F]{2}$/.test(pair)) break;
          out.push(parseInt(pair, 16));
        }
        return out;
      }
      if (enc === 'base64' || enc === 'base64url') {
        let value = text.trim();
        if (enc === 'base64url') {
          value = value.replace(/-/g, '+').replace(/_/g, '/');
          while (value.length % 4 !== 0) value += '=';
        }
        try {
          return base64ToBytes(value);
        } catch (e) {
          return [];
        }
      }
      if (enc === 'latin1') return binaryStrToBytes(text);
      if (enc === 'ascii') {
        const out = [];
        for (let i = 0; i < text.length; i++) out.push(text.charCodeAt(i) & 0x7f);
        return out;
      }
      if (enc === 'utf16le') {
        const out = [];
        for (let i = 0; i < text.length; i++) {
          const code = text.charCodeAt(i) & 0xffff;
          out.push(code & 0xff, (code >>> 8) & 0xff);
        }
        return out;
      }
      return utf8Bytes(text);
    };
    const decodeString = (bytes, encoding) => {
      const enc = normalizeEncoding(encoding);
      if (enc === 'utf8') return binaryToUtf8(bytesToBinaryStr(bytes));
      if (enc === 'hex') return bytesToHex(bytes);
      if (enc === 'base64') return bytesToBase64(bytes);
      if (enc === 'base64url') {
        return bytesToBase64(bytes).replace(/\+/g, '-').replace(/\//g, '_').replace(/=+$/g, '');
      }
      if (enc === 'latin1') return bytesToBinaryStr(bytes);
      if (enc === 'ascii') {
        let out = '';
        for (let i = 0; i < bytes.length; i++) out += String.fromCharCode(bytes[i] & 0x7f);
        return out;
      }
      if (enc === 'utf16le') {
        let out = '';
        for (let i = 0; i + 1 < bytes.length; i += 2) {
          out += String.fromCharCode((bytes[i] | (bytes[i + 1] << 8)) & 0xffff);
        }
        return out;
      }
      return binaryToUtf8(bytesToBinaryStr(bytes));
    };
    const byteArray = (value) => {
      if (value && value.__isBuffer) return value._bytes.slice();
      if (typeof value === 'string') return encodeString(value, 'utf8');
      if (Array.isArray(value)) return value.map((b) => Number(b) & 0xff);
      if (value && typeof value === 'object') {
        if (typeof ArrayBuffer !== 'undefined') {
          if (value instanceof ArrayBuffer) return Array.from(new Uint8Array(value));
          if (typeof ArrayBuffer.isView === 'function' && ArrayBuffer.isView(value)) {
            return Array.from(new Uint8Array(value.buffer, value.byteOffset, value.byteLength));
          }
        }
        if (typeof value.length === 'number') {
          const out = [];
          for (let i = 0; i < value.length; i++) out.push(Number(value[i]) & 0xff);
          return out;
        }
      }
      throw new Error('Buffer.from 需要字符串、数组或 Buffer');
    };
    const makeBuffer = (inputBytes) => {
      const bytes = inputBytes.map((b) => Number(b) & 0xff);
      const syncIndexes = () => {
        for (let i = 0; i < bytes.length; i++) buf[i] = bytes[i];
      };
      const checkOffset = (offset, length, label) => {
        const start = Number(offset === undefined ? 0 : offset);
        if (!isFinite(start) || start < 0 || start >= bytes.length) {
          throw new Error('Buffer.' + label + ' 偏移超出范围');
        }
        return start;
      };
      const sliceRange = (start, end) => {
        let s = start === undefined ? 0 : Number(start);
        let e = end === undefined ? bytes.length : Number(end);
        if (!isFinite(s)) s = 0;
        if (!isFinite(e)) e = bytes.length;
        if (s < 0) s = Math.max(0, bytes.length + s);
        if (e < 0) e = Math.max(0, bytes.length + e);
        s = Math.max(0, Math.min(bytes.length, s));
        e = Math.max(s, Math.min(bytes.length, e));
        return [s, e];
      };
      const buf = {
        __isBuffer: true,
        _bytes: bytes,
        length: bytes.length,
        toString: (encoding, start, end) => {
          const range = sliceRange(start, end);
          return decodeString(bytes.slice(range[0], range[1]), encoding);
        },
        toJSON: () => ({ type: 'Buffer', data: bytes.slice() }),
        slice: (start, end) => {
          const range = sliceRange(start, end);
          return makeBuffer(bytes.slice(range[0], range[1]));
        },
        subarray: (start, end) => {
          const range = sliceRange(start, end);
          return makeBuffer(bytes.slice(range[0], range[1]));
        },
        equals: (other) => {
          if (!other || !other.__isBuffer || other.length !== bytes.length) return false;
          for (let i = 0; i < bytes.length; i++) {
            if (bytes[i] !== other._bytes[i]) return false;
          }
          return true;
        },
        compare: (other) => {
          const target = byteArray(other);
          const len = Math.min(bytes.length, target.length);
          for (let i = 0; i < len; i++) {
            if (bytes[i] !== target[i]) return bytes[i] < target[i] ? -1 : 1;
          }
          if (bytes.length === target.length) return 0;
          return bytes.length < target.length ? -1 : 1;
        },
        copy: (target, targetStart, sourceStart, sourceEnd) => {
          if (!target || !target.__isBuffer) throw new Error('Buffer.copy 目标必须是 Buffer');
          const ts = Math.max(0, Number(targetStart === undefined ? 0 : targetStart));
          const ss = Math.max(0, Number(sourceStart === undefined ? 0 : sourceStart));
          const se = Math.max(ss, Math.min(bytes.length, sourceEnd === undefined ? bytes.length : Number(sourceEnd)));
          const count = Math.min(se - ss, target._bytes.length - ts);
          if (count <= 0) return 0;
          for (let i = 0; i < count; i++) {
            target._bytes[ts + i] = bytes[ss + i];
            target[ts + i] = bytes[ss + i];
          }
          return count;
        },
        fill: (value, offset, end, encoding) => {
          let fillBytes;
          if (typeof value === 'number') {
            fillBytes = [value & 0xff];
          } else if (typeof value === 'string') {
            if (typeof end === 'string') {
              encoding = end;
              end = undefined;
            }
            fillBytes = encodeString(value, encoding);
          } else if (value && value.__isBuffer) {
            fillBytes = value._bytes.slice();
          } else {
            fillBytes = [Number(value) & 0xff];
          }
          if (fillBytes.length === 0) return buf;
          const range = sliceRange(offset, end);
          for (let i = range[0]; i < range[1]; i++) {
            bytes[i] = fillBytes[(i - range[0]) % fillBytes.length];
          }
          syncIndexes();
          return buf;
        },
        indexOf: (value, byteOffset, encoding) => {
          let needle;
          if (typeof value === 'number') needle = [value & 0xff];
          else if (typeof value === 'string') needle = encodeString(value, encoding);
          else if (value && value.__isBuffer) needle = value._bytes.slice();
          else throw new Error('Buffer.indexOf 值类型无效');
          if (needle.length === 0) return Math.max(0, Math.min(bytes.length, Number(byteOffset) || 0));
          const start = Math.max(0, Number(byteOffset) || 0);
          for (let i = start; i + needle.length <= bytes.length; i++) {
            let ok = true;
            for (let j = 0; j < needle.length; j++) {
              if (bytes[i + j] !== needle[j]) {
                ok = false;
                break;
              }
            }
            if (ok) return i;
          }
          return -1;
        },
        includes: (value, byteOffset, encoding) => buf.indexOf(value, byteOffset, encoding) >= 0,
        write: (string, offset, length, encoding) => {
          let off = offset;
          let len = length;
          let enc = encoding;
          if (typeof off === 'string') {
            enc = off;
            off = 0;
            len = undefined;
          } else if (typeof len === 'string') {
            enc = len;
            len = undefined;
          }
          const start = off === undefined ? 0 : Number(off);
          if (!isFinite(start) || start < 0 || start > bytes.length) {
            throw new Error('Buffer.write 偏移超出范围');
          }
          const encoded = encodeString(string, enc);
          const count = Math.min(
            encoded.length,
            len === undefined ? bytes.length - start : Number(len),
            bytes.length - start
          );
          for (let i = 0; i < Math.max(0, count); i++) {
            bytes[start + i] = encoded[i];
            buf[start + i] = encoded[i];
          }
          return Math.max(0, count);
        },
        readUInt8: (offset) => bytes[checkOffset(offset, 1, 'readUInt8')],
        readInt8: (offset) => {
          const value = bytes[checkOffset(offset, 1, 'readInt8')];
          return value > 127 ? value - 256 : value;
        },
        readUInt16BE: (offset) => {
          const i = checkOffset(offset, 2, 'readUInt16BE');
          return (bytes[i] << 8) | bytes[i + 1];
        },
        readUInt16LE: (offset) => {
          const i = checkOffset(offset, 2, 'readUInt16LE');
          return bytes[i] | (bytes[i + 1] << 8);
        },
        readInt16BE: (offset) => {
          const v = buf.readUInt16BE(offset);
          return v > 32767 ? v - 65536 : v;
        },
        readInt16LE: (offset) => {
          const v = buf.readUInt16LE(offset);
          return v > 32767 ? v - 65536 : v;
        },
        readUInt32BE: (offset) => {
          const i = checkOffset(offset, 4, 'readUInt32BE');
          return bytes[i] * 0x1000000 + ((bytes[i + 1] << 16) | (bytes[i + 2] << 8) | bytes[i + 3]);
        },
        readUInt32LE: (offset) => {
          const i = checkOffset(offset, 4, 'readUInt32LE');
          return bytes[i] + (bytes[i + 1] << 8) + (bytes[i + 2] << 16) + bytes[i + 3] * 0x1000000;
        },
        readInt32BE: (offset) => {
          const v = buf.readUInt32BE(offset);
          return v >= 0x80000000 ? v - 0x100000000 : v;
        },
        readInt32LE: (offset) => {
          const v = buf.readUInt32LE(offset);
          return v >= 0x80000000 ? v - 0x100000000 : v;
        },
        writeUInt8: (value, offset) => {
          const i = checkOffset(offset, 1, 'writeUInt8');
          bytes[i] = value & 0xff;
          buf[i] = bytes[i];
          return i + 1;
        },
        writeUInt16BE: (value, offset) => {
          const i = checkOffset(offset, 2, 'writeUInt16BE');
          bytes[i] = (value >>> 8) & 0xff;
          bytes[i + 1] = value & 0xff;
          syncIndexes();
          return i + 2;
        },
        writeUInt16LE: (value, offset) => {
          const i = checkOffset(offset, 2, 'writeUInt16LE');
          bytes[i] = value & 0xff;
          bytes[i + 1] = (value >>> 8) & 0xff;
          syncIndexes();
          return i + 2;
        },
        writeUInt32BE: (value, offset) => {
          const i = checkOffset(offset, 4, 'writeUInt32BE');
          bytes[i] = (value >>> 24) & 0xff;
          bytes[i + 1] = (value >>> 16) & 0xff;
          bytes[i + 2] = (value >>> 8) & 0xff;
          bytes[i + 3] = value & 0xff;
          syncIndexes();
          return i + 4;
        },
        writeUInt32LE: (value, offset) => {
          const i = checkOffset(offset, 4, 'writeUInt32LE');
          bytes[i] = value & 0xff;
          bytes[i + 1] = (value >>> 8) & 0xff;
          bytes[i + 2] = (value >>> 16) & 0xff;
          bytes[i + 3] = (value >>> 24) & 0xff;
          syncIndexes();
          return i + 4;
        },
      };
      syncIndexes();
      return buf;
    };
    const from = (value, encodingOrOffset, length) => {
      if (typeof value === 'string') return makeBuffer(encodeString(value, encodingOrOffset));
      if (value && value.__isBuffer) return makeBuffer(value._bytes.slice());
      if (typeof ArrayBuffer !== 'undefined' && value instanceof ArrayBuffer) {
        return makeBuffer(Array.from(new Uint8Array(value)));
      }
      if (
        typeof ArrayBuffer !== 'undefined' &&
        typeof ArrayBuffer.isView === 'function' &&
        ArrayBuffer.isView(value)
      ) {
        const offset = encodingOrOffset === undefined ? 0 : Number(encodingOrOffset);
        const len =
          length === undefined
            ? value.byteLength - offset
            : Number(length);
        return makeBuffer(Array.from(new Uint8Array(value.buffer, offset, len)));
      }
      if (Array.isArray(value)) return makeBuffer(value);
      if (value && typeof value === 'object' && typeof value.length === 'number') {
        return makeBuffer(Array.from(value));
      }
      throw new Error('Buffer.from 需要字符串、数组或 Buffer');
    };
    const alloc = (size, fill, encoding) => {
      const len = Number(size);
      if (!isFinite(len) || len < 0 || Math.floor(len) !== len) {
        throw new Error('Buffer.alloc 大小无效');
      }
      const buf = makeBuffer(new Array(len).fill(0));
      if (fill !== undefined) buf.fill(fill, 0, len, encoding);
      return buf;
    };
    const concat = (list, totalLength) => {
      if (!Array.isArray(list)) throw new Error('Buffer.concat 需要数组');
      const chunks = list.map((item) => {
        if (!item || !item.__isBuffer) throw new Error('Buffer.concat 元素必须是 Buffer');
        return item._bytes;
      });
      const sum = chunks.reduce((acc, bytes) => acc + bytes.length, 0);
      const total = totalLength === undefined ? sum : Math.max(0, Number(totalLength));
      const out = new Array(total).fill(0);
      let offset = 0;
      for (const bytes of chunks) {
        for (let i = 0; i < bytes.length && offset < total; i++) out[offset++] = bytes[i];
      }
      return makeBuffer(out);
    };
    const compare = (left, right) => {
      if (!left || !left.__isBuffer || !right || !right.__isBuffer) {
        throw new Error('Buffer.compare 需要两个 Buffer');
      }
      return left.compare(right);
    };
    const byteLength = (value, encoding) => {
      if (value && value.__isBuffer) return value.length;
      return encodeString(String(value), encoding).length;
    };
    const Buffer = {
      from,
      alloc,
      allocUnsafe: alloc,
      allocUnsafeSlow: alloc,
      concat,
      compare,
      isBuffer: (value) => !!(value && value.__isBuffer),
      byteLength,
      isEncoding,
    };
    globalThis.Buffer = Buffer;
    return { Buffer, SlowBuffer: Buffer, INSPECT_MAX_BYTES: 50 };
  })();

  const querystringModule = (() => {
    const decode = (value) => {
      try {
        return decodeURIComponent(String(value).replace(/\+/g, ' '));
      } catch (e) {
        return String(value);
      }
    };
    const parse = (input, sep, eq, options) => {
      let delimiter = sep;
      let equals = eq;
      let opts = options;
      if (delimiter && typeof delimiter === 'object') {
        opts = delimiter;
        delimiter = '&';
        equals = '=';
      } else if (equals && typeof equals === 'object') {
        opts = equals;
        equals = '=';
      }
      delimiter = delimiter === undefined ? '&' : String(delimiter);
      equals = equals === undefined ? '=' : String(equals);
      const maxKeys =
        opts && opts.maxKeys !== undefined ? Number(opts.maxKeys) : 1000;
      const out = Object.create(null);
      const text = String(input == null ? '' : input);
      if (text === '') return out;
      const pairs = text.split(delimiter);
      let count = 0;
      for (let i = 0; i < pairs.length; i++) {
        const pair = pairs[i];
        if (pair === '') continue;
        if (isFinite(maxKeys) && maxKeys >= 0 && count >= maxKeys) break;
        const index = pair.indexOf(equals);
        const rawKey = index >= 0 ? pair.slice(0, index) : pair;
        const rawValue = index >= 0 ? pair.slice(index + equals.length) : '';
        if (rawKey === '') continue;
        const key = decode(rawKey);
        const value = decode(rawValue);
        if (Object.prototype.hasOwnProperty.call(out, key)) {
          if (Array.isArray(out[key])) out[key].push(value);
          else out[key] = [out[key], value];
        } else {
          out[key] = value;
        }
        count += 1;
      }
      return out;
    };
    const stringify = (value, sep, eq, options) => {
      let delimiter = typeof sep === 'string' ? sep : '&';
      let equals = typeof eq === 'string' ? eq : '=';
      if (sep && typeof sep === 'object') {
        options = sep;
        delimiter = '&';
        equals = '=';
      } else if (eq && typeof eq === 'object') {
        options = eq;
        equals = '=';
      }
      void options;
      if (value === null || typeof value !== 'object') return '';
      const encode = (v) => encodeURIComponent(String(v));
      const pairs = [];
      for (const key of Object.keys(value)) {
        const item = value[key];
        const values = Array.isArray(item) ? item : [item];
        for (const entry of values) {
          const text =
            entry === undefined || entry === null
              ? ''
              : typeof entry === 'string' ||
                  typeof entry === 'number' ||
                  typeof entry === 'boolean' ||
                  typeof entry === 'bigint'
                ? String(entry)
                : String(entry);
          pairs.push(encode(key) + equals + encode(text));
        }
      }
      return pairs.join(delimiter);
    };
    return {
      parse,
      stringify,
      escape: (value) => encodeURIComponent(String(value)),
      unescape: decode,
      decode,
      encode: (value) => encodeURIComponent(String(value)),
    };
  })();

  const pathModule = (() => {
    const normalize = (input) => {
      const value = String(input);
      if (value === '') return '.';
      const absolute = value.startsWith('/');
      const parts = value.replace(/\\/g, '/').split('/');
      const out = [];
      for (const part of parts) {
        if (part === '' || part === '.') continue;
        if (part === '..') {
          if (out.length > 0 && out[out.length - 1] !== '..') out.pop();
          else if (!absolute) out.push('..');
        } else {
          out.push(part);
        }
      }
      const joined = out.join('/');
      if (absolute) return '/' + joined;
      return joined === '' ? '.' : joined;
    };
    const join = (...parts) => {
      const filtered = parts
        .map((part) => String(part))
        .filter((part) => part.length > 0);
      if (filtered.length === 0) return '.';
      return normalize(filtered.join('/'));
    };
    const resolve = (...parts) => {
      let resolved = '';
      for (let i = parts.length - 1; i >= -1; i--) {
        const part = i === -1 ? '/' : String(parts[i]);
        if (!part) continue;
        resolved = resolved ? part + '/' + resolved : part;
        if (part.startsWith('/')) break;
      }
      const normalized = normalize(resolved || '/');
      return normalized.startsWith('/') ? normalized : '/' + normalized;
    };
    const isAbsolute = (input) => String(input).startsWith('/');
    const trimTrailing = (input) => {
      let value = String(input);
      while (value.length > 1 && value.endsWith('/')) value = value.slice(0, -1);
      return value;
    };
    const dirname = (input) => {
      const value = trimTrailing(String(input));
      if (value === '' || value === '/') return value === '/' ? '/' : '.';
      const index = value.lastIndexOf('/');
      if (index < 0) return '.';
      if (index === 0) return '/';
      return value.slice(0, index);
    };
    const basename = (input, ext) => {
      const value = trimTrailing(String(input));
      const index = value.lastIndexOf('/');
      let base = index < 0 ? value : value.slice(index + 1);
      if (ext && base.endsWith(String(ext)) && base.length > String(ext).length) {
        base = base.slice(0, base.length - String(ext).length);
      }
      return base;
    };
    const extname = (input) => {
      const base = basename(input);
      const index = base.lastIndexOf('.');
      if (index <= 0) return '';
      return base.slice(index);
    };
    const relative = (from, to) => {
      const fromParts = normalize(String(from)).split('/').filter((p) => p !== '');
      const toParts = normalize(String(to)).split('/').filter((p) => p !== '');
      let common = 0;
      while (
        common < fromParts.length &&
        common < toParts.length &&
        fromParts[common] === toParts[common]
      ) {
        common++;
      }
      const up = new Array(fromParts.length - common).fill('..');
      const down = toParts.slice(common);
      const out = up.concat(down).join('/');
      return out;
    };
    const parse = (input) => {
      const value = String(input);
      const root = value.startsWith('/') ? '/' : '';
      const dir = dirname(value);
      const base = basename(value);
      const ext = extname(base);
      const name = ext ? base.slice(0, base.length - ext.length) : base;
      return { root, dir: dir === '.' && root ? '/' : dir, base, ext, name };
    };
    const format = (obj) => {
      const dir = obj.dir ? String(obj.dir) : '';
      const base =
        obj.base !== undefined
          ? String(obj.base)
          : String(obj.name || '') + String(obj.ext || '');
      if (!dir) return base;
      return dir.endsWith('/') ? dir + base : dir + '/' + base;
    };
    const api = {
      sep: '/',
      delimiter: ':',
      normalize,
      join,
      resolve,
      isAbsolute,
      dirname,
      basename,
      extname,
      relative,
      parse,
      format,
      toNamespacedPath: (value) => value,
    };
    api.posix = api;
    api.win32 = api;
    return api;
  })();

  // ---- Node crypto (digest / HMAC / PBKDF2 / random helpers subset) ----
  const nodeCryptoModule = (() => {
    const ALGO_ALIASES = {
      'sha-1': 'sha1',
      'sha-224': 'sha224',
      'sha-256': 'sha256',
      'sha-384': 'sha384',
      'sha-512': 'sha512',
      'sha-3-224': 'sha3-224',
      'sha-3-256': 'sha3-256',
      'sha-3-384': 'sha3-384',
      'sha-3-512': 'sha3-512',
      'rmd160': 'ripemd160',
      'sha512-256': 'sha512',
    };
    const SUPPORTED_HASHES = [
      'md5',
      'sha1',
      'sha224',
      'sha256',
      'sha384',
      'sha512',
      'sha3-224',
      'sha3-256',
      'sha3-384',
      'sha3-512',
      'ripemd160',
    ];
    const normalizeAlgo = (algorithm) => {
      const raw = String(algorithm == null ? '' : algorithm)
        .trim()
        .toLowerCase()
        .replace(/_/g, '-');
      return ALGO_ALIASES[raw] || raw;
    };
    const requireHashAlgo = (algorithm) => {
      const normalized = normalizeAlgo(algorithm);
      if (!SUPPORTED_HASHES.includes(normalized)) {
        throw new Error('crypto 不支持的摘要算法：' + algorithm);
      }
      return normalized;
    };
    const toBytes = (value, encoding) => {
      if (value && value.__isBuffer) return value._bytes.slice();
      if (Array.isArray(value)) return value.map((b) => Number(b) & 0xff);
      if (value && typeof value === 'object' && typeof ArrayBuffer !== 'undefined') {
        if (value instanceof ArrayBuffer) return Array.from(new Uint8Array(value));
        if (typeof ArrayBuffer.isView === 'function' && ArrayBuffer.isView(value)) {
          return Array.from(new Uint8Array(value.buffer, value.byteOffset, value.byteLength));
        }
      }
      return globalThis.Buffer.from(String(value == null ? '' : value), encoding || 'utf8')._bytes.slice();
    };
    const makeHasher = (algo, keyBytes) => {
      let chunks = [];
      let finalized = false;
      const api = {
        update: (data, encoding) => {
          if (finalized) throw new Error('crypto 摘要已结束，不能再 update');
          const bytes = toBytes(data, encoding);
          for (let i = 0; i < bytes.length; i++) chunks.push(bytes[i]);
          return api;
        },
        digest: (encoding) => {
          if (finalized) throw new Error('crypto 摘要的 digest 只能调用一次');
          finalized = true;
          if (typeof __apilogueHashBytes !== 'function') {
            throw new Error('crypto 摘要不可用：缺少原生支持');
          }
          const keyHex = keyBytes ? bytesToHex(keyBytes) : null;
          const encoded = String(
            __apilogueHashBytes(algo, bytesToHex(chunks), keyHex, true)
          );
          if (!encoded) throw new Error('crypto 摘要失败');
          const result = globalThis.Buffer.from(encoded, 'base64');
          if (encoding === undefined || encoding === null) return result;
          return result.toString(encoding);
        },
      };
      return api;
    };
    const nativeHashAlgo = (algo) => (algo.startsWith('sha3-') ? 'fips-' + algo : algo);
    const createHash = (algorithm) =>
      makeHasher(nativeHashAlgo(requireHashAlgo(algorithm)), null);
    const createHmac = (algorithm, key) => {
      const algo = requireHashAlgo(algorithm);
      return makeHasher('hmac-' + algo, toBytes(key, 'utf8'));
    };
    const pbkdf2Sync = (password, salt, iterations, keylen, digest) => {
      const algo = requireHashAlgo(digest);
      const rounds = Math.max(1, Math.floor(Number(iterations) || 1));
      const length = Math.max(0, Math.floor(Number(keylen) || 0));
      const hex = String(
        __apiloguePbkdf2(
          algo,
          bytesToHex(toBytes(password, 'utf8')),
          bytesToHex(toBytes(salt, 'utf8')),
          rounds,
          length
        )
      );
      if (!hex) throw new Error('crypto.pbkdf2Sync 不支持的算法或参数：' + digest);
      return globalThis.Buffer.from(hex, 'hex');
    };
    const randomBytes = (size, callback) => {
      const length = Math.floor(Number(size));
      if (!isFinite(length) || length < 0) {
        throw new Error('crypto.randomBytes 大小无效');
      }
      const hex = String(__apilogueRandomHex(length) || '');
      const buffer = globalThis.Buffer.from(hex.slice(0, length * 2), 'hex');
      if (typeof callback === 'function') {
        callback(null, buffer);
        return undefined;
      }
      return buffer;
    };
    const randomFillSync = (buffer, offset, size) => {
      if (!buffer || !buffer.__isBuffer) throw new Error('crypto.randomFillSync 需要 Buffer');
      const start = offset === undefined ? 0 : Number(offset);
      const length =
        size === undefined ? buffer._bytes.length - start : Number(size);
      if (!isFinite(start) || start < 0 || !isFinite(length) || length < 0 || start + length > buffer._bytes.length) {
        throw new Error('crypto.randomFillSync 范围无效');
      }
      const random = randomBytes(length);
      random.copy(buffer, start);
      return buffer;
    };
    const randomUUID = () => {
      const bytes = randomBytes(16)._bytes.slice();
      bytes[6] = (bytes[6] & 0x0f) | 0x40;
      bytes[8] = (bytes[8] & 0x3f) | 0x80;
      const h = bytes.map((b) => b.toString(16).padStart(2, '0'));
      return (
        h[0] + h[1] + h[2] + h[3] + '-' + h[4] + h[5] + '-' + h[6] + h[7] + '-' + h[8] + h[9] + '-' +
        h[10] + h[11] + h[12] + h[13] + h[14] + h[15]
      );
    };
    const timingSafeEqual = (left, right) => {
      const a = toBytes(left, 'utf8');
      const b = toBytes(right, 'utf8');
      if (a.length !== b.length) {
        throw new Error('crypto.timingSafeEqual 参数长度必须一致');
      }
      let diff = 0;
      for (let i = 0; i < a.length; i++) diff |= a[i] ^ b[i];
      return diff === 0;
    };
    const RANDOM_INT_LIMIT = 281474976710656;
    const randomInt = (...rawArgs) => {
      const args = rawArgs.slice();
      let callback;
      if (typeof args[args.length - 1] === 'function') {
        callback = args.pop();
      }
      let min = 0;
      let max;
      if (args.length === 1) {
        max = args[0];
      } else if (args.length === 2) {
        min = args[0];
        max = args[1];
      } else {
        throw new TypeError('crypto.randomInt 参数数量无效');
      }
      min = Number(min);
      max = Number(max);
      const safe = 9007199254740991;
      const valid =
        isFinite(min) &&
        isFinite(max) &&
        Math.floor(min) === min &&
        Math.floor(max) === max &&
        Math.abs(min) <= safe &&
        Math.abs(max) <= safe &&
        min < max &&
        max - min <= RANDOM_INT_LIMIT - 1;
      if (!valid) {
        throw new Error('crypto.randomInt 范围无效（要求整数 min < max 且差值不超过 2^48 - 1）');
      }
      const next = () => {
        const range = max - min;
        const limit = Math.floor(RANDOM_INT_LIMIT / range) * range;
        let value = 0;
        do {
          const bytes = randomBytes(6)._bytes;
          value = 0;
          for (let i = 0; i < 6; i++) value = value * 256 + bytes[i];
        } while (value >= limit);
        return min + (value % range);
      };
      if (callback) {
        setTimeout(() => {
          try {
            callback(null, next());
          } catch (error) {
            callback(error);
          }
        }, 0);
        return undefined;
      }
      return next();
    };
    const randomFill = (buffer, ...rawArgs) => {
      const args = rawArgs.slice();
      let cb;
      if (args.length > 0 && typeof args[args.length - 1] === 'function') {
        cb = args.pop();
      }
      if (typeof cb !== 'function') {
        throw new TypeError('crypto.randomFill 需要回调函数');
      }
      const off = args[0];
      const len = args[1];
      setTimeout(() => {
        try {
          randomFillSync(buffer, off, len);
          cb(null, buffer);
        } catch (error) {
          cb(error);
        }
      }, 0);
      return undefined;
    };
    const getRandomValues = (typedArray) => {
      if (!typedArray) throw new TypeError('crypto.getRandomValues 需要 TypedArray');
      if (typedArray.__isBuffer) {
        randomFillSync(typedArray);
        return typedArray;
      }
      const length =
        typeof typedArray.byteLength === 'number'
          ? typedArray.byteLength
          : typeof typedArray.length === 'number'
            ? typedArray.length
            : -1;
      if (length < 0) throw new TypeError('crypto.getRandomValues 需要 TypedArray');
      if (length > 65536) {
        throw new Error('crypto.getRandomValues 长度不得超过 65536 字节');
      }
      const bytes = randomBytes(length)._bytes;
      if (
        typedArray.buffer &&
        typeof Uint8Array !== 'undefined'
      ) {
        const view = new Uint8Array(
          typedArray.buffer,
          typedArray.byteOffset || 0,
          length
        );
        for (let i = 0; i < length; i++) view[i] = bytes[i];
      } else {
        for (let i = 0; i < length; i++) typedArray[i] = bytes[i];
      }
      return typedArray;
    };
    const bytesToArrayBuffer = (bytes) => {
      if (typeof Uint8Array === 'undefined') return bytes;
      const view = new Uint8Array(bytes.length);
      for (let i = 0; i < bytes.length; i++) view[i] = bytes[i];
      return view.buffer;
    };
    const webAlgorithmName = (algorithm) => {
      const raw = typeof algorithm === 'string' ? algorithm : algorithm && algorithm.name;
      return String(raw == null ? '' : raw).trim().toUpperCase();
    };
    const hashDisplayName = (algorithm) => {
      const raw =
        typeof algorithm === 'string'
          ? algorithm
          : algorithm && typeof algorithm === 'object'
            ? algorithm.name
            : '';
      return String(raw == null ? '' : raw).trim();
    };
    const subtleDigest = (algorithm, data) => {
      return Promise.resolve().then(() => {
        const rawName =
          typeof algorithm === 'string'
            ? algorithm
            : algorithm && typeof algorithm === 'object'
              ? algorithm.name
              : '';
        const algo = requireHashAlgo(rawName);
        const bytes = toBytes(data, 'utf8');
        const digest = createHash(algo).update(bytes).digest()._bytes;
        return bytesToArrayBuffer(digest);
      });
    };
    const makeCryptoKey = (rawBytes, algorithm, extractable, usages, type) => {
      const key = {
        type: type || 'secret',
        extractable: !!extractable,
        algorithm,
        usages: Array.isArray(usages) ? usages.slice() : [],
      };
      Object.defineProperty(key, '_raw', {
        value: rawBytes.slice(),
        enumerable: false,
        writable: false,
      });
      return key;
    };
    const checkUsages = (usages, allowed, label) => {
      if (!Array.isArray(usages)) {
        throw new TypeError(label + ' 的 usages 必须是数组');
      }
      for (const usage of usages) {
        if (!allowed.includes(usage)) {
          throw new Error(label + ' 不支持用途 `' + usage + '`');
        }
      }
      return usages.slice();
    };
    const parseAesGcmAlgorithm = (algorithm) => {
      if (webAlgorithmName(algorithm) !== 'AES-GCM') {
        throw new Error('WebCrypto 仅支持 AES-GCM / HMAC 算法');
      }
      return algorithm && typeof algorithm === 'object' ? algorithm : {};
    };
    const subtleImportKey = (format, keyData, algorithm, extractable, usages) => {
      return Promise.resolve().then(() => {
        if (String(format).toLowerCase() !== 'raw') {
          throw new Error('WebCrypto importKey 仅支持 raw 格式');
        }
        const name = webAlgorithmName(algorithm);
        const raw = toBytes(keyData, 'utf8');
        if (name === 'AES-GCM') {
          if (raw.length !== 16 && raw.length !== 32) {
            throw new Error(
              'WebCrypto AES-GCM 密钥必须为 16 或 32 字节（实际 ' + raw.length + ' 字节；暂不支持 AES-192-GCM）'
            );
          }
          const checked = checkUsages(
            usages,
            ['encrypt', 'decrypt'],
            'AES-GCM 密钥'
          );
          return makeCryptoKey(
            raw,
            { name: 'AES-GCM', length: raw.length * 8 },
            extractable,
            checked
          );
        }
        if (name === 'HMAC') {
          const hashName = hashDisplayName(algorithm && algorithm.hash);
          const canonicalHash = requireHashAlgo(hashName);
          const checked = checkUsages(usages, ['sign', 'verify'], 'HMAC 密钥');
          return makeCryptoKey(
            raw,
            { name: 'HMAC', hash: { name: canonicalHashToLabel(canonicalHash) } },
            extractable,
            checked
          );
        }
        throw new Error('WebCrypto 仅支持 AES-GCM / HMAC 算法');
      });
    };
    const canonicalHashToLabel = (canonical) => {
      if (canonical === 'sha1') return 'SHA-1';
      if (canonical === 'sha256') return 'SHA-256';
      if (canonical === 'sha384') return 'SHA-384';
      if (canonical === 'sha512') return 'SHA-512';
      if (canonical === 'sha3-256') return 'SHA3-256';
      if (canonical === 'sha3-384') return 'SHA3-384';
      if (canonical === 'sha3-512') return 'SHA3-512';
      if (canonical === 'sha224') return 'SHA-224';
      return canonical.toUpperCase();
    };
    const subtleExportKey = (format, key) => {
      return Promise.resolve().then(() => {
        if (String(format).toLowerCase() !== 'raw') {
          throw new Error('WebCrypto exportKey 仅支持 raw 格式');
        }
        if (!key || !key._raw || !key.algorithm) {
          throw new TypeError('WebCrypto exportKey 需要 CryptoKey');
        }
        if (!key.extractable) {
          throw new Error('WebCrypto 密钥不可导出（extractable=false）');
        }
        return bytesToArrayBuffer(key._raw.slice());
      });
    };
    const subtleGenerateKey = (algorithm, extractable, usages) => {
      return Promise.resolve().then(() => {
        const name = webAlgorithmName(algorithm);
        if (name === 'AES-GCM') {
          const bits = Number(
            algorithm && typeof algorithm === 'object' && algorithm.length !== undefined
              ? algorithm.length
              : 256
          );
          if (bits !== 128 && bits !== 256) {
            throw new Error(
              'WebCrypto AES-GCM 密钥长度仅支持 128 或 256 位（实际 ' + bits + ' 位）'
            );
          }
          const checked = checkUsages(
            usages,
            ['encrypt', 'decrypt'],
            'AES-GCM 密钥'
          );
          return makeCryptoKey(
            randomBytes(bits / 8)._bytes,
            { name: 'AES-GCM', length: bits },
            extractable,
            checked
          );
        }
        if (name === 'HMAC') {
          const hashName = hashDisplayName(algorithm && algorithm.hash);
          const canonicalHash = requireHashAlgo(hashName);
          const bits = Number(
            algorithm && typeof algorithm === 'object' && algorithm.length !== undefined
              ? algorithm.length
              : 256
          );
          if (!isFinite(bits) || bits <= 0 || bits % 8 !== 0 || bits > 4096) {
            throw new Error('WebCrypto HMAC 密钥长度无效（需为 8 的倍数且不超过 4096 位）');
          }
          const checked = checkUsages(usages, ['sign', 'verify'], 'HMAC 密钥');
          return makeCryptoKey(
            randomBytes(bits / 8)._bytes,
            {
              name: 'HMAC',
              hash: { name: canonicalHashToLabel(canonicalHash) },
            },
            extractable,
            checked
          );
        }
        throw new Error('WebCrypto generateKey 仅支持 AES-GCM / HMAC 算法');
      });
    };
    const subtleEncrypt = (algorithm, key, data) => {
      return Promise.resolve().then(() => {
        if (!key || !key._raw || !key.algorithm) {
          throw new TypeError('WebCrypto encrypt 需要 CryptoKey');
        }
        if (key.algorithm.name !== 'AES-GCM') {
          throw new Error('WebCrypto encrypt 仅支持 AES-GCM 密钥');
        }
        if (!key.usages.includes('encrypt')) {
          throw new Error('WebCrypto 密钥用途不包含 encrypt');
        }
        const alg = parseAesGcmAlgorithm(algorithm);
        const iv = toBytes(alg.iv, 'utf8');
        if (iv.length !== 12) {
          throw new Error('WebCrypto AES-GCM iv 必须为 12 字节（实际 ' + iv.length + ' 字节）');
        }
        const tagLength =
          alg.tagLength === undefined ? 128 : Number(alg.tagLength);
        if (tagLength !== 128) {
          throw new Error('WebCrypto AES-GCM 暂仅支持 128 位认证标签');
        }
        const aad =
          alg.additionalData === undefined || alg.additionalData === null
            ? []
            : toBytes(alg.additionalData, 'utf8');
        const plaintext = toBytes(data, 'utf8');
        const response = JSON.parse(
          __apilogueAesGcm(
            JSON.stringify({
              op: 'encrypt',
              bits: key.algorithm.length,
              key_hex: bytesToHex(key._raw),
              nonce_hex: bytesToHex(iv),
              aad_hex: bytesToHex(aad),
              data_hex: bytesToHex(plaintext),
            })
          )
        );
        if (!response || !response.ok) {
          throw new Error((response && response.error) || 'AES-GCM 加密失败');
        }
        return bytesToArrayBuffer(hexToBytes(response.hex || ''));
      });
    };
    const subtleDecrypt = (algorithm, key, data) => {
      return Promise.resolve().then(() => {
        if (!key || !key._raw || !key.algorithm) {
          throw new TypeError('WebCrypto decrypt 需要 CryptoKey');
        }
        if (key.algorithm.name !== 'AES-GCM') {
          throw new Error('WebCrypto decrypt 仅支持 AES-GCM 密钥');
        }
        if (!key.usages.includes('decrypt')) {
          throw new Error('WebCrypto 密钥用途不包含 decrypt');
        }
        const alg = parseAesGcmAlgorithm(algorithm);
        const iv = toBytes(alg.iv, 'utf8');
        if (iv.length !== 12) {
          throw new Error('WebCrypto AES-GCM iv 必须为 12 字节（实际 ' + iv.length + ' 字节）');
        }
        const tagLength =
          alg.tagLength === undefined ? 128 : Number(alg.tagLength);
        if (tagLength !== 128) {
          throw new Error('WebCrypto AES-GCM 暂仅支持 128 位认证标签');
        }
        const aad =
          alg.additionalData === undefined || alg.additionalData === null
            ? []
            : toBytes(alg.additionalData, 'utf8');
        const combined = toBytes(data, 'utf8');
        if (combined.length < 16) {
          throw new Error('WebCrypto AES-GCM 密文缺少 16 字节认证标签');
        }
        const ciphertext = combined.slice(0, combined.length - 16);
        const tag = combined.slice(combined.length - 16);
        const response = JSON.parse(
          __apilogueAesGcm(
            JSON.stringify({
              op: 'decrypt',
              bits: key.algorithm.length,
              key_hex: bytesToHex(key._raw),
              nonce_hex: bytesToHex(iv),
              aad_hex: bytesToHex(aad),
              data_hex: bytesToHex(ciphertext),
              tag_hex: bytesToHex(tag),
            })
          )
        );
        if (!response || !response.ok) {
          throw new Error((response && response.error) || 'AES-GCM 解密失败');
        }
        return bytesToArrayBuffer(hexToBytes(response.hex || ''));
      });
    };
    const hmacKeyAlgorithm = (key) => {
      if (!key || !key._raw || !key.algorithm) {
        throw new TypeError('WebCrypto HMAC 操作需要 CryptoKey');
      }
      if (key.algorithm.name !== 'HMAC') {
        throw new Error('WebCrypto 该操作仅支持 HMAC 密钥');
      }
      const hashName =
        key.algorithm.hash && key.algorithm.hash.name
          ? key.algorithm.hash.name
          : key.algorithm.hash;
      return requireHashAlgo(hashName);
    };
    const subtleSign = (algorithm, key, data) => {
      return Promise.resolve().then(() => {
        const hashAlgo = hmacKeyAlgorithm(key);
        if (!key.usages.includes('sign')) {
          throw new Error('WebCrypto 密钥用途不包含 sign');
        }
        if (webAlgorithmName(algorithm) !== 'HMAC') {
          throw new Error('WebCrypto sign 仅支持 HMAC 算法');
        }
        const bytes = toBytes(data, 'utf8');
        const signature = createHmac(hashAlgo, key._raw).update(bytes).digest()._bytes;
        return bytesToArrayBuffer(signature);
      });
    };
    const subtleVerify = (algorithm, key, signature, data) => {
      return Promise.resolve().then(() => {
        const hashAlgo = hmacKeyAlgorithm(key);
        if (!key.usages.includes('verify')) {
          throw new Error('WebCrypto 密钥用途不包含 verify');
        }
        if (webAlgorithmName(algorithm) !== 'HMAC') {
          throw new Error('WebCrypto verify 仅支持 HMAC 算法');
        }
        const expected = createHmac(hashAlgo, key._raw)
          .update(toBytes(data, 'utf8'))
          .digest()._bytes;
        const actual = toBytes(signature, 'utf8');
        if (actual.length !== expected.length) return false;
        return timingSafeEqual(actual, expected);
      });
    };
    const subtle = {
      digest: subtleDigest,
      importKey: subtleImportKey,
      exportKey: subtleExportKey,
      generateKey: subtleGenerateKey,
      encrypt: subtleEncrypt,
      decrypt: subtleDecrypt,
      sign: subtleSign,
      verify: subtleVerify,
    };
    const webcrypto = {
      getRandomValues,
      randomUUID,
      subtle,
    };
    globalThis.crypto = webcrypto;

    const SUPPORTED_CIPHERS = [];
    for (const bits of [128, 192, 256]) {
      for (const mode of ['cbc', 'ecb', 'ctr', 'ofb', 'cfb']) {
        SUPPORTED_CIPHERS.push('aes-' + bits + '-' + mode);
      }
    }
    SUPPORTED_CIPHERS.push(
      'des-ede3-cbc',
      'des-ede3',
      'des-cbc',
      'des-ecb',
      'aes-128-gcm',
      'aes-256-gcm'
    );
    const parseCipherSpec = (cipherName) => {
      const raw = String(cipherName == null ? '' : cipherName)
        .trim()
        .toLowerCase()
        .replace(/_/g, '-');
      const gcm = /^aes-?(128|256)-gcm$/.exec(raw);
      if (gcm) {
        const bits = Number(gcm[1]);
        return {
          algorithm: 'AES',
          keyLen: bits / 8,
          ivLen: 12,
          blockSize: 16,
          mode: 'GCM',
          bits,
        };
      }
      if (/^aes-?(192)-gcm$/.test(raw)) {
        throw new Error('crypto 暂不支持 aes-192-gcm（仅支持 aes-128-gcm / aes-256-gcm）');
      }
      const aes = /^aes-?(128|192|256)-(cbc|ecb|ctr|ofb|cfb)$/.exec(raw);
      if (aes) {
        const bits = Number(aes[1]);
        const mode = aes[2].toUpperCase();
        return {
          algorithm: 'AES',
          keyLen: bits / 8,
          ivLen: mode === 'ECB' ? 0 : 16,
          blockSize: 16,
          mode,
        };
      }
      if (raw === 'des-ede3-cbc' || raw === 'des-ede3') {
        const mode = raw === 'des-ede3' ? 'ECB' : 'CBC';
        return {
          algorithm: 'TripleDES',
          keyLen: 24,
          ivLen: mode === 'ECB' ? 0 : 8,
          blockSize: 8,
          mode,
        };
      }
      if (raw === 'des-cbc' || raw === 'des-ecb') {
        const mode = raw === 'des-ecb' ? 'ECB' : 'CBC';
        return {
          algorithm: 'DES',
          keyLen: 8,
          ivLen: mode === 'ECB' ? 0 : 8,
          blockSize: 8,
          mode,
        };
      }
      throw new Error('crypto 不支持的 cipher：' + cipherName);
    };
    const normalizeCipherIv = (cipherName, spec, iv) => {
      if (spec.mode === 'ECB') {
        if (iv !== undefined && iv !== null && toBytes(iv, 'utf8').length > 0) {
          throw new Error('crypto ' + spec.mode + ' 模式不需要 iv');
        }
        return [];
      }
      if (iv === undefined || iv === null) {
        throw new Error('crypto ' + spec.mode + ' 模式需要提供 iv');
      }
      const bytes = toBytes(iv, 'utf8');
      if (bytes.length !== spec.ivLen) {
        throw new Error(
          'crypto ' + cipherName + ' IV 长度必须为 ' + spec.ivLen + ' 字节（实际 ' + bytes.length + ' 字节）'
        );
      }
      return bytes;
    };
    const makeCipher = (spec, keyBytes, ivBytes, encrypt) => {
      const keyHex = bytesToHex(keyBytes);
      const blockSize = spec.blockSize;
      const mode = spec.mode;
      const op = encrypt ? 'encrypt' : 'decrypt';
      let currentIv = ivBytes.slice();
      let pending = [];
      let finished = false;
      let autoPadding = true;
      let streamBlock = [];
      let streamOffset = 0;
      let streamCounter = ivBytes.slice();
      let streamFeedback = ivBytes.slice();

      const nativeTransform = (data, transformMode, padding, iv) => {
        const request = {
          op: op,
          algorithm: spec.algorithm,
          mode: transformMode,
          padding: padding,
          key_hex: keyHex,
          data_hex: bytesToHex(data),
        };
        if (transformMode !== 'ECB') request.iv_hex = bytesToHex(iv);
        return nativeCipherCall(request);
      };
      const runBlockMode = (data) => {
        if (data.length === 0) return [];
        const output = nativeTransform(data, mode, 'NoPadding', currentIv);
        if (mode === 'CBC' || mode === 'CFB') {
          currentIv = encrypt
            ? output.slice(output.length - blockSize)
            : data.slice(data.length - blockSize);
        }
        return output;
      };
      const nativeEcbEncryptBlock = (block) =>
        nativeCipherCall({
          op: 'encrypt',
          algorithm: spec.algorithm,
          mode: 'ECB',
          padding: 'NoPadding',
          key_hex: keyHex,
          data_hex: bytesToHex(block),
        });
      const incrementCounter = () => {
        for (let i = streamCounter.length - 1; i >= 0; i--) {
          streamCounter[i] = (streamCounter[i] + 1) & 0xff;
          if (streamCounter[i] !== 0) break;
        }
      };
      const processStream = (bytes) => {
        const output = [];
        if (mode === 'CTR') {
          for (const byte of bytes) {
            if (streamOffset === 0) {
              streamBlock = nativeEcbEncryptBlock(streamCounter);
              incrementCounter();
            }
            output.push(byte ^ streamBlock[streamOffset]);
            streamOffset = (streamOffset + 1) % blockSize;
          }
          return output;
        }
        if (mode === 'OFB') {
          for (const byte of bytes) {
            if (streamOffset === 0) {
              streamBlock = nativeEcbEncryptBlock(streamFeedback);
              streamFeedback = streamBlock.slice();
            }
            output.push(byte ^ streamBlock[streamOffset]);
            streamOffset = (streamOffset + 1) % blockSize;
          }
          return output;
        }
        return output;
      };
      const formatOutput = (bytes, outputEncoding) => {
        const buffer = globalThis.Buffer.from(bytes);
        if (outputEncoding === undefined || outputEncoding === null || outputEncoding === 'buffer') {
          return buffer;
        }
        return buffer.toString(outputEncoding);
      };
      const api = {
        update(data, inputEncoding, outputEncoding) {
          if (finished) throw new Error('crypto Cipher 已结束，不能再 update');
          let inputEnc = 'utf8';
          let outputEnc;
          if (typeof data === 'string') {
            if (typeof inputEncoding === 'string') inputEnc = inputEncoding;
            if (typeof outputEncoding === 'string') outputEnc = outputEncoding;
          } else if (typeof outputEncoding === 'string') {
            outputEnc = outputEncoding;
          } else if (typeof inputEncoding === 'string') {
            outputEnc = inputEncoding;
          }
          const bytes = toBytes(data, inputEnc);
          let output = [];
          if (mode === 'CBC' || mode === 'ECB') {
            pending = pending.concat(bytes);
            if (encrypt) {
              const complete = pending.length - (pending.length % blockSize);
              if (complete > 0) {
                output = runBlockMode(pending.slice(0, complete));
                pending = pending.slice(complete);
              }
            } else if (autoPadding) {
              const completeBlocks = Math.floor(pending.length / blockSize);
              const processBlocks = Math.max(0, completeBlocks - 1);
              if (processBlocks > 0) {
                const take = processBlocks * blockSize;
                output = runBlockMode(pending.slice(0, take));
                pending = pending.slice(take);
              }
            } else {
              const complete = pending.length - (pending.length % blockSize);
              if (complete > 0) {
                output = runBlockMode(pending.slice(0, complete));
                pending = pending.slice(complete);
              }
            }
          } else if (mode === 'CFB') {
            pending = pending.concat(bytes);
            const complete = pending.length - (pending.length % blockSize);
            if (complete > 0) {
              output = runBlockMode(pending.slice(0, complete));
              pending = pending.slice(complete);
            }
          } else {
            output = processStream(bytes);
          }
          return formatOutput(output, outputEnc);
        },
        final(outputEncoding) {
          if (finished) throw new Error('crypto Cipher 已结束，不能再 final');
          finished = true;
          let output = [];
          if (mode === 'CBC' || mode === 'ECB') {
            if (encrypt) {
              if (autoPadding) {
                output = nativeTransform(pending, mode, 'Pkcs7', currentIv);
                pending = [];
              } else {
                if (pending.length > 0) {
                  throw new Error('数据长度必须是块大小 ' + blockSize + ' 的整数倍');
                }
              }
            } else if (autoPadding) {
              if (pending.length === 0 || pending.length % blockSize !== 0) {
                throw new Error('数据长度必须是块大小 ' + blockSize + ' 的整数倍');
              }
              output = nativeTransform(pending, mode, 'Pkcs7', currentIv);
              pending = [];
            } else if (pending.length > 0) {
              throw new Error('数据长度必须是块大小 ' + blockSize + ' 的整数倍');
            }
          } else if (mode === 'CFB') {
            if (pending.length > 0) {
              const keystream = nativeEcbEncryptBlock(currentIv);
              output = pending.map((byte, index) => byte ^ keystream[index]);
              pending = [];
            }
          }
          return formatOutput(output, outputEncoding);
        },
        setAutoPadding(value) {
          if (finished) throw new Error('crypto Cipher 已结束，不能修改 padding');
          autoPadding = value === undefined ? true : !!value;
          return api;
        },
        setAAD() {
          throw new Error('crypto Cipher 暂不支持 GCM / AEAD setAAD');
        },
        getAuthTag() {
          throw new Error('crypto Cipher 暂不支持 GCM / AEAD getAuthTag');
        },
        setAuthTag() {
          throw new Error('crypto Cipher 暂不支持 GCM / AEAD setAuthTag');
        },
      };
      return api;
    };
    const makeGcmCipher = (spec, keyBytes, ivBytes, encrypt) => {
      let finished = false;
      let aad = [];
      let chunks = [];
      let authTag = null;
      const formatOutput = (bytes, outputEncoding) => {
        const buffer = globalThis.Buffer.from(bytes);
        if (
          outputEncoding === undefined ||
          outputEncoding === null ||
          outputEncoding === 'buffer'
        ) {
          return buffer;
        }
        return buffer.toString(outputEncoding);
      };
      const api = {
        update(data, inputEncoding, outputEncoding) {
          if (finished) throw new Error('crypto Cipher 已结束，不能再 update');
          let inputEnc = 'utf8';
          let outputEnc;
          if (typeof data === 'string') {
            if (typeof inputEncoding === 'string') inputEnc = inputEncoding;
            if (typeof outputEncoding === 'string') outputEnc = outputEncoding;
          } else if (typeof outputEncoding === 'string') {
            outputEnc = outputEncoding;
          } else if (typeof inputEncoding === 'string') {
            outputEnc = inputEncoding;
          }
          const bytes = toBytes(data, inputEnc);
          for (const byte of bytes) chunks.push(byte);
          return formatOutput([], outputEnc);
        },
        final(outputEncoding) {
          if (finished) throw new Error('crypto Cipher 已结束，不能再 final');
          finished = true;
          const request = {
            op: encrypt ? 'encrypt' : 'decrypt',
            bits: spec.bits,
            key_hex: bytesToHex(keyBytes),
            nonce_hex: bytesToHex(ivBytes),
            aad_hex: bytesToHex(aad),
            data_hex: bytesToHex(chunks),
          };
          if (!encrypt) {
            if (!authTag) {
              throw new Error('GCM 解密需要先调用 setAuthTag');
            }
            request.tag_hex = bytesToHex(authTag);
          }
          const response = JSON.parse(__apilogueAesGcm(JSON.stringify(request)));
          if (!response || !response.ok) {
            throw new Error(
              (response && response.error) ||
                (encrypt ? 'AES-GCM 加密失败' : 'AES-GCM 解密失败')
            );
          }
          const output = hexToBytes(response.hex || '');
          if (encrypt) {
            if (output.length < 16) {
              throw new Error('AES-GCM 加密结果缺少认证标签');
            }
            authTag = output.slice(output.length - 16);
            return formatOutput(output.slice(0, output.length - 16), outputEncoding);
          }
          return formatOutput(output, outputEncoding);
        },
        setAAD(buffer, options) {
          if (finished) throw new Error('crypto Cipher 已结束，不能修改 AAD');
          const encoding =
            options && typeof options === 'object' && typeof options.encoding === 'string'
              ? options.encoding
              : 'utf8';
          aad = toBytes(buffer, encoding);
          return api;
        },
        getAuthTag() {
          if (!encrypt || !authTag) {
            throw new Error('getAuthTag 仅可在 GCM 加密 final 后调用');
          }
          return globalThis.Buffer.from(authTag);
        },
        setAuthTag(tag) {
          if (encrypt) throw new Error('setAuthTag 仅用于 GCM 解密');
          if (finished) throw new Error('crypto Cipher 已结束，不能再 setAuthTag');
          const bytes = toBytes(tag, 'utf8');
          if (bytes.length !== 16) {
            throw new Error(
              'GCM 认证标签长度必须为 16 字节（实际 ' + bytes.length + ' 字节）'
            );
          }
          authTag = bytes;
          return api;
        },
        setAutoPadding() {
          return api;
        },
      };
      return api;
    };
    const createCipheriv = (cipherName, key, iv) => {
      const spec = parseCipherSpec(cipherName);
      const keyBytes = toBytes(key, 'utf8');
      if (keyBytes.length !== spec.keyLen) {
        throw new Error(
          'crypto ' + cipherName + ' 密钥长度必须为 ' + spec.keyLen + ' 字节（实际 ' + keyBytes.length + ' 字节）'
        );
      }
      const ivBytes = normalizeCipherIv(cipherName, spec, iv);
      if (spec.mode === 'GCM') {
        return makeGcmCipher(spec, keyBytes, ivBytes, true);
      }
      return makeCipher(spec, keyBytes, ivBytes, true);
    };
    const createDecipheriv = (cipherName, key, iv) => {
      const spec = parseCipherSpec(cipherName);
      const keyBytes = toBytes(key, 'utf8');
      if (keyBytes.length !== spec.keyLen) {
        throw new Error(
          'crypto ' + cipherName + ' 密钥长度必须为 ' + spec.keyLen + ' 字节（实际 ' + keyBytes.length + ' 字节）'
        );
      }
      const ivBytes = normalizeCipherIv(cipherName, spec, iv);
      if (spec.mode === 'GCM') {
        return makeGcmCipher(spec, keyBytes, ivBytes, false);
      }
      return makeCipher(spec, keyBytes, ivBytes, false);
    };
    const x509PemEncode = (label, der) => {
      const base64 = globalThis.Buffer.from(der).toString('base64');
      const lines = base64.match(/.{1,64}/g) || [];
      return (
        '-----BEGIN ' + label + '-----\n' +
        lines.join('\n') +
        '\n-----END ' + label + '-----\n'
      );
    };
    const asymNative = (payload) => {
      if (typeof __apilogueAsym !== 'function') {
        throw new Error('非对称密钥操作不可用：缺少原生支持');
      }
      const response = JSON.parse(__apilogueAsym(JSON.stringify(payload)));
      if (!response || !response.ok) {
        throw new Error((response && response.error) || '非对称密钥操作失败');
      }
      return response;
    };
    const asymInfoFromResponse = (response) => ({
      key_type: response.key_type || 'unknown',
      named_curve: response.named_curve || undefined,
    });
    function KeyObject(type, der, info) {
      if (!(this instanceof KeyObject)) throw new TypeError('KeyObject 需要使用 new 构造');
      const bytes = globalThis.Buffer.from(der);
      const meta = info || {};
      Object.defineProperty(this, '_der', { value: bytes, enumerable: false });
      Object.defineProperty(this, '_info', { value: meta, enumerable: false });
      this.type = type;
      this.extractable = true;
      this.asymmetricKeyType = meta.key_type || 'unknown';
      this.asymmetricKeyDetails = meta.named_curve
        ? { namedCurve: meta.named_curve }
        : {};
    }
    KeyObject.prototype.export = function (options) {
      const opts =
        typeof options === 'string' ? { type: options } : options || {};
      if (opts.cipher || opts.passphrase) {
        throw new Error('KeyObject 加密导出暂不支持');
      }
      const format = String(opts.format || 'pem').toLowerCase();
      const expected = this.type === 'private' ? 'pkcs8' : 'spki';
      const type = String(opts.type || expected).toLowerCase();
      if (type !== expected) {
        throw new Error(
          (this.type === 'private' ? '私钥' : '公钥') + '仅支持导出 ' + expected + ' 格式'
        );
      }
      if (format === 'der') return globalThis.Buffer.from(this._der);
      if (format === 'pem') {
        return x509PemEncode(
          this.type === 'private' ? 'PRIVATE KEY' : 'PUBLIC KEY',
          this._der
        );
      }
      if (format === 'jwk') throw new Error('KeyObject JWK 导出暂不支持');
      throw new Error('KeyObject 不支持的导出格式：' + format);
    };
    KeyObject.prototype.equals = function (other) {
      return (
        other instanceof KeyObject &&
        this.type === other.type &&
        this._der.equals(other._der)
      );
    };
    const keyPemDecode = (text) => {
      const match = /-----BEGIN ([A-Z0-9 ]+)-----([\s\S]*?)-----END \1-----/.exec(text);
      if (!match) throw new Error('密钥 PEM 格式无效：缺少 BEGIN / END 标记');
      const label = match[1];
      if (label.indexOf('ENCRYPTED') >= 0) {
        throw new Error('暂不支持加密的 PEM 私钥');
      }
      const isPrivate = /PRIVATE KEY/.test(label);
      const der = globalThis.Buffer.from(
        match[2].replace(/\s+/g, ''),
        'base64'
      );
      return { kind: isPrivate ? 'private' : 'public', der };
    };
    const normalizeKeyInput = (input, defaultKind) => {
      if (input instanceof KeyObject) return { object: input };
      if (
        input &&
        typeof input === 'object' &&
        input.key !== undefined &&
        !globalThis.Buffer.isBuffer(input) &&
        !(input instanceof ArrayBuffer) &&
        !(typeof ArrayBuffer.isView === 'function' && ArrayBuffer.isView(input))
      ) {
        if (input.passphrase || input.cipher) {
          throw new Error('暂不支持加密私钥');
        }
        const type = input.type ? String(input.type).toLowerCase() : undefined;
        const format = input.format ? String(input.format).toLowerCase() : undefined;
        if (format === 'der' || (typeof input.key !== 'string' && type === 'pkcs8') || type === 'spki') {
          const der = globalThis.Buffer.from(input.key);
          return {
            kind:
              type === 'spki' ? 'public' : type === 'pkcs8' ? 'private' : defaultKind,
            der,
          };
        }
        input = input.key;
      }
      if (typeof input === 'string') {
        const decoded = keyPemDecode(input);
        return decoded;
      }
      return { kind: defaultKind, der: globalThis.Buffer.from(input) };
    };
    const parsePrivateDer = (der) => {
      const response = asymNative({
        op: 'describe_private',
        key_hex: der.toString('hex'),
      });
      return {
        info: asymInfoFromResponse(response),
        publicSpki: globalThis.Buffer.from(response.public_spki_hex, 'hex'),
      };
    };
    const createPrivateKey = (input) => {
      const normalized = normalizeKeyInput(input, 'private');
      if (normalized.object) {
        if (normalized.object.type !== 'private') {
          throw new Error('createPrivateKey 需要私钥，传入的是公钥');
        }
        return normalized.object;
      }
      if (normalized.kind !== 'private') {
        throw new Error('createPrivateKey 需要私钥（PKCS#8 PEM / DER）');
      }
      const parsed = parsePrivateDer(normalized.der);
      return new KeyObject('private', normalized.der, parsed.info);
    };
    const createPublicKey = (input) => {
      if (input instanceof KeyObject) {
        if (input.type === 'public') return input;
        const parsed = parsePrivateDer(input._der);
        return new KeyObject('public', parsed.publicSpki, parsed.info);
      }
      if (input instanceof X509Certificate) return input.publicKey;
      const normalized = normalizeKeyInput(input, 'public');
      if (normalized.object) return createPublicKey(normalized.object);
      if (normalized.kind === 'private') {
        const parsed = parsePrivateDer(normalized.der);
        return new KeyObject('public', parsed.publicSpki, parsed.info);
      }
      const response = asymNative({
        op: 'describe_public',
        key_hex: normalized.der.toString('hex'),
      });
      return new KeyObject(
        'public',
        normalized.der,
        asymInfoFromResponse(response)
      );
    };
    const keyExportEncoding = (key, encoding, label) => {
      if (encoding === undefined || encoding === null) return key;
      if (typeof encoding !== 'object') {
        throw new TypeError(label + ' 必须是编码选项对象');
      }
      if (encoding.cipher || encoding.passphrase) {
        throw new Error('暂不支持加密导出密钥');
      }
      return key.export({
        type:
          encoding.type ||
          (key.type === 'private' ? 'pkcs8' : 'spki'),
        format: encoding.format || 'pem',
      });
    };
    const generateKeyPairSync = (type, options) => {
      const kind = String(type == null ? '' : type).trim().toLowerCase();
      const opts = options || {};
      if (kind !== 'ed25519' && kind !== 'ec') {
        throw new Error('generateKeyPairSync 仅支持 ec 与 ed25519（暂不支持 RSA）');
      }
      let curve = '';
      if (kind === 'ec') {
        const rawCurve = String(
          opts.namedCurve == null ? '' : opts.namedCurve
        )
          .trim()
          .toLowerCase();
        if (
          ['prime256v1', 'secp256r1', 'p-256', 'p256'].indexOf(rawCurve) >= 0
        ) {
          curve = 'p256';
        } else if (
          ['secp384r1', 'p-384', 'p384'].indexOf(rawCurve) >= 0
        ) {
          curve = 'p384';
        } else {
          throw new Error(
            'ec 仅支持 namedCurve prime256v1 / secp384r1（实际 ' + rawCurve + '）'
          );
        }
      }
      const response = asymNative({ op: 'generate', kind, curve });
      const info = asymInfoFromResponse(response);
      const publicKey = new KeyObject(
        'public',
        globalThis.Buffer.from(response.public_spki_hex, 'hex'),
        info
      );
      const privateKey = new KeyObject(
        'private',
        globalThis.Buffer.from(response.private_pkcs8_hex, 'hex'),
        info
      );
      return {
        publicKey: keyExportEncoding(
          publicKey,
          opts.publicKeyEncoding,
          'publicKeyEncoding'
        ),
        privateKey: keyExportEncoding(
          privateKey,
          opts.privateKeyEncoding,
          'privateKeyEncoding'
        ),
      };
    };
    const generateKeyPair = (type, options, callback) => {
      let opts = options;
      let cb = callback;
      if (typeof opts === 'function') {
        cb = opts;
        opts = undefined;
      }
      if (typeof cb !== 'function') {
        throw new TypeError('generateKeyPair 需要回调函数');
      }
      globalThis.setTimeout(() => {
        try {
          const result = generateKeyPairSync(type, opts);
          cb(null, result.publicKey, result.privateKey);
        } catch (error) {
          cb(error);
        }
      }, 0);
    };
    const keySignAlgorithm = (algorithm, key) => {
      const raw =
        typeof algorithm === 'string'
          ? algorithm
          : algorithm && typeof algorithm === 'object' && algorithm.name !== undefined
            ? String(algorithm.name)
            : algorithm;
      if (key.asymmetricKeyType === 'ed25519') {
        if (
          raw === null ||
          raw === undefined ||
          String(raw).toLowerCase() === 'ed25519'
        ) {
          return null;
        }
        throw new Error('Ed25519 签名 / 验签的 algorithm 必须为 null');
      }
      if (key.asymmetricKeyType === 'ec') {
        const curve =
          key.asymmetricKeyDetails && key.asymmetricKeyDetails.namedCurve;
        const expected = curve === 'secp384r1' ? 'sha384' : 'sha256';
        const normalized = String(raw == null ? '' : raw)
          .trim()
          .toLowerCase()
          .replace(/[-_]/g, '')
          .replace(/^(rsa|ecdsa)/, '');
        if (normalized === expected) return expected;
        throw new Error(
          'ECDSA 签名 / 验签仅支持与该曲线匹配的 ' +
            expected +
            '（当前 ' +
            (curve || 'prime256v1') +
            '）'
        );
      }
      throw new Error('签名 / 验签仅支持 Ed25519 与 EC P-256 / P-384 密钥');
    };
    const signSync = (algorithm, data, key) => {
      const privateKey = createPrivateKey(key);
      keySignAlgorithm(algorithm, privateKey);
      const bytes = globalThis.Buffer.from(toBytes(data, 'utf8'));
      const response = asymNative({
        op: 'sign',
        key_hex: privateKey._der.toString('hex'),
        data_hex: bytes.toString('hex'),
      });
      return globalThis.Buffer.from(response.signature_hex, 'hex');
    };
    const verifySync = (algorithm, data, key, signature) => {
      const publicKey = createPublicKey(key);
      keySignAlgorithm(algorithm, publicKey);
      const bytes = globalThis.Buffer.from(toBytes(data, 'utf8'));
      const signatureBytes =
        typeof signature === 'string'
          ? globalThis.Buffer.from(signature, 'utf8')
          : globalThis.Buffer.from(toBytes(signature));
      const response = asymNative({
        op: 'verify',
        key_hex: publicKey._der.toString('hex'),
        data_hex: bytes.toString('hex'),
        signature_hex: signatureBytes.toString('hex'),
      });
      return response.valid === true;
    };
    const sign = (algorithm, data, key, callback) => {
      if (typeof callback === 'function') {
        globalThis.setTimeout(() => {
          try {
            callback(null, signSync(algorithm, data, key));
          } catch (error) {
            callback(error);
          }
        }, 0);
        return undefined;
      }
      return signSync(algorithm, data, key);
    };
    const verify = (algorithm, data, key, signature) =>
      verifySync(algorithm, data, key, signature);
    const createSign = (algorithm) => {
      const parts = [];
      const api = {
        update(data, inputEncoding) {
          parts.push(
            globalThis.Buffer.from(toBytes(data, inputEncoding || 'utf8'))
          );
          return api;
        },
        sign(key, outputEncoding) {
          const combined = globalThis.Buffer.concat(parts);
          const signature = signSync(algorithm, combined, key);
          if (outputEncoding === undefined || outputEncoding === null) {
            return signature;
          }
          return signature.toString(outputEncoding);
        },
      };
      return api;
    };
    const createVerify = (algorithm) => {
      const parts = [];
      const api = {
        update(data, inputEncoding) {
          parts.push(
            globalThis.Buffer.from(toBytes(data, inputEncoding || 'utf8'))
          );
          return api;
        },
        verify(key, signature, signatureEncoding) {
          const combined = globalThis.Buffer.concat(parts);
          const signatureBytes =
            typeof signature === 'string'
              ? globalThis.Buffer.from(signature, signatureEncoding || 'utf8')
              : globalThis.Buffer.from(toBytes(signature));
          return verifySync(algorithm, combined, key, signatureBytes);
        },
      };
      return api;
    };
    const x509NormalizeHost = (value) =>
      String(value == null ? '' : value).trim().toLowerCase().replace(/\.$/, '');
    const x509DnsMatch = (pattern, host) => {
      const normalized = x509NormalizeHost(pattern);
      if (!normalized || !host) return false;
      if (normalized === host) return true;
      if (normalized.startsWith('*.')) {
        const suffix = normalized.slice(1);
        if (!host.endsWith(suffix)) return false;
        const label = host.slice(0, host.length - suffix.length);
        return label.length > 0 && label.indexOf('.') === -1;
      }
      return false;
    };
    function X509Certificate(cert) {
      if (!(this instanceof X509Certificate)) {
        throw new TypeError('X509Certificate 需要使用 new 构造');
      }
      if (typeof __apilogueX509 !== 'function') {
        throw new Error('X509Certificate 不可用：缺少原生支持');
      }
      const data =
        typeof cert === 'string'
          ? globalThis.Buffer.from(cert, 'utf8')
          : globalThis.Buffer.from(cert);
      const response = JSON.parse(
        __apilogueX509(JSON.stringify({ data_hex: data.toString('hex') }))
      );
      if (!response || !response.ok) {
        throw new Error((response && response.error) || 'X509Certificate 解析失败');
      }
      const raw = globalThis.Buffer.from(response.raw_hex || '', 'hex');
      const internal = {
        sanDns: Array.isArray(response.san_dns) ? response.san_dns.slice() : [],
        sanIp: Array.isArray(response.san_ip) ? response.san_ip.slice() : [],
        sanEmail: Array.isArray(response.san_email) ? response.san_email.slice() : [],
        sanUri: Array.isArray(response.san_uri) ? response.san_uri.slice() : [],
        subjectCn: Array.isArray(response.subject_cn) ? response.subject_cn.slice() : [],
      };
      Object.defineProperty(this, '_x509', { value: internal, enumerable: false });
      this.raw = raw;
      this.subject = response.subject || '';
      this.issuer = response.issuer || '';
      this.validFrom = response.valid_from || '';
      this.validTo = response.valid_to || '';
      this.validFromDate = new Date(Number(response.valid_from_ms) || 0);
      this.validToDate = new Date(Number(response.valid_to_ms) || 0);
      this.serialNumber = response.serial_number || '';
      this.fingerprint = response.fingerprint || '';
      this.fingerprint256 = response.fingerprint256 || '';
      this.fingerprint512 = response.fingerprint512 || '';
      this.subjectAltName = response.subject_alt_name || undefined;
      this.keyUsage = Array.isArray(response.key_usage) ? response.key_usage.slice() : [];
      this.ca = !!response.ca;
      this.infoAccess = response.info_access || '';
      this.issuerCertificate = undefined;
      this.publicKey = new KeyObject(
        'public',
        globalThis.Buffer.from(response.public_key_hex || '', 'hex'),
        {
          key_type: response.public_key_type,
          named_curve: response.named_curve || undefined,
        }
      );
    }
    X509Certificate.prototype.checkHost = function (name, options) {
      const host = x509NormalizeHost(name);
      if (!host) return undefined;
      const mode = options && options.subject ? String(options.subject) : 'default';
      for (const pattern of this._x509.sanDns) {
        if (x509DnsMatch(pattern, host)) return pattern;
      }
      if (mode !== 'never' && (mode === 'always' || this._x509.sanDns.length === 0)) {
        for (const cn of this._x509.subjectCn) {
          if (x509DnsMatch(cn, host)) return cn;
        }
      }
      return undefined;
    };
    X509Certificate.prototype.checkIP = function (ip) {
      const target = String(ip == null ? '' : ip)
        .trim()
        .replace(/^\[|\]$/g, '')
        .toLowerCase();
      if (!target) return undefined;
      for (const candidate of this._x509.sanIp) {
        if (String(candidate).toLowerCase() === target) return candidate;
      }
      return undefined;
    };
    X509Certificate.prototype.checkEmail = function (email) {
      const target = String(email == null ? '' : email).trim().toLowerCase();
      if (!target) return undefined;
      for (const candidate of this._x509.sanEmail) {
        if (String(candidate).toLowerCase() === target) return candidate;
      }
      return undefined;
    };
    X509Certificate.prototype.checkIssued = function (other) {
      if (!(other instanceof X509Certificate)) {
        throw new TypeError('X509Certificate.checkIssued 需要 X509Certificate 参数');
      }
      return this.issuer === other.subject;
    };
    X509Certificate.prototype.toString = function () {
      return x509PemEncode('CERTIFICATE', this.raw);
    };
    X509Certificate.prototype.toJSON = function () {
      return {
        subject: this.subject,
        issuer: this.issuer,
        subjectAltName: this.subjectAltName,
        validFrom: this.validFrom,
        validTo: this.validTo,
        validFromDate: this.validFromDate,
        validToDate: this.validToDate,
        serialNumber: this.serialNumber,
        fingerprint: this.fingerprint,
        fingerprint256: this.fingerprint256,
        fingerprint512: this.fingerprint512,
        keyUsage: this.keyUsage.slice(),
        ca: this.ca,
        infoAccess: this.infoAccess,
        raw: this.raw,
      };
    };
    X509Certificate.prototype.toLegacyObject = function () {
      return {
        subject: this.subject,
        issuer: this.issuer,
        valid_from: this.validFrom,
        valid_to: this.validTo,
        serial_number: this.serialNumber,
        fingerprint: this.fingerprint,
        fingerprint256: this.fingerprint256,
        subjectaltname: this.subjectAltName,
        keyUsage: this.keyUsage.slice(),
        ca: this.ca,
        raw: this.raw,
      };
    };
    X509Certificate.prototype.verify = function (publicKey) {
      const key =
        publicKey === undefined || publicKey === null
          ? this.publicKey
          : createPublicKey(publicKey);
      const response = asymNative({
        op: 'verify_cert',
        cert_hex: this.raw.toString('hex'),
        public_hex: key && key._der ? key._der.toString('hex') : '',
      });
      return response.valid === true;
    };
    X509Certificate.prototype.checkPrivateKey = function (privateKey) {
      const privateObject = createPrivateKey(privateKey);
      const derived = createPublicKey(privateObject);
      return derived._der.equals(this.publicKey._der);
    };
    return {
      createHash,
      createHmac,
      createCipheriv,
      createDecipheriv,
      pbkdf2Sync,
      randomBytes,
      randomFillSync,
      randomFill,
      randomInt,
      getRandomValues,
      webcrypto,
      randomUUID,
      timingSafeEqual,
      KeyObject,
      createPrivateKey,
      createPublicKey,
      generateKeyPairSync,
      generateKeyPair,
      sign,
      verify,
      createSign,
      createVerify,
      X509Certificate,
      getHashes: () => SUPPORTED_HASHES.slice(),
      getCiphers: () => SUPPORTED_CIPHERS.slice(),
    };
  })();

  // ---- Web URL / URLSearchParams and Node url module ----
  const nodeUrlModule = (() => {
    const symbolIterator =
      typeof Symbol !== 'undefined' && Symbol.iterator ? Symbol.iterator : null;
    const makeIterator = (values) => {
      let index = 0;
      const iterator = {
        next: () => {
          if (index < values.length) {
            const value = values[index++];
            return { value: value, done: false };
          }
          return { value: undefined, done: true };
        },
      };
      if (symbolIterator) iterator[symbolIterator] = () => iterator;
      return iterator;
    };
    const decodeQuery = (value) => {
      try {
        return decodeURIComponent(String(value).replace(/\+/g, ' '));
      } catch (e) {
        return String(value);
      }
    };
    const encodeQuery = (value) =>
      encodeURIComponent(String(value))
        .replace(/[!'()~]/g, (c) => '%' + c.charCodeAt(0).toString(16).toUpperCase())
        .replace(/%20/g, '+');
    function URLSearchParams(init) {
      if (!(this instanceof URLSearchParams)) return new URLSearchParams(init);
      const pairs = [];
      const self = this;
      const appendPair = (name, value) => {
        pairs.push([String(name), String(value)]);
      };
      if (init !== undefined && init !== null) {
        if (typeof init === 'string') {
          let text = init;
          if (text.startsWith('?')) text = text.slice(1);
          if (text !== '') {
            for (const part of text.split('&')) {
              if (part === '') continue;
              const eq = part.indexOf('=');
              const rawName = eq >= 0 ? part.slice(0, eq) : part;
              const rawValue = eq >= 0 ? part.slice(eq + 1) : '';
              appendPair(decodeQuery(rawName), decodeQuery(rawValue));
            }
          }
        } else if (init && typeof init === 'object' && init.__isURLSearchParams) {
          for (const pair of init._pairs) appendPair(pair[0], pair[1]);
        } else if (Array.isArray(init)) {
          for (const pair of init) {
            if (Array.isArray(pair) || ArrayBuffer.isView(pair)) {
              appendPair(pair[0], pair[1]);
            } else if (pair && typeof pair === 'object') {
              appendPair(pair.name !== undefined ? pair.name : pair[0], pair.value !== undefined ? pair.value : pair[1]);
            }
          }
        } else if (typeof init === 'object') {
          for (const key of Object.keys(init)) {
            const value = init[key];
            if (Array.isArray(value)) {
              for (const item of value) appendPair(key, item);
            } else {
              appendPair(key, value);
            }
          }
        }
      }
      Object.defineProperty(self, '__isURLSearchParams', { value: true, enumerable: false });
      Object.defineProperty(self, '_pairs', { value: pairs, enumerable: false });
      self.append = (name, value) => {
        appendPair(name, value);
      };
      self.delete = (name) => {
        const target = String(name);
        for (let i = pairs.length - 1; i >= 0; i--) {
          if (pairs[i][0] === target) pairs.splice(i, 1);
        }
      };
      self.get = (name) => {
        const target = String(name);
        for (const pair of pairs) {
          if (pair[0] === target) return pair[1];
        }
        return null;
      };
      self.getAll = (name) => {
        const target = String(name);
        const out = [];
        for (const pair of pairs) {
          if (pair[0] === target) out.push(pair[1]);
        }
        return out;
      };
      self.has = (name) => {
        const target = String(name);
        return pairs.some((pair) => pair[0] === target);
      };
      self.set = (name, value) => {
        const target = String(name);
        const nextValue = String(value);
        let replaced = false;
        for (let i = 0; i < pairs.length; i++) {
          if (pairs[i][0] === target) {
            if (!replaced) {
              pairs[i][1] = nextValue;
              replaced = true;
            } else {
              pairs.splice(i, 1);
              i -= 1;
            }
          }
        }
        if (!replaced) pairs.push([target, nextValue]);
      };
      self.sort = () => {
        pairs.sort((a, b) => (a[0] < b[0] ? -1 : a[0] > b[0] ? 1 : 0));
      };
      self.toString = () =>
        pairs.map((pair) => encodeQuery(pair[0]) + '=' + encodeQuery(pair[1])).join('&');
      self.forEach = (callback, thisArg) => {
        for (const pair of pairs.slice()) {
          callback.call(thisArg, pair[1], pair[0], self);
        }
      };
      self.keys = () => makeIterator(pairs.map((pair) => pair[0]));
      self.values = () => makeIterator(pairs.map((pair) => pair[1]));
      self.entries = () => makeIterator(pairs.map((pair) => pair.slice()));
      if (symbolIterator) {
        self[symbolIterator] = () => makeIterator(pairs.map((pair) => pair.slice()));
      }
      return self;
    }
    const normalizeUrlPath = (rawPath) => {
      if (!rawPath) return '';
      const absolute = rawPath.startsWith('/');
      const out = [];
      for (const segment of rawPath.split('/')) {
        if (segment === '.') continue;
        if (segment === '..') {
          if (out.length > 0 && out[out.length - 1] !== '..') out.pop();
          else if (!absolute) out.push('..');
          continue;
        }
        out.push(segment);
      }
      let result = out.join('/');
      if (absolute && !result.startsWith('/')) result = '/' + result;
      return result;
    };
    const parseUrlParts = (raw) => {
      const match =
        /^([a-zA-Z][a-zA-Z0-9+.-]*):(?:\/\/([^\/?#]*))?([^?#]*)(?:\?([^#]*))?(?:#([\s\S]*))?$/.exec(
          raw
        );
      if (!match) throw new TypeError('无效 URL：' + raw);
      const protocol = match[1].toLowerCase() + ':';
      const authorityPresent = match[2] !== undefined;
      const authority = authorityPresent ? match[2] : '';
      const path = match[3] || '';
      const query = match[4];
      const hashFragment = match[5];
      let username = '';
      let password = '';
      let hostname = '';
      let port = '';
      if (authorityPresent && authority !== '') {
        let hostPart = authority;
        const at = authority.lastIndexOf('@');
        if (at >= 0) {
          const userinfo = authority.slice(0, at);
          hostPart = authority.slice(at + 1);
          const colon = userinfo.indexOf(':');
          if (colon >= 0) {
            username = userinfo.slice(0, colon);
            password = userinfo.slice(colon + 1);
          } else {
            username = userinfo;
          }
        }
        if (hostPart.startsWith('[')) {
          const close = hostPart.indexOf(']');
          if (close >= 0) {
            hostname = hostPart.slice(0, close + 1);
            const rest = hostPart.slice(close + 1);
            if (rest.startsWith(':')) port = rest.slice(1);
          } else {
            hostname = hostPart;
          }
        } else {
          const colon = hostPart.lastIndexOf(':');
          if (colon >= 0) {
            hostname = hostPart.slice(0, colon);
            port = hostPart.slice(colon + 1);
          } else {
            hostname = hostPart;
          }
        }
      }
      return {
        protocol: protocol,
        authorityPresent: authorityPresent,
        username: username,
        password: password,
        hostname: hostname.toLowerCase(),
        port: port,
        pathname: normalizeUrlPath(path),
        search: query === undefined ? '' : '?' + query,
        hash: hashFragment === undefined ? '' : '#' + hashFragment,
      };
    };
    const buildAuthority = (parts) => {
      let auth = '';
      if (parts.username || parts.password) {
        auth += parts.username;
        if (parts.password) auth += ':' + parts.password;
        auth += '@';
      }
      auth += parts.hostname;
      if (parts.port) auth += ':' + parts.port;
      return auth;
    };
    const parseUrl = (input, base) => {
      const raw = String(input === undefined || input === null ? '' : input).trim();
      if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(raw)) return parseUrlParts(raw);
      if (base === undefined || base === null) {
        throw new TypeError('无效 URL：' + raw);
      }
      const baseParts = parseUrlParts(String(base));
      if (raw === '') {
        return {
          protocol: baseParts.protocol,
          authorityPresent: baseParts.authorityPresent,
          username: baseParts.username,
          password: baseParts.password,
          hostname: baseParts.hostname,
          port: baseParts.port,
          pathname: baseParts.pathname,
          search: baseParts.search,
          hash: '',
        };
      }
      if (raw.startsWith('//')) return parseUrlParts(baseParts.protocol + raw);
      if (raw.startsWith('/')) {
        return parseUrlParts(
          baseParts.protocol + '//' + buildAuthority(baseParts) + raw
        );
      }
      if (raw.startsWith('?')) {
        return parseUrlParts(
          baseParts.protocol +
            '//' +
            buildAuthority(baseParts) +
            baseParts.pathname +
            raw
        );
      }
      if (raw.startsWith('#')) {
        return parseUrlParts(
          baseParts.protocol +
            '//' +
            buildAuthority(baseParts) +
            baseParts.pathname +
            baseParts.search +
            raw
        );
      }
      const basePath = baseParts.pathname || '/';
      const dir = basePath.slice(0, basePath.lastIndexOf('/') + 1);
      return parseUrlParts(
        baseParts.protocol + '//' + buildAuthority(baseParts) + dir + raw
      );
    };
    const serializeUrl = (parts, search, hash) => {
      const prefix = parts.authorityPresent
        ? parts.protocol + '//' + buildAuthority(parts)
        : parts.protocol;
      return prefix + parts.pathname + search + hash;
    };
    function URL(input, base) {
      if (!(this instanceof URL)) return new URL(input, base);
      const self = this;
      let parts = parseUrl(input, base);
      let params = new URLSearchParams(parts.search);
      const getSearch = () => {
        const query = params.toString();
        return query ? '?' + query : '';
      };
      const setParts = (next) => {
        parts.protocol = next.protocol;
        parts.authorityPresent = next.authorityPresent;
        parts.username = next.username;
        parts.password = next.password;
        parts.hostname = next.hostname;
        parts.port = next.port;
        parts.pathname = next.pathname;
        parts.hash = next.hash;
        params = new URLSearchParams(next.search);
      };
      Object.defineProperty(self, '__isURL', { value: true, enumerable: false });
      Object.defineProperties(self, {
        protocol: {
          get: () => parts.protocol,
          set: (value) => {
            let next = String(value);
            if (next && !next.endsWith(':')) next += ':';
            parts.protocol = next.toLowerCase();
          },
          enumerable: true,
        },
        username: {
          get: () => parts.username,
          set: (value) => {
            parts.username = String(value);
          },
          enumerable: true,
        },
        password: {
          get: () => parts.password,
          set: (value) => {
            parts.password = String(value);
          },
          enumerable: true,
        },
        hostname: {
          get: () => parts.hostname,
          set: (value) => {
            parts.hostname = String(value).toLowerCase();
          },
          enumerable: true,
        },
        port: {
          get: () => parts.port,
          set: (value) => {
            parts.port = String(value === undefined || value === null ? '' : value);
          },
          enumerable: true,
        },
        host: {
          get: () => parts.hostname + (parts.port ? ':' + parts.port : ''),
          set: (value) => {
            const text = String(value);
            const colon = text.lastIndexOf(':');
            if (colon > 0 && !text.endsWith(']')) {
              parts.hostname = text.slice(0, colon).toLowerCase();
              parts.port = text.slice(colon + 1);
            } else {
              parts.hostname = text.toLowerCase();
              parts.port = '';
            }
          },
          enumerable: true,
        },
        origin: {
          get: () =>
            parts.authorityPresent ? parts.protocol + '//' + (parts.hostname + (parts.port ? ':' + parts.port : '')) : 'null',
          enumerable: true,
        },
        pathname: {
          get: () => parts.pathname,
          set: (value) => {
            let next = normalizeUrlPath(String(value));
            if (parts.authorityPresent && next !== '' && !next.startsWith('/')) {
              next = '/' + next;
            }
            parts.pathname = next;
          },
          enumerable: true,
        },
        search: {
          get: getSearch,
          set: (value) => {
            let text = String(value === undefined || value === null ? '' : value);
            if (text.startsWith('?')) text = text.slice(1);
            params = new URLSearchParams(text);
          },
          enumerable: true,
        },
        searchParams: {
          get: () => params,
          enumerable: true,
        },
        hash: {
          get: () => parts.hash,
          set: (value) => {
            const text = String(value === undefined || value === null ? '' : value);
            if (text === '' || text === '#') parts.hash = '';
            else parts.hash = text.startsWith('#') ? text : '#' + text;
          },
          enumerable: true,
        },
        href: {
          get: () => serializeUrl(parts, getSearch(), parts.hash),
          set: (value) => {
            setParts(parseUrlParts(String(value)));
          },
          enumerable: true,
        },
      });
      self.toString = () => serializeUrl(parts, getSearch(), parts.hash);
      self.toJSON = () => serializeUrl(parts, getSearch(), parts.hash);
      return self;
    }
    URL.canParse = (input, base) => {
      try {
        new URL(input, base);
        return true;
      } catch (e) {
        return false;
      }
    };
    URLSearchParams.prototype.toString = function () {
      // Instance methods are own properties; keep a prototype hook for `instanceof`
      // style checks and manual `URLSearchParams.prototype` use.
      return '';
    };
    const parseLegacy = (input, parseQueryString) => {
      const raw = String(input === null || input === undefined ? '' : input);
      if (/^[a-zA-Z][a-zA-Z0-9+.-]*:/.test(raw)) {
        const parsed = new URL(raw);
        const search = parsed.search;
        const queryText = search.startsWith('?') ? search.slice(1) : '';
        return {
          protocol: parsed.protocol,
          slashes: parsed.protocol === 'http:' || parsed.protocol === 'https:' || parsed.protocol === 'ws:' || parsed.protocol === 'wss:' || parsed.protocol === 'ftp:',
          auth: parsed.username ? (parsed.password ? parsed.username + ':' + parsed.password : parsed.username) : null,
          host: parsed.host || null,
          port: parsed.port || null,
          hostname: parsed.hostname || null,
          hash: parsed.hash || null,
          search: search || null,
          query: parseQueryString ? querystringModule.parse(queryText) : queryText || null,
          pathname: parsed.pathname || null,
          path: (parsed.pathname || '') + search || null,
          href: parsed.href,
        };
      }
      const match = /^([^?#]*)(?:\?([^#]*))?(?:#(.*))?$/.exec(raw);
      const pathname = match[1] || null;
      const search = match[2] !== undefined ? '?' + match[2] : null;
      const hash = match[3] !== undefined ? '#' + match[3] : null;
      const queryText = match[2] !== undefined ? match[2] : '';
      return {
        protocol: null,
        slashes: null,
        auth: null,
        host: null,
        port: null,
        hostname: null,
        hash: hash,
        search: search,
        query: parseQueryString ? querystringModule.parse(queryText) : queryText || null,
        pathname: pathname,
        path: raw.split('#')[0] || null,
        href: raw,
      };
    };
    const formatLegacy = (obj) => {
      let protocol = obj.protocol ? String(obj.protocol) : '';
      if (protocol && !protocol.endsWith(':')) protocol += ':';
      const hierarchical =
        protocol === 'http:' ||
        protocol === 'https:' ||
        protocol === 'ws:' ||
        protocol === 'wss:' ||
        protocol === 'ftp:';
      const slashes = obj.slashes !== undefined ? !!obj.slashes : hierarchical;
      const auth = obj.auth ? String(obj.auth) + '@' : '';
      const host =
        obj.host !== undefined && obj.host !== null
          ? String(obj.host)
          : obj.hostname
            ? String(obj.hostname) + (obj.port ? ':' + String(obj.port) : '')
            : '';
      const pathname = obj.pathname ? String(obj.pathname) : '';
      let search = obj.search !== undefined && obj.search !== null ? String(obj.search) : '';
      if (!search && obj.query !== undefined && obj.query !== null) {
        const query =
          typeof obj.query === 'string'
            ? obj.query
            : querystringModule.stringify(obj.query);
        if (query) search = '?' + query;
      }
      if (search && !search.startsWith('?')) search = '?' + search;
      let hash = obj.hash ? String(obj.hash) : '';
      if (hash && !hash.startsWith('#')) hash = '#' + hash;
      return (
        protocol +
        (slashes && (host || auth) ? '//' : '') +
        auth +
        host +
        pathname +
        search +
        hash
      );
    };
    const urlModule = {
      URL: URL,
      URLSearchParams: URLSearchParams,
      parse: parseLegacy,
      format: formatLegacy,
      resolve: (from, to) => new URL(to, from).href,
      pathToFileURL: (filePath) => {
        let text = String(filePath).replace(/\\/g, '/');
        if (!text.startsWith('/')) text = '/' + text;
        const encoded = text
          .split('/')
          .map((segment) => encodeURIComponent(segment))
          .join('/');
        return new URL('file://' + encoded);
      },
      fileURLToPath: (input) => {
        const parsed = input instanceof URL ? input : new URL(String(input));
        if (parsed.protocol !== 'file:') {
          throw new Error('fileURLToPath 仅支持 file: URL');
        }
        return parsed.pathname
          .split('/')
          .map((segment) => {
            try {
              return decodeURIComponent(segment);
            } catch (e) {
              return segment;
            }
          })
          .join('/');
      },
    };
    globalThis.URL = URL;
    globalThis.URLSearchParams = URLSearchParams;
    return urlModule;
  })();

  // ---- Web/Node global helpers (TextEncoder / TextDecoder / timers) ----
  const textEncodingModule = (() => {
    const normalizeEncoding = (encoding) => {
      const raw = String(encoding === undefined || encoding === null ? 'utf-8' : encoding)
        .trim()
        .toLowerCase()
        .replace(/_/g, '-');
      if (raw === '' || raw === 'utf8' || raw === 'utf-8' || raw === 'unicode-1-1-utf-8') {
        return 'utf-8';
      }
      if (
        raw === 'utf-16le' ||
        raw === 'utf16le' ||
        raw === 'utf-16' ||
        raw === 'ucs2' ||
        raw === 'ucs-2'
      ) {
        return 'utf-16le';
      }
      if (raw === 'latin1' || raw === 'iso-8859-1' || raw === 'windows-1252') {
        return 'windows-1252';
      }
      throw new Error('TextDecoder 不支持的编码：' + encoding);
    };
    const inputBytes = (input) => {
      if (input === undefined || input === null) return [];
      if (Array.isArray(input)) return input.map((b) => Number(b) & 0xff);
      if (typeof input === 'string') return utf8Bytes(input);
      if (input && typeof input === 'object') {
        if (input._bytes && input.__isBuffer) return input._bytes.slice();
        if (typeof ArrayBuffer !== 'undefined') {
          if (input instanceof ArrayBuffer) return Array.from(new Uint8Array(input));
          if (typeof ArrayBuffer.isView === 'function' && ArrayBuffer.isView(input)) {
            return Array.from(new Uint8Array(input.buffer, input.byteOffset, input.byteLength));
          }
        }
        if (typeof input.length === 'number') {
          const out = [];
          for (let i = 0; i < input.length; i++) out.push(Number(input[i]) & 0xff);
          return out;
        }
      }
      throw new Error('TextDecoder.decode 需要 Uint8Array / ArrayBuffer');
    };
    function TextEncoder() {
      if (!(this instanceof TextEncoder)) return new TextEncoder();
      this.encoding = 'utf-8';
      this.encode = (input) => {
        const bytes = input === undefined ? [] : utf8Bytes(String(input));
        return typeof Uint8Array !== 'undefined' ? new Uint8Array(bytes) : bytes;
      };
    }
    function TextDecoder(encoding, options) {
      if (!(this instanceof TextDecoder)) return new TextDecoder(encoding, options);
      const opts = options || {};
      this.encoding = normalizeEncoding(encoding);
      this.fatal = !!opts.fatal;
      this.ignoreBOM = !!opts.ignoreBOM;
      this.decode = (input) => {
        let bytes = inputBytes(input);
        if (!this.ignoreBOM) {
          if (
            this.encoding === 'utf-8' &&
            bytes.length >= 3 &&
            bytes[0] === 0xef &&
            bytes[1] === 0xbb &&
            bytes[2] === 0xbf
          ) {
            bytes = bytes.slice(3);
          } else if (
            this.encoding === 'utf-16le' &&
            bytes.length >= 2 &&
            bytes[0] === 0xff &&
            bytes[1] === 0xfe
          ) {
            bytes = bytes.slice(2);
          }
        }
        if (this.encoding === 'utf-16le') {
          let out = '';
          for (let i = 0; i + 1 < bytes.length; i += 2) {
            out += String.fromCharCode((bytes[i] | (bytes[i + 1] << 8)) & 0xffff);
          }
          return out;
        }
        if (this.encoding === 'windows-1252') {
          const extra = {
            0x80: '\u20ac', 0x82: '\u201a', 0x83: '\u0192', 0x84: '\u201e', 0x85: '\u2026',
            0x86: '\u2020', 0x87: '\u2021', 0x88: '\u02c6', 0x89: '\u2030', 0x8a: '\u0160',
            0x8b: '\u2039', 0x8c: '\u0152', 0x8e: '\u017d', 0x91: '\u2018', 0x92: '\u2019',
            0x93: '\u201c', 0x94: '\u201d', 0x95: '\u2022', 0x96: '\u2013', 0x97: '\u2014',
            0x98: '\u02dc', 0x99: '\u2122', 0x9a: '\u0161', 0x9b: '\u203a', 0x9c: '\u0153',
            0x9e: '\u017e', 0x9f: '\u0178',
          };
          let out = '';
          for (const byte of bytes) out += extra[byte] || String.fromCharCode(byte);
          return out;
        }
        return binaryToUtf8(bytesToBinaryStr(bytes));
      };
    }
    globalThis.TextEncoder = TextEncoder;
    globalThis.TextDecoder = TextDecoder;
    return { TextEncoder, TextDecoder };
  })();
  globalThis.global = globalThis;
  globalThis.setImmediate = (fn, ...args) => globalThis.setTimeout(fn, 0, ...args);
  globalThis.clearImmediate = (id) => globalThis.clearTimeout(id);
  globalThis.queueMicrotask = (fn) => {
    Promise.resolve().then(fn);
  };

  // ---- Node util / events compatibility subsets ----
  const nodeUtilModule = (() => {
    const inspect = (value, options) => {
      const opts = options || {};
      const depthLimit = typeof opts.depth === 'number' ? opts.depth : 2;
      const seen = [];
      const quote = (text) =>
        "'" +
        String(text)
          .replace(/\\/g, '\\\\')
          .replace(/'/g, "\\'")
          .replace(/\n/g, '\\n')
          .replace(/\r/g, '\\r')
          .replace(/\t/g, '\\t') +
        "'";
      const walk = (item, depth) => {
        if (item === null) return 'null';
        if (item === undefined) return 'undefined';
        const type = typeof item;
        if (type === 'string') return quote(item);
        if (type === 'number' || type === 'boolean' || type === 'bigint') return String(item);
        if (type === 'function') return '[Function ' + (item.name || 'anonymous') + ']';
        if (type === 'symbol') return String(item);
        if (item && item.__isBuffer) return '<Buffer ' + item.toString('hex') + '>';
        if (item instanceof Date) return item.toISOString();
        if (item instanceof RegExp) return String(item);
        if (seen.includes(item)) return '[Circular]';
        if (depth > depthLimit) return Array.isArray(item) ? '[Array]' : '[Object]';
        seen.push(item);
        let out;
        if (Array.isArray(item)) {
          const parts = [];
          for (let i = 0; i < item.length; i++) {
            if (i in item) parts.push(walk(item[i], depth + 1));
            else parts.push('<1 empty item>');
          }
          out = parts.length ? '[ ' + parts.join(', ') + ' ]' : '[]';
        } else {
          const keys = Object.keys(item);
          const parts = keys.map(
            (key) =>
              (/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(key) ? key : quote(key)) +
              ': ' +
              walk(item[key], depth + 1)
          );
          out = parts.length ? '{ ' + parts.join(', ') + ' }' : '{}';
        }
        seen.pop();
        return out;
      };
      return walk(value, 0);
    };
    const format = (first, ...args) => {
      if (typeof first !== 'string') {
        return [first, ...args]
          .map((value) => (typeof value === 'string' ? value : inspect(value)))
          .join(' ');
      }
      let out = '';
      let argIndex = 0;
      for (let i = 0; i < first.length; i++) {
        const ch = first[i];
        if (ch !== '%' || i + 1 >= first.length) {
          out += ch;
          continue;
        }
        const spec = first[i + 1];
        if (spec === '%') {
          out += '%';
          i += 1;
          continue;
        }
        if (argIndex >= args.length) {
          out += ch;
          continue;
        }
        if (spec === 's') {
          const value = args[argIndex++];
          out += typeof value === 'string' ? value : typeof value === 'object' && value !== null ? inspect(value) : String(value);
          i += 1;
        } else if (spec === 'd' || spec === 'i' || spec === 'f') {
          const value = args[argIndex++];
          if (typeof value === 'bigint') out += String(value);
          else {
            const number = Number(value);
            out += Number.isNaN(number) ? 'NaN' : spec === 'i' ? String(Math.trunc(number)) : String(number);
          }
          i += 1;
        } else if (spec === 'j') {
          const value = args[argIndex++];
          try {
            out += JSON.stringify(value);
          } catch (e) {
            out += '[Circular]';
          }
          i += 1;
        } else if (spec === 'o' || spec === 'O') {
          out += inspect(args[argIndex++]);
          i += 1;
        } else if (spec === 'c') {
          argIndex++;
          i += 1;
        } else {
          out += ch;
        }
      }
      while (argIndex < args.length) {
        const value = args[argIndex++];
        out += ' ' + (typeof value === 'string' ? value : inspect(value));
      }
      return out;
    };
    const promisify = (fn) => {
      if (typeof fn !== 'function') throw new TypeError('util.promisify 需要函数');
      const wrapped = function (...args) {
        const receiver = this;
        return new Promise((resolve, reject) => {
          let settled = false;
          const callback = (error, value) => {
            if (settled) return;
            settled = true;
            if (error) reject(error);
            else resolve(value);
          };
          try {
            fn.call(receiver, ...args, callback);
          } catch (error) {
            reject(error);
          }
        });
      };
      wrapped.promisified = true;
      return wrapped;
    };
    const deprecate = (fn, message) => {
      if (typeof fn !== 'function') throw new TypeError('util.deprecate 需要函数');
      let warned = false;
      return function (...args) {
        if (!warned) {
          warned = true;
          if (globalThis.console && typeof globalThis.console.warn === 'function') {
            globalThis.console.warn(String(message));
          }
        }
        return fn.apply(this, args);
      };
    };
    const inherits = (constructor, superConstructor) => {
      if (typeof constructor !== 'function' || typeof superConstructor !== 'function') {
        throw new TypeError('util.inherits 需要构造函数');
      }
      constructor.super_ = superConstructor;
      constructor.prototype = Object.create(superConstructor.prototype, {
        constructor: { value: constructor, enumerable: false, writable: true, configurable: true },
      });
    };
    return {
      format,
      formatWithOptions: (_options, ...args) => format(...args),
      inspect,
      isDeepStrictEqual: (left, right) => deepEqual(left, right),
      promisify,
      deprecate,
      inherits,
    };
  })();

  const nodeEventsModule = (() => {
    function EventEmitter() {
      if (!(this instanceof EventEmitter)) return new EventEmitter();
      Object.defineProperty(this, '_events', {
        value: Object.create(null),
        enumerable: false,
        writable: true,
      });
      Object.defineProperty(this, '_maxListeners', {
        value: 10,
        enumerable: false,
        writable: true,
      });
    }
    EventEmitter.prototype.on = function (name, listener) {
      if (typeof listener !== 'function') throw new TypeError('事件监听器必须是函数');
      const key = String(name);
      if (!this._events[key]) this._events[key] = [];
      this._events[key].push({ fn: listener, listener: listener, once: false });
      return this;
    };
    EventEmitter.prototype.addListener = EventEmitter.prototype.on;
    EventEmitter.prototype.prependListener = function (name, listener) {
      if (typeof listener !== 'function') throw new TypeError('事件监听器必须是函数');
      const key = String(name);
      if (!this._events[key]) this._events[key] = [];
      this._events[key].unshift({ fn: listener, listener: listener, once: false });
      return this;
    };
    EventEmitter.prototype.once = function (name, listener) {
      if (typeof listener !== 'function') throw new TypeError('事件监听器必须是函数');
      const key = String(name);
      const emitter = this;
      let called = false;
      const wrapped = function (...args) {
        if (called) return undefined;
        called = true;
        emitter.removeListener(key, wrapped);
        return listener.apply(this, args);
      };
      if (!this._events[key]) this._events[key] = [];
      this._events[key].push({ fn: wrapped, listener: listener, once: true });
      return this;
    };
    EventEmitter.prototype.prependOnceListener = function (name, listener) {
      if (typeof listener !== 'function') throw new TypeError('事件监听器必须是函数');
      const key = String(name);
      const emitter = this;
      let called = false;
      const wrapped = function (...args) {
        if (called) return undefined;
        called = true;
        emitter.removeListener(key, wrapped);
        return listener.apply(this, args);
      };
      if (!this._events[key]) this._events[key] = [];
      this._events[key].unshift({ fn: wrapped, listener: listener, once: true });
      return this;
    };
    EventEmitter.prototype.removeListener = function (name, listener) {
      const key = String(name);
      const entries = this._events[key];
      if (!entries) return this;
      for (let i = entries.length - 1; i >= 0; i--) {
        if (entries[i].fn === listener || entries[i].listener === listener) {
          entries.splice(i, 1);
          break;
        }
      }
      if (entries.length === 0) delete this._events[key];
      return this;
    };
    EventEmitter.prototype.off = EventEmitter.prototype.removeListener;
    EventEmitter.prototype.removeAllListeners = function (name) {
      if (name === undefined) {
        this._events = Object.create(null);
      } else {
        delete this._events[String(name)];
      }
      return this;
    };
    EventEmitter.prototype.emit = function (name, ...args) {
      const key = String(name);
      const entries = this._events[key];
      if (!entries || entries.length === 0) {
        if (key === 'error') {
          const error = args[0] instanceof Error ? args[0] : new Error(String(args[0]));
          throw error;
        }
        return false;
      }
      for (const entry of entries.slice()) {
        if (entry.once) {
          const live = this._events[key];
          if (live) {
            const index = live.indexOf(entry);
            if (index >= 0) live.splice(index, 1);
            if (live.length === 0) delete this._events[key];
          }
        }
        entry.fn.apply(this, args);
      }
      return true;
    };
    EventEmitter.prototype.listeners = function (name) {
      const entries = this._events[String(name)] || [];
      return entries.map((entry) => entry.listener);
    };
    EventEmitter.prototype.rawListeners = function (name) {
      const entries = this._events[String(name)] || [];
      return entries.map((entry) => entry.fn);
    };
    EventEmitter.prototype.listenerCount = function (name) {
      const entries = this._events[String(name)];
      return entries ? entries.length : 0;
    };
    EventEmitter.prototype.eventNames = function () {
      return Object.keys(this._events).filter(
        (key) => this._events[key] && this._events[key].length > 0
      );
    };
    EventEmitter.prototype.setMaxListeners = function (count) {
      const value = Number(count);
      if (!isFinite(value) || value < 0) throw new RangeError('maxListeners 必须为非负数');
      this._maxListeners = value;
      return this;
    };
    EventEmitter.prototype.getMaxListeners = function () {
      return this._maxListeners;
    };
    const once = (emitter, name) =>
      new Promise((resolve, reject) => {
        if (!emitter || typeof emitter.once !== 'function') {
          reject(new TypeError('events.once 需要 EventEmitter'));
          return;
        }
        const eventName = String(name);
        const onEvent = (...args) => {
          emitter.removeListener('error', onError);
          resolve(args);
        };
        const onError = (error) => {
          emitter.removeListener(eventName, onEvent);
          reject(error);
        };
        emitter.once(eventName, onEvent);
        if (eventName !== 'error' && typeof emitter.once === 'function') {
          emitter.once('error', onError);
        }
      });
    EventEmitter.EventEmitter = EventEmitter;
    EventEmitter.once = once;
    return EventEmitter;
  })();

  // ---- Node stream compatibility subset ----
  const nodeStreamModule = (() => {
    const EventEmitter = nodeEventsModule;
    const Buffer = nodeBufferModule.Buffer;
    const canConstruct = (self) =>
      self !== undefined && self !== null && self !== globalThis;
    function Stream() {
      if (!canConstruct(this)) return new Stream();
      EventEmitter.call(this);
    }
    Stream.prototype = Object.create(EventEmitter.prototype);
    Stream.prototype.constructor = Stream;
    Stream.prototype.pipe = function (dest) {
      if (!dest || typeof dest.write !== 'function') {
        throw new TypeError('pipe 目标必须是可写流');
      }
      const onData = (chunk) => {
        dest.write(chunk);
      };
      const onEnd = () => {
        if (typeof dest.end === 'function') dest.end();
      };
      const onError = (error) => {
        if (typeof dest.destroy === 'function') dest.destroy(error);
        else if (typeof dest.emit === 'function') dest.emit('error', error);
      };
      this.on('data', onData);
      this.on('end', onEnd);
      this.on('error', onError);
      if (typeof dest.emit === 'function') dest.emit('pipe', this);
      return dest;
    };
    Stream.prototype.destroy = function (error) {
      if (this._destroyed) return this;
      this._destroyed = true;
      if (this._readableState) this._readableState.destroyed = true;
      if (this._writableState) this._writableState.destroyed = true;
      this.destroyed = true;
      const finish = (err) => {
        if (err) queueMicrotask(() => this.emit('error', err));
        queueMicrotask(() => this.emit('close'));
      };
      if (typeof this._destroy === 'function') {
        try {
          this._destroy(error || null, finish);
          return this;
        } catch (err) {
          finish(err);
          return this;
        }
      }
      finish(error || null);
      return this;
    };

    function Readable(options) {
      if (!canConstruct(this)) return new Readable(options);
      EventEmitter.call(this);
      options = options || {};
      this._readableState = {
        buffer: [],
        flowing: null,
        ended: false,
        endEmitted: false,
        destroyed: false,
        encoding: null,
        objectMode: !!options.objectMode,
      };
      this.readable = true;
      this.readableEnded = false;
      this.destroyed = false;
      this._read = typeof options.read === 'function' ? options.read : null;
      this._destroy = typeof options.destroy === 'function' ? options.destroy : null;
    }
    Readable.prototype = Object.create(Stream.prototype);
    Readable.prototype.constructor = Readable;
    Readable.prototype._flushReadable = function () {
      const state = this._readableState;
      if (!state || !state.flowing || state.destroyed) return;
      while (state.buffer.length > 0) {
        let chunk = state.buffer.shift();
        if (state.encoding && chunk && chunk.__isBuffer) {
          chunk = chunk.toString(state.encoding);
        }
        this.emit('data', chunk);
      }
      if (state.ended && !state.endEmitted) {
        state.endEmitted = true;
        this.readableEnded = true;
        this.emit('end');
        queueMicrotask(() => this.emit('close'));
      }
    };
    Readable.prototype.on = function (event, listener) {
      const result = EventEmitter.prototype.on.call(this, event, listener);
      if (event === 'data') {
        this._readableState.flowing = true;
        queueMicrotask(() => this._flushReadable());
      } else if (
        event === 'end' &&
        this._readableState.ended &&
        this._readableState.buffer.length === 0
      ) {
        queueMicrotask(() => this._flushReadable());
      }
      return result;
    };
    Readable.prototype.addListener = Readable.prototype.on;
    Readable.prototype.once = function (event, listener) {
      const result = EventEmitter.prototype.once.call(this, event, listener);
      if (event === 'data') {
        this._readableState.flowing = true;
        queueMicrotask(() => this._flushReadable());
      } else if (
        event === 'end' &&
        this._readableState.ended &&
        this._readableState.buffer.length === 0
      ) {
        queueMicrotask(() => this._flushReadable());
      }
      return result;
    };
    Readable.prototype.push = function (chunk, encoding) {
      const state = this._readableState;
      if (!state || state.destroyed) return false;
      if (chunk === null) {
        state.ended = true;
        if (state.flowing) this._flushReadable();
        return false;
      }
      if (chunk === undefined) return true;
      if (typeof chunk === 'string' && !state.objectMode) {
        chunk = Buffer.from(chunk, encoding || 'utf8');
      }
      state.buffer.push(chunk);
      if (state.flowing) this._flushReadable();
      else this.emit('readable');
      return true;
    };
    Readable.prototype.read = function () {
      const state = this._readableState;
      if (!state) return null;
      if (state.buffer.length > 0) {
        let chunk = state.buffer.shift();
        if (state.encoding && chunk && chunk.__isBuffer) {
          chunk = chunk.toString(state.encoding);
        }
        return chunk;
      }
      if (state.ended) return null;
      if (typeof this._read === 'function') this._read();
      return state.buffer.length > 0 ? state.buffer.shift() : null;
    };
    Readable.prototype.resume = function () {
      this._readableState.flowing = true;
      this._flushReadable();
      return this;
    };
    Readable.prototype.pause = function () {
      this._readableState.flowing = false;
      return this;
    };
    Readable.prototype.isPaused = function () {
      return this._readableState.flowing === false;
    };
    Readable.prototype.setEncoding = function (encoding) {
      this._readableState.encoding = String(encoding);
      return this;
    };
    Readable.from = function (source, options) {
      const readable = new Readable(
        Object.assign({ objectMode: true }, options || {})
      );
      if (typeof source === 'string') {
        readable.push(source);
        readable.push(null);
        return readable;
      }
      if (source && typeof source[Symbol.iterator] === 'function') {
        for (const item of source) readable.push(item);
        readable.push(null);
        return readable;
      }
      readable.push(null);
      return readable;
    };

    function Writable(options) {
      if (!canConstruct(this)) return new Writable(options);
      EventEmitter.call(this);
      options = options || {};
      this._writableState = {
        ended: false,
        finished: false,
        destroyed: false,
      };
      this.writable = true;
      this.writableEnded = false;
      this.writableFinished = false;
      this.destroyed = false;
      this._write =
        typeof options.write === 'function'
          ? options.write
          : function (_chunk, _encoding, callback) {
              callback();
            };
      this._final = typeof options.final === 'function' ? options.final : null;
      this._destroy = typeof options.destroy === 'function' ? options.destroy : null;
      this._defaultEncoding = 'utf8';
    }
    Writable.prototype = Object.create(Stream.prototype);
    Writable.prototype.constructor = Writable;
    Writable.prototype.write = function (chunk, encoding, callback) {
      let enc = encoding;
      let cb = callback;
      if (typeof enc === 'function') {
        cb = enc;
        enc = undefined;
      }
      const state = this._writableState;
      if (!state || state.ended || state.destroyed) {
        const error = new Error('write after end');
        if (typeof cb === 'function') cb(error);
        this.emit('error', error);
        return false;
      }
      let settled = false;
      const done = (error) => {
        if (settled) return;
        settled = true;
        if (typeof cb === 'function') cb(error || undefined);
        if (error) this.emit('error', error);
      };
      try {
        this._write(chunk, enc || this._defaultEncoding, done);
      } catch (error) {
        done(error);
      }
      return true;
    };
    Writable.prototype.end = function (chunk, encoding, callback) {
      let data = chunk;
      let enc = encoding;
      let cb = callback;
      if (typeof data === 'function') {
        cb = data;
        data = undefined;
        enc = undefined;
      } else if (typeof enc === 'function') {
        cb = enc;
        enc = undefined;
      }
      const state = this._writableState;
      if (!state || state.ended) {
        if (typeof cb === 'function') queueMicrotask(cb);
        return this;
      }
      if (data !== undefined && data !== null) this.write(data, enc);
      state.ended = true;
      this.writableEnded = true;
      const finish = (error) => {
        if (state.finished) return;
        state.finished = true;
        this.writableFinished = true;
        if (error) {
          if (typeof cb === 'function') cb(error);
          this.emit('error', error);
          return;
        }
        if (typeof cb === 'function') cb();
        this.emit('finish');
        if (this._readableState) this.push(null);
        queueMicrotask(() => this.emit('close'));
      };
      if (typeof this._final === 'function') {
        try {
          this._final(finish);
        } catch (error) {
          finish(error);
        }
      } else {
        finish();
      }
      return this;
    };
    Writable.prototype.cork = function () { return this; };
    Writable.prototype.uncork = function () { return this; };
    Writable.prototype.setDefaultEncoding = function (encoding) {
      this._defaultEncoding = String(encoding || 'utf8');
      return this;
    };

    const copyPrototype = (target, source) => {
      for (const key of Object.getOwnPropertyNames(source)) {
        if (key !== 'constructor') target[key] = source[key];
      }
    };
    function Duplex(options) {
      if (!canConstruct(this)) return new Duplex(options);
      Readable.call(this, options);
      Writable.call(this, options);
    }
    Duplex.prototype = Object.create(Stream.prototype);
    copyPrototype(Duplex.prototype, Readable.prototype);
    copyPrototype(Duplex.prototype, Writable.prototype);
    Duplex.prototype.constructor = Duplex;

    function Transform(options) {
      if (!canConstruct(this)) return new Transform(options);
      options = options || {};
      Duplex.call(this, options);
      const transformFn =
        typeof options.transform === 'function'
          ? options.transform
          : function (chunk, _encoding, callback) {
              callback(null, chunk);
            };
      const flushFn = typeof options.flush === 'function' ? options.flush : null;
      this._write = function (chunk, encoding, callback) {
        const self = this;
        let called = false;
        const done = (error, data) => {
          if (called) return;
          called = true;
          if (error) {
            callback(error);
            return;
          }
          if (data !== undefined && data !== null) self.push(data);
          callback();
        };
        try {
          transformFn.call(self, chunk, encoding, done);
        } catch (error) {
          done(error);
        }
      };
      this._final = function (callback) {
        const self = this;
        if (typeof flushFn === 'function') {
          try {
            flushFn.call(self, (error, data) => {
              if (error) {
                callback(error);
                return;
              }
              if (data !== undefined && data !== null) self.push(data);
              self.push(null);
              callback();
            });
          } catch (error) {
            callback(error);
          }
        } else {
          self.push(null);
          callback();
        }
      };
    }
    Transform.prototype = Object.create(Duplex.prototype);
    Transform.prototype.constructor = Transform;

    function PassThrough(options) {
      if (!canConstruct(this)) return new PassThrough(options);
      const opts = Object.assign({}, options || {});
      opts.transform = function (chunk, _encoding, callback) {
        callback(null, chunk);
      };
      Transform.call(this, opts);
    }
    PassThrough.prototype = Object.create(Transform.prototype);
    PassThrough.prototype.constructor = PassThrough;

    function pipeline(...args) {
      let callback = args.pop();
      if (typeof callback !== 'function') callback = () => {};
      const streams = args;
      if (streams.length < 2) {
        queueMicrotask(() => callback(new TypeError('pipeline 至少需要两个流')));
        return;
      }
      let done = false;
      const finish = (error) => {
        if (done) return;
        done = true;
        if (error) {
          for (const stream of streams) {
            try {
              if (stream && typeof stream.destroy === 'function') stream.destroy();
            } catch (e) {}
          }
        }
        callback(error || null);
      };
      for (const stream of streams) {
        if (stream && typeof stream.on === 'function') {
          stream.on('error', finish);
        }
      }
      for (let i = 0; i + 1 < streams.length; i++) {
        streams[i].pipe(streams[i + 1]);
      }
      const last = streams[streams.length - 1];
      if (last && typeof last.on === 'function') {
        const onDone = () => finish();
        last.on('finish', onDone);
        last.on('end', onDone);
      }
    }

    function finished(stream, options, callback) {
      let opts = options;
      let cb = callback;
      if (typeof opts === 'function') {
        cb = opts;
        opts = {};
      }
      if (typeof cb !== 'function') {
        throw new TypeError('finished 需要回调函数');
      }
      if (!stream || typeof stream.on !== 'function') {
        queueMicrotask(() => cb(new TypeError('finished 需要流对象')));
        return () => {};
      }
      let done = false;
      const onEnd = () => {
        if (done) return;
        done = true;
        cb(null);
      };
      const onError = (error) => {
        if (done) return;
        done = true;
        cb(error);
      };
      const onClose = () => {
        if (done) return;
        if (
          stream._readableState
            ? stream._readableState.endEmitted || stream._readableState.ended
            : true
        ) {
          done = true;
          cb(null);
        }
      };
      stream.on('end', onEnd);
      stream.on('finish', onEnd);
      stream.on('error', onError);
      stream.on('close', onClose);
      return () => {
        if (typeof stream.removeListener === 'function') {
          stream.removeListener('end', onEnd);
          stream.removeListener('finish', onEnd);
          stream.removeListener('error', onError);
          stream.removeListener('close', onClose);
        }
      };
    }

    const promises = {
      pipeline(...streams) {
        return new Promise((resolve, reject) => {
          pipeline(...streams, (error) => (error ? reject(error) : resolve()));
        });
      },
      finished(stream, options) {
        return new Promise((resolve, reject) => {
          finished(stream, options || {}, (error) =>
            error ? reject(error) : resolve()
          );
        });
      },
    };
    const api = {
      Stream,
      Readable,
      Writable,
      Duplex,
      Transform,
      PassThrough,
      pipeline,
      finished,
      promises,
    };
    Stream.Readable = Readable;
    Stream.Writable = Writable;
    Stream.Duplex = Duplex;
    Stream.Transform = Transform;
    Stream.PassThrough = PassThrough;
    return api;
  })();

  // ---- Node os / string_decoder compatibility subsets ----
  const nodeOsModule = (() => {
    let info = {};
    try {
      info = JSON.parse(globalThis.__apilogueHostInfo || '{}') || {};
    } catch (e) {
      info = {};
    }
    const platform = String(info.platform || 'unknown');
    return {
      EOL: String(info.eol || '\n'),
      devNull: platform === 'win32' ? '\\\\.\\nul' : '/dev/null',
      platform: () => platform,
      arch: () => String(info.arch || 'unknown'),
      type: () => String(info.type || platform),
      endianness: () => String(info.endianness || 'LE'),
      tmpdir: () => String(info.tmpdir || ''),
      homedir: () => String(info.homedir || ''),
      hostname: () => String(info.hostname || ''),
    };
  })();

  const nodeProcessModule = (() => {
    let info = {};
    try {
      info = JSON.parse(globalThis.__apilogueHostInfo || '{}') || {};
    } catch (e) {
      info = {};
    }
    const startMs = Date.now();
    const env = {};
    const makeWriter = (method) => ({
      isTTY: false,
      write(chunk, encoding, callback) {
        let enc = encoding;
        let cb = callback;
        if (typeof enc === 'function') {
          cb = enc;
          enc = undefined;
        }
        let text;
        if (typeof chunk === 'string') {
          text = chunk;
        } else {
          const bytes =
            chunk && chunk.__isBuffer
              ? chunk
              : globalThis.Buffer.from(chunk || []);
          text = bytes.toString(enc || 'utf8');
        }
        const line = text.endsWith('\n') ? text.slice(0, -1) : text;
        if (line.length > 0) globalThis.console[method](line);
        if (typeof cb === 'function') cb();
        return true;
      },
    });
    const hrtime = (previous) => {
      const elapsedMs = Math.max(0, Date.now() - startMs);
      let seconds = Math.floor(elapsedMs / 1000);
      let nanoseconds = Math.floor((elapsedMs % 1000) * 1e6);
      if (previous) {
        seconds -= Number(previous[0]) || 0;
        nanoseconds -= Number(previous[1]) || 0;
        if (nanoseconds < 0) {
          seconds -= 1;
          nanoseconds += 1e9;
        }
      }
      return [seconds, nanoseconds];
    };
    hrtime.bigint = () => {
      const elapsedMs = Math.max(0, Date.now() - startMs);
      const ns = elapsedMs * 1e6;
      return typeof BigInt === 'function' ? BigInt(ns) : ns;
    };
    const proc = {
      platform: String(info.platform || 'unknown'),
      arch: String(info.arch || 'unknown'),
      pid: Number(info.pid) || 0,
      version: 'v20.0.0',
      versions: { node: '20.0.0', apilogue: 'compat' },
      env,
      argv: ['apilogue'],
      stdout: makeWriter('log'),
      stderr: makeWriter('error'),
      cwd: () => String(info.cwd || ''),
      nextTick(callback, ...args) {
        if (typeof callback !== 'function') {
          throw new TypeError('process.nextTick 需要回调函数');
        }
        globalThis.queueMicrotask(() => callback(...args));
      },
      hrtime,
      uptime: () => Math.max(0, Date.now() - startMs) / 1000,
      exit(code) {
        const value = code === undefined || code === null ? 0 : code;
        const error = new Error('process.exit 已中止脚本（退出码 ' + value + '）');
        error.code = value;
        throw error;
      },
      emitWarning(warning) {
        if (globalThis.console && typeof globalThis.console.warn === 'function') {
          globalThis.console.warn(String(warning));
        }
      },
    };
    globalThis.process = proc;
    return proc;
  })();

  const stringDecoderModule = (() => {
    const Buffer = nodeBufferModule.Buffer;
    const canonicalEncoding = (encoding) => {
      const raw = String(encoding === undefined || encoding === null ? 'utf8' : encoding)
        .trim()
        .toLowerCase()
        .replace(/_/g, '-');
      if (raw === '' || raw === 'utf8' || raw === 'utf-8') return 'utf8';
      if (
        raw === 'utf16le' ||
        raw === 'utf-16le' ||
        raw === 'ucs2' ||
        raw === 'ucs-2'
      ) {
        return 'utf16le';
      }
      if (raw === 'latin1' || raw === 'binary') return 'latin1';
      if (raw === 'ascii') return 'ascii';
      if (raw === 'hex') return 'hex';
      if (raw === 'base64') return 'base64';
      if (raw === 'base64url') return 'base64url';
      throw new Error('StringDecoder 不支持的编码：' + encoding);
    };
    const decodeUtf8 = (bytes) => {
      let out = '';
      for (let i = 0; i < bytes.length; ) {
        const b = bytes[i] & 0xff;
        if (b < 0x80) {
          out += String.fromCharCode(b);
          i += 1;
          continue;
        }
        let need = -1;
        let cp = 0;
        if (b >= 0xc2 && b <= 0xdf) {
          need = 1;
          cp = b & 0x1f;
        } else if (b >= 0xe0 && b <= 0xef) {
          need = 2;
          cp = b & 0x0f;
        } else if (b >= 0xf0 && b <= 0xf4) {
          need = 3;
          cp = b & 0x07;
        }
        if (need < 0) {
          out += '\ufffd';
          i += 1;
          continue;
        }
        if (i + need >= bytes.length) {
          out += '\ufffd';
          break;
        }
        let valid = true;
        for (let j = 1; j <= need; j++) {
          const c = bytes[i + j] & 0xff;
          if ((c & 0xc0) !== 0x80) {
            valid = false;
            break;
          }
          cp = (cp << 6) | (c & 0x3f);
        }
        if (
          !valid ||
          (need === 2 && cp < 0x800) ||
          (need === 3 && cp < 0x10000) ||
          cp > 0x10ffff ||
          (cp >= 0xd800 && cp <= 0xdfff)
        ) {
          out += '\ufffd';
          i += 1;
          continue;
        }
        if (cp >= 0x10000) {
          cp -= 0x10000;
          out += String.fromCharCode(0xd800 + (cp >> 10), 0xdc00 + (cp & 0x3ff));
        } else {
          out += String.fromCharCode(cp);
        }
        i += need + 1;
      }
      return out;
    };
    const utf8CompleteLength = (bytes) => {
      let i = 0;
      while (i < bytes.length) {
        const b = bytes[i] & 0xff;
        let need = 0;
        if (b >= 0xc2 && b <= 0xdf) need = 1;
        else if (b >= 0xe0 && b <= 0xef) need = 2;
        else if (b >= 0xf0 && b <= 0xf4) need = 3;
        if (need === 0) {
          i += 1;
          continue;
        }
        let validPrefix = true;
        for (let j = 1; j <= need; j++) {
          if (i + j >= bytes.length) {
            if (validPrefix) return i;
            break;
          }
          if (((bytes[i + j] & 0xff) & 0xc0) !== 0x80) {
            validPrefix = false;
            break;
          }
        }
        if (!validPrefix) {
          i += 1;
          continue;
        }
        i += need + 1;
      }
      return bytes.length;
    };
    const toBytes = (input) => {
      if (input === undefined || input === null) return [];
      const buffer = Buffer.from(input);
      return buffer._bytes ? buffer._bytes.slice() : [];
    };
    function StringDecoder(encoding) {
      if (!(this instanceof StringDecoder)) return new StringDecoder(encoding);
      this.encoding = canonicalEncoding(encoding);
      Object.defineProperty(this, '_pending', {
        value: [],
        enumerable: false,
        writable: true,
      });
    }
    StringDecoder.prototype.write = function (input) {
      const incoming = toBytes(input);
      const combined = this._pending.concat(incoming);
      this._pending = [];
      if (this.encoding === 'utf8') {
        const cut = utf8CompleteLength(combined);
        this._pending = combined.slice(cut);
        return decodeUtf8(combined.slice(0, cut));
      }
      if (this.encoding === 'utf16le') {
        const cut = combined.length - (combined.length % 2);
        this._pending = combined.slice(cut);
        return Buffer.from(combined.slice(0, cut)).toString('utf16le');
      }
      if (this.encoding === 'base64' || this.encoding === 'base64url') {
        const cut = combined.length - (combined.length % 3);
        this._pending = combined.slice(cut);
        return Buffer.from(combined.slice(0, cut)).toString(this.encoding);
      }
      return Buffer.from(combined).toString(this.encoding);
    };
    StringDecoder.prototype.end = function (input) {
      let out = '';
      if (input !== undefined && input !== null) out = this.write(input);
      const pending = this._pending;
      this._pending = [];
      if (pending.length === 0) return out;
      if (this.encoding === 'utf8') {
        return out + decodeUtf8(pending);
      }
      if (this.encoding === 'utf16le') {
        const even = pending.length - (pending.length % 2);
        let text = even > 0 ? Buffer.from(pending.slice(0, even)).toString('utf16le') : '';
        if (pending.length % 2 === 1) text += '\ufffd';
        return out + text;
      }
      return out + Buffer.from(pending).toString(this.encoding);
    };
    StringDecoder.prototype.text = function (input) {
      return this.write(input);
    };
    return { StringDecoder };
  })();

  const nodeZlibModule = (() => {
    const Buffer = nodeBufferModule.Buffer;
    const call = (operation, data, level) => {
      const bytes = Buffer.from(data);
      const response = JSON.parse(
        __apilogueZlib(operation, bytes.toString('hex'), level)
      );
      if (!response || !response.ok) {
        throw new Error((response && response.error) || ('zlib ' + operation + ' 失败'));
      }
      return Buffer.from(response.hex, 'hex');
    };
    const parseLevel = (options) => {
      let value = -1;
      if (typeof options === 'number') value = options;
      else if (options && typeof options === 'object' && options.level !== undefined) {
        value = Number(options.level);
      }
      if (!isFinite(value) || Math.floor(value) !== value || value < -1 || value > 9) {
        throw new Error('zlib level 必须在 -1 到 9 之间');
      }
      return value;
    };
    const asyncWrap = (operation, useLevel) =>
      function (data, options, callback) {
        let opts = options;
        let cb = callback;
        if (typeof opts === 'function') {
          cb = opts;
          opts = undefined;
        }
        if (typeof cb !== 'function') {
          throw new TypeError('zlib.' + operation + ' 需要回调函数');
        }
        globalThis.setTimeout(() => {
          try {
            const level = useLevel ? parseLevel(opts) : -1;
            const result = call(operation, data, level);
            cb(null, result);
          } catch (error) {
            cb(error);
          }
        }, 0);
      };
    const BROTLI_PARAM_MODE = 0;
    const BROTLI_PARAM_QUALITY = 1;
    const BROTLI_PARAM_LGWIN = 2;
    const parseBrotliOptions = (options) => {
      let quality = -1;
      let lgwin = -1;
      let mode = 0;
      const readParams = (params) => {
        if (!params || typeof params !== 'object') return;
        if (params[BROTLI_PARAM_QUALITY] !== undefined) {
          quality = Number(params[BROTLI_PARAM_QUALITY]);
        }
        if (params[BROTLI_PARAM_LGWIN] !== undefined) {
          lgwin = Number(params[BROTLI_PARAM_LGWIN]);
        }
        if (params[BROTLI_PARAM_MODE] !== undefined) {
          mode = Number(params[BROTLI_PARAM_MODE]);
        }
      };
      if (options && typeof options === 'object') {
        readParams(options);
        readParams(options.params);
      }
      const checkInt = (value, min, max, label) => {
        if (!isFinite(value) || Math.floor(value) !== value || value < min || value > max) {
          throw new Error(label);
        }
      };
      if (quality !== -1) {
        checkInt(quality, 0, 11, 'brotli quality 必须在 0 到 11 之间');
      }
      if (lgwin !== -1) {
        checkInt(lgwin, 10, 24, 'brotli lgwin 必须在 10 到 24 之间');
      }
      checkInt(mode, 0, 2, 'brotli mode 必须在 0 到 2 之间');
      return { quality, lgwin, mode };
    };
    const brotliCall = (operation, data, options) => {
      const bytes = Buffer.from(data);
      const opts = parseBrotliOptions(options);
      const response = JSON.parse(
        __apilogueBrotli(
          JSON.stringify({
            op: operation,
            data_hex: bytes.toString('hex'),
            quality: opts.quality,
            lgwin: opts.lgwin,
            mode: opts.mode,
          })
        )
      );
      if (!response || !response.ok) {
        throw new Error(
          (response && response.error) || ('brotli ' + operation + ' 失败')
        );
      }
      return Buffer.from(response.hex, 'hex');
    };
    const brotliCompressSync = (data, options) => brotliCall('compress', data, options);
    const brotliDecompressSync = (data, options) =>
      brotliCall('decompress', data, options);
    const brotliAsyncWrap = (operation) =>
      function (data, options, callback) {
        let opts = options;
        let cb = callback;
        if (typeof opts === 'function') {
          cb = opts;
          opts = undefined;
        }
        if (typeof cb !== 'function') {
          throw new TypeError('zlib.brotli' + operation + ' 需要回调函数');
        }
        globalThis.setTimeout(() => {
          try {
            const result =
              operation === 'Compress'
                ? brotliCompressSync(data, opts)
                : brotliDecompressSync(data, opts);
            cb(null, result);
          } catch (error) {
            cb(error);
          }
        }, 0);
      };
    const gzipSync = (data, options) => call('gzip', data, parseLevel(options));
    const gunzipSync = (data) => call('gunzip', data, -1);
    const deflateSync = (data, options) => call('deflate', data, parseLevel(options));
    const inflateSync = (data) => call('inflate', data, -1);
    const deflateRawSync = (data, options) =>
      call('deflateRaw', data, parseLevel(options));
    const inflateRawSync = (data) => call('inflateRaw', data, -1);
    const unzipSync = (data) => call('unzip', data, -1);
    const createStream = (syncFn) => {
      const chunks = [];
      return new nodeStreamModule.Transform({
        transform(chunk, _encoding, callback) {
          try {
            chunks.push(Buffer.from(chunk));
            callback();
          } catch (error) {
            callback(error);
          }
        },
        flush(callback) {
          try {
            const input = Buffer.concat(chunks);
            callback(null, syncFn(input));
          } catch (error) {
            callback(error);
          }
        },
      });
    };
    return {
      gzipSync,
      gunzipSync,
      deflateSync,
      inflateSync,
      deflateRawSync,
      inflateRawSync,
      unzipSync,
      gzip: asyncWrap('gzip', true),
      gunzip: asyncWrap('gunzip', false),
      deflate: asyncWrap('deflate', true),
      inflate: asyncWrap('inflate', false),
      deflateRaw: asyncWrap('deflateRaw', true),
      inflateRaw: asyncWrap('inflateRaw', false),
      unzip: asyncWrap('unzip', false),
      createGzip: (options) => createStream((input) => gzipSync(input, options)),
      createGunzip: () => createStream((input) => gunzipSync(input)),
      createDeflate: (options) => createStream((input) => deflateSync(input, options)),
      createInflate: () => createStream((input) => inflateSync(input)),
      createDeflateRaw: (options) =>
        createStream((input) => deflateRawSync(input, options)),
      createInflateRaw: () => createStream((input) => inflateRawSync(input)),
      createUnzip: () => createStream((input) => unzipSync(input)),
      brotliCompressSync,
      brotliDecompressSync,
      brotliCompress: brotliAsyncWrap('Compress'),
      brotliDecompress: brotliAsyncWrap('Decompress'),
      createBrotliCompress: (options) =>
        createStream((input) => brotliCompressSync(input, options)),
      createBrotliDecompress: (options) =>
        createStream((input) => brotliDecompressSync(input, options)),
      constants: {
        Z_NO_COMPRESSION: 0,
        Z_BEST_SPEED: 1,
        Z_BEST_COMPRESSION: 9,
        Z_DEFAULT_COMPRESSION: -1,
        Z_DEFAULT_STRATEGY: 0,
        Z_FILTERED: 1,
        Z_HUFFMAN_ONLY: 2,
        Z_RLE: 3,
        Z_FIXED: 4,
        Z_MIN_WINDOWBITS: 8,
        Z_MAX_WINDOWBITS: 15,
        Z_DEFAULT_WINDOWBITS: 15,
        Z_MIN_CHUNK: 64,
        Z_DEFAULT_CHUNK: 16384,
        Z_MIN_MEMLEVEL: 1,
        Z_MAX_MEMLEVEL: 9,
        Z_DEFAULT_MEMLEVEL: 8,
        Z_MIN_LEVEL: -1,
        Z_MAX_LEVEL: 9,
        Z_DEFAULT_LEVEL: 6,
        BROTLI_PARAM_MODE: 0,
        BROTLI_PARAM_QUALITY: 1,
        BROTLI_PARAM_LGWIN: 2,
        BROTLI_PARAM_LGBLOCK: 3,
        BROTLI_PARAM_DISABLE_LITERAL_CONTEXT_MODELING: 4,
        BROTLI_PARAM_SIZE_HINT: 5,
        BROTLI_PARAM_LARGE_WINDOW: 6,
        BROTLI_PARAM_NPOSTFIX: 7,
        BROTLI_PARAM_NDIRECT: 8,
        BROTLI_PARAM_STREAM_OFFSET: 9,
        BROTLI_DECODER_PARAM_LARGE_WINDOW: 1,
        BROTLI_MODE_GENERIC: 0,
        BROTLI_MODE_TEXT: 1,
        BROTLI_MODE_FONT: 2,
        BROTLI_DEFAULT_QUALITY: 11,
        BROTLI_DEFAULT_WINDOW: 22,
        BROTLI_MIN_WINDOW_BITS: 10,
        BROTLI_MAX_WINDOW_BITS: 24,
        BROTLI_MIN_INPUT_BLOCK_BITS: 16,
        BROTLI_MAX_INPUT_BLOCK_BITS: 24,
        BROTLI_OPERATION_PROCESS: 0,
        BROTLI_OPERATION_FLUSH: 1,
        BROTLI_OPERATION_FINISH: 2,
        BROTLI_OPERATION_EMIT_METADATA: 3,
      },
    };
  })();

  const moduleCache = {};
  globalThis.require = function (name) {
    const raw = String(name == null ? '' : name).trim();
    const key = raw.toLowerCase().replace(/^node:/, '');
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
    else if (key === 'cheerio') mod = cheerioModule;
    else if (key === 'xml2js') mod = xml2jsModule;
    else if (key === 'ajv') mod = ajvModule;
    else if (key === 'tv4') mod = tv4Module;
    else if (key === 'qs') mod = qsModule;
    else if (key === 'he') mod = heModule;
    else if (key === 'chai') mod = chaiModule;
    else if (key === 'csv-parse/lib/sync' || key === 'csv-parse/sync') mod = csvParseModule.parse;
    else if (key === 'csv-parse') mod = csvParseModule;
    else if (key === 'buffer' || key === 'buffer/') mod = nodeBufferModule;
    else if (key === 'querystring') mod = querystringModule;
    else if (key === 'path' || key === 'path/posix' || key === 'path/win32') mod = pathModule;
    else if (key === 'assert' || key === 'assert/strict') mod = chaiModule.assert;
    else if (key === 'crypto') mod = nodeCryptoModule;
    else if (key === 'url') mod = nodeUrlModule;
    else if (key === 'util') mod = nodeUtilModule;
    else if (key === 'events') mod = nodeEventsModule;
    else if (key === 'os') mod = nodeOsModule;
    else if (key === 'string_decoder') mod = stringDecoderModule;
    else if (key === 'zlib') mod = nodeZlibModule;
    else if (key === 'process') mod = nodeProcessModule;
    else if (key === 'stream') mod = nodeStreamModule;
    else if (key === 'stream/promises') mod = nodeStreamModule.promises;
    else {
      throw new Error('require("' + raw + '") 暂不兼容：Apilogue 沙箱内置 crypto-js（摘要/HMAC/AES/TripleDES 加解密）、lodash、moment、uuid、cheerio、xml2js、ajv、tv4、qs、he、chai、csv-parse/lib/sync、buffer、querystring、path、assert、crypto、url、util、events、os、string_decoder、zlib、process、stream、stream/promises；其他 npm 模块尚未支持');
    }
    moduleCache[key] = mod;
    return mod;
  };

  // SCR-20: debugger hooks (only active when the native pause callback is
  // installed by a debug run).
  function __apilogueDebugFormat(v) {
    let out;
    if (typeof v === 'string') out = v;
    else if (typeof v === 'number' || typeof v === 'boolean' || v == null) out = String(v);
    else if (typeof v === 'function') out = '[Function ' + (v.name || 'anonymous') + ']';
    else {
      try {
        const s = JSON.stringify(v);
        out = s === undefined ? String(v) : s;
      } catch (e) {
        out = String(v);
      }
    }
    return out.length > 2000 ? out.slice(0, 2000) + '…' : out;
  }
  function __apilogueDebugSnapshot(locals) {
    const items = [];
    if (locals && typeof locals === 'object') {
      for (const k of Object.keys(locals)) {
        let value = '';
        try { value = __apilogueDebugFormat(locals[k]); } catch (e) { value = ''; }
        items.push({ scope: 'script', name: String(k), value: value });
      }
    }
    const pushMap = (scope, map) => {
      if (!map || typeof map !== 'object') return;
      for (const k of Object.keys(map)) {
        if (!k) continue;
        let value = '';
        try { value = __apilogueDebugFormat(map[k]); } catch (e) { value = ''; }
        items.push({ scope: scope, name: String(k), value: value });
      }
    };
    pushMap('local', local);
    pushMap('environment', env);
    pushMap('collection', collection);
    pushMap('globals', globals);
    pushMap('iterationData', iterationData);
    return items;
  }
  function __apilogueDebugEvaluate(locals, expression, extras) {
    const scope = Object.create(null);
    if (locals && typeof locals === 'object') {
      for (const k of Object.keys(locals)) {
        if (/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(k)) scope[k] = locals[k];
      }
    }
    if (extras && typeof extras === 'object') {
      for (const k of Object.keys(extras)) {
        if (/^[A-Za-z_$][A-Za-z0-9_$]*$/.test(k)) scope[k] = extras[k];
      }
    }
    const keys = Object.keys(scope);
    const values = keys.map((k) => scope[k]);
    const source = String(expression);
    let fn = null;
    try {
      fn = Function.apply(null, keys.concat(['return (' + source + '\n);']));
    } catch (expressionError) {
      fn = Function.apply(null, keys.concat([source]));
    }
    return fn.apply(globalThis, values);
  }
  const __apilogueDebugHitCounts = Object.create(null);
  let __apilogueDebugConditions = {};
  try {
    const parsedConditions = JSON.parse(globalThis.__apilogueDebugConditionsJson || '{}');
    if (parsedConditions && typeof parsedConditions === 'object' && !Array.isArray(parsedConditions)) {
      __apilogueDebugConditions = parsedConditions;
    }
  } catch (e) {
    __apilogueDebugConditions = {};
  }
  if (typeof __apilogueDebugPause === 'function') {
    globalThis.__apilogueDebug = function (line, locals) {
      const lineNo = Number(line) || 0;
      const lineKey = String(lineNo);
      const hitCount = (__apilogueDebugHitCounts[lineKey] || 0) + 1;
      __apilogueDebugHitCounts[lineKey] = hitCount;
      const debugExtras = { hit: hitCount, hitCount: hitCount };
      const condition = __apilogueDebugConditions[lineKey];
      if (condition) {
        let shouldPause = true;
        try {
          shouldPause = !!__apilogueDebugEvaluate(locals, condition, debugExtras);
        } catch (e) {
          // A broken condition should surface the breakpoint instead of
          // silently skipping it.
          shouldPause = true;
        }
        if (!shouldPause) return;
      }
      let payload = '[]';
      try {
        payload = JSON.stringify(__apilogueDebugSnapshot(locals));
      } catch (e) {
        payload = '[]';
      }
      let result = __apilogueDebugPause(lineNo, payload);
      while (result && result !== 'ok' && result !== 'stop') {
        let request = null;
        try {
          request = JSON.parse(result);
        } catch (e) {
          request = null;
        }
        if (request && request.eval) {
          let ok = true;
          let value = '';
          try {
            value = __apilogueDebugFormat(__apilogueDebugEvaluate(locals, request.expr, debugExtras));
          } catch (e) {
            ok = false;
            value = (e && e.message) ? String(e.message) : String(e);
          }
          if (typeof __apilogueDebugEvalResult === 'function') {
            __apilogueDebugEvalResult(
              Number(request.id) || 0,
              String(request.expr || ''),
              ok,
              value
            );
          }
        }
        if (typeof __apilogueDebugResume !== 'function') break;
        result = __apilogueDebugResume(lineNo, payload);
      }
      if (result === 'stop') throw new Error('__APILOGUE_DEBUG_STOP__');
    };
  }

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
        const entry = { name: String(name), passed: true, skipped: false, error: null, line: null };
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
      tests: state.tests.map((t) => ({
        name: t.name,
        passed: t.passed,
        error: t.error,
        skipped: !!t.skipped,
        line: t.line == null ? null : t.line,
      })),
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
