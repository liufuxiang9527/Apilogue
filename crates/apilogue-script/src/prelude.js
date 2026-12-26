'use strict';

const __apilogue = (() => {
  const state = { tests: [], logs: [], mutations: [], error: null, _completed: false };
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
    test: runTest,
    expect: expect,
    sendRequest: pmSendRequest,
    info: { eventName: input.phase === 'tests' ? 'test' : 'prerequest', iteration: 0, iterationCount: 1 },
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
    return JSON.stringify({
      tests: state.tests.map((t) => ({ name: t.name, passed: t.passed, error: t.error })),
      logs: state.logs,
      mutations: state.mutations,
      error: state.error,
    });
  };
  return state;
})();
