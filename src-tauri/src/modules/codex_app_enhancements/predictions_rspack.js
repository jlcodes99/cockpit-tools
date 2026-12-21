// Codex ships Rspack ESM chunks. Keep the native editor and its
// lifecycle intact; replace only the same four prediction contracts as Vite.
(() => {
  "use strict";
  const root = typeof window === "object" ? window : globalThis;
  const P = "window.__cockpitNativePredictions";
  const chunks = { initial: 559161, composer: 563813, host: 24191, settings: 572868 };
  const currentChunks = { initial: 16389, composer: 39017, host: 182735, settings: 553834 };
  const desktop261111Chunks = { initial: 538993, composer: 899469, host: 907538, settings: 184348 };
  const desktop261120Chunks = { initial: 173367, composer: 779071, host: 49792, settings: 25051 };
  const N = "[A-Za-z_$][\\w$]*";
  const esc = value => value.replace(/[.*+?^${}()|[\]\\]/g, "\\$&");

  // 26.1212 splits the RPC accessor out of the host and bundles the same
  // settings factory in three lazy routes. Whichever loads first owns SrY2.
  const desktop261212 = new Map([
    [508658, "initial"], [917589, "composer"], [785732, "host"],
    [23815, "settings"], [526419, "settings"], [905476, "settings"],
  ]);

  function transform261212(source, kind) {
    const runtime = P + ".runtime";
    const patch = (pattern, render, count = 1) => {
      const matches = [...source.matchAll(pattern)];
      if (matches.length !== count) throw Error(kind + "-contract");
      source = source.replace(pattern, render);
    };
    if (kind === "initial") {
      patch(/(\w+\(\w+\.J,"4290031608"\))&&(\w+\.C\(\w+,\w+\.W\(\)\.enabled\))&&(null!=\w+\.appServices\.cumberbatch)/g,
        (_, gate, pref, service) => `(${gate}||${runtime}.allow())&&${pref}&&(${service}||${runtime}.allow())`);
    } else if (kind === "composer") {
      if (!source.includes('generationTrigger:"catch_up"')) throw Error("composer-contract");
      patch(/(hostId:(\w+),pluginHostId:\w+,roots:\w+\}\)\{let (\w+)=\w+\.g\(\w+\.P\),\w+=\w+\.y\(\w+\.b\),\w+=\w+\.y\(\w+\.a\),\w+=)(\w+\.appServices\.cumberbatch)/g,
        (_, prefix, host, scope, service) => `${prefix}${runtime}.rspackServiceFor(${scope},${host},${service})`);
    } else if (kind === "host") {
      if (!source.includes("Cumberbatch background prediction did not finish")) throw Error("host-contract");
      // Register at host initialization. The RPC accessor is no longer defined here.
      patch(/Vo7E:\(function\(\w+,\w+,(\w+)\)\{/g,
        (signature, req) => signature + `${runtime}.register({sampleViaManager:true,managerForHost:(...args)=>${req}("Dgwo").V(...args),nativeEnabled:scope=>${req}("RxZZ").C(scope.get.bind(scope),${req}("B4HU").W().enabled)===true});`);
      let gate, host;
      patch(/(async function\((\w+),\w+,(\w+),\w+\)\{let \w+=)(\w+\.appServices\?\.cumberbatch);/g,
        (_, prefix, scope, target, service) => {
          gate = new RegExp(`\\w+\\.i\\(${scope},"4290031608"\\)`, "g");
          host = target + ".hostId";
          return `${prefix}${runtime}.rspackServiceFor(${scope},${host},${service});`;
        });
      patch(gate, check => `(${check}||${runtime}.allow(${host}))`, 2);
    } else {
      if (!source.includes('SrY2(')) throw Error("settings-contract");
      patch(/(\(\{get:\w+,scope:(\w+)\}\)=>\{let [^;]{1,150};return\{queryKey:\["cumberbatch-availability",[^\]]+\],queryFn:async\(\{signal:\w+\}\)=>\{var \w+;)return null!=(\w+\.appServices\.cumberbatch)\?\3\.isEnabledByRemoteConfig\(\):/g,
        (_, prefix, scope, service) => `${prefix}const cockpitService=${runtime}.rspackServiceFor(${scope},"local",${service});`
          + 'return null!=cockpitService?cockpitService.isEnabledByRemoteConfig():');
      patch(/\w+\("search"===\w+\?\w+\.P:\w+\.J,"4290031608"\)/g, gate => `(${gate}||${runtime}.allow())`);
    }
    return { ok: true, source };
  }

  function transform(source, kind, id = chunks[kind], sameOrigin = false) {
    const original = source;
    const serviceFor = sameOrigin ? "rspackServiceFor" : "serviceFor";
    const replace = (pattern, callback, expected = 1) => {
      let count = 0;
      source = source.replace(pattern, (...args) => { count++; return callback(...args); });
      if (count !== expected) throw Error(`${kind}-contract`);
    };
    try {
      if (typeof source !== "string" || source.length > 24 * 1024 * 1024
        || !hasChunkId(source, id)) throw Error("unsupported-chunk");
      if (sameOrigin && desktop261212.get(id) === kind) return transform261212(source, kind);
      if (kind === "initial") {
        replace(new RegExp(`(${N}\\(${N}\\.${N},"4290031608"\\))(&&\\(0,${N}\\.${N}\\)\\(${N},\\(0,${N}\\.${N}\\)\\(\\)\\.enabled\\)&&null!=${N}\\.appServices\\.cumberbatch)`, "g"),
          (_, gate, rest) => {
            const allow = `${P}?.runtime.allow()===true`;
            if (!sameOrigin && id === chunks.initial) return `(${gate}||${allow})${rest}`;
            const at = rest.indexOf("&&null!=");
            return `(${gate}||${allow})${rest.slice(0, at)}&&(${rest.slice(at + 2)}||${allow})`;
          });
      } else if (kind === "composer") {
        // This dependency and component uniquely own the catch-up query.
        const declaration = sameOrigin ? `(?:\\)\\{let |=${N},)`
          : [desktop261111Chunks.composer, desktop261120Chunks.composer].includes(id) ? "\\)\\{let " : `=${N},`;
        const pattern = new RegExp(`hostId:(${N}),pluginHostId:${N},roots:${N}\\}${declaration}(${N})=\\(0,${N}\\.${N}\\)\\(${N}\\.${N}\\),${N}=\\(0,${N}\\.${N}\\)\\(${N}\\.${N}\\),${N}=\\(0,${N}\\.${N}\\)\\(${N}\\.${N}\\),(${N})=(${N})\\.appServices\\.cumberbatch`, "g");
        const [match, duplicate] = source.matchAll(pattern);
        if (!match || duplicate || !source.includes('generationTrigger:"catch_up"')) throw Error("composer-contract");
        const [, host, scope, service, services] = match;
        replace(new RegExp(esc(`${service}=${services}.appServices.cumberbatch`), "g"),
          () => `${service}=${P}.runtime.${serviceFor}(${scope},${host},${services}.appServices.cumberbatch)`);
      } else if (kind === "host") {
        const modernHost = sameOrigin && id !== chunks.host || [currentChunks.host, desktop261111Chunks.host, desktop261120Chunks.host].includes(id);
        const name = modernHost ? `(?: ${N})?` : ` ${N}`;
        const match = new RegExp(`async function${name}\\((${N}),${N},(${N}),${N}\\)\\{let (${N})=(${N})\\.appServices\\?\\.cumberbatch;`).exec(source);
        if (!match || !source.includes("Cumberbatch background prediction did not finish")) throw Error("host-contract");
        const [, scope, target, service, services] = match;
        replace(new RegExp(esc(`let ${service}=${services}.appServices?.cumberbatch;`), "g"),
          () => `let ${service}=${P}.runtime.${serviceFor}(${scope},${target}.hostId,${services}.appServices?.cumberbatch);`);
        replace(new RegExp(`\\(0,${N}\\.${N}\\)\\(${esc(scope)},"4290031608"\\)`, "g"),
          gate => `(${gate}||${P}?.runtime.allow(${target}.hostId)===true)`, 2);
        // Dgwo exports the scope-bound RPC accessor; the native preference reader
        // and factory remain authoritative, including cancellation on disable.
        if (modernHost) {
          const factory = "(?:Dgwo:\\(function|Dgwo)";
          replace(new RegExp(`${factory}\\((${N}),(${N}),(${N})\\)\\{(?=[^}]{1,430}\\.d\\(\\2,\\{\\},\\{V:function\\()`, "g"),
            (signature, _module, exports, require) => signature
              + `${P}.runtime.register({managerForHost:(...args)=>${exports}.V(...args),nativeEnabled:scope=>${require}("RxZZ").CN(scope.get.bind(scope),${require}("eEqo").W().enabled)===true});`);
        } else {
          replace(/n\.d\(t,\{V:\(\)=>p\},\{p:d\}\)\}/g, () =>
            `${P}.runtime.register({managerForHost:p,nativeEnabled:scope=>n("RxZZ").CN(scope.get.bind(scope),n("eEqo").W().enabled)===true});n.d(t,{V:()=>p},{p:d})}`);
        }
      } else if (kind === "settings") {
        const match = new RegExp(`(${N})=\\(0,${N}\\.${N}\\)\\(${N}\\.u\\);[\\s\\S]{0,600}?(${N})=\\(0,(${N}\\.${N})\\)\\("4290031608"\\),(${N})=(${N})\\.appServices\\.cumberbatch`).exec(source);
        if (!match || !source.includes('"cumberbatch-availability"')) throw Error("settings-contract");
        const [, scope, gate, check, service, services] = match;
        replace(new RegExp(esc(`${gate}=(0,${check})("4290031608"),${service}=${services}.appServices.cumberbatch`), "g"),
          () => `${gate}=((0,${check})("4290031608")||${P}?.runtime.allow()===true),${service}=${P}.runtime.${serviceFor}(${scope},"local",${services}.appServices.cumberbatch)`);
      } else throw Error("unsupported-kind");
      return { ok: true, source };
    } catch (error) { return { ok: false, source: original, reason: error.message }; }
  }

  const hasChunkId = (source, id) => source.includes(`export const __rspack_esm_ids=[${id}];`)
    || source.includes(`export const __rspack_esm_id=${id};`);

  function chunkReader(html, read) {
    const entries = [...html.matchAll(/<script\b[^>]*\bsrc=(["'])(.*?)\1/g)]
      .map(match => new URL(match[2], "app://-/index.html").href)
      .filter(url => /^app:\/\/-\/assets\/\d+\.[a-f0-9]+\.js$/.test(url));
    if (!entries.length) return null;
    // Discover the layout from HTML before reading any scripts. The preload
    // can then honor the document policy without paying for the manifest.
    let manifestHashes;
    function getManifestHashes() {
      if (manifestHashes) return manifestHashes;
      const hashes = new Map();
      for (const url of entries) {
        for (const [, manifest] of read(url).matchAll(/(?:\.u=\w+=>"assets\/async\/"\+\w+\+"\."\+\(|`assets\/async\/\$\{\w+\}\.\$\{\()\{([^}]+)\}/g)) {
          for (const [, id, hash] of manifest.matchAll(/(?:^|,)(\d+):"([a-f0-9]+)"/g)) {
            hashes.set(id, hashes.has(id) && hashes.get(id) !== hash ? null : hash);
          }
        }
      }
      manifestHashes = hashes;
      return manifestHashes;
    }
    const urlFor = id => {
      const hash = getManifestHashes().get(String(id));
      if (!hash) throw Error("chunk-manifest-contract");
      return "app://-/assets/async/" + id + "." + hash + ".js";
    };
    const readChunk = id => {
      const url = urlFor(id);
      const source = read(url);
      if (source.length > 24 * 1024 * 1024 || !hasChunkId(source, id))
        throw Error("unsupported-chunk");
      return { url, source };
    };
    readChunk.urlFor = urlFor;
    readChunk.has = id => Boolean(getManifestHashes().get(String(id)));
    readChunk.entryScripts = entries.map(url => url.split("/").at(-1));
    return readChunk;
  }

  function selectLayout(readChunk) {
    return [desktop261120Chunks, desktop261111Chunks, currentChunks, chunks]
      .find(layout => readChunk.has(layout.initial)) ?? chunks;
  }

  function prepare(html, read, existingReader) {
    try {
      const readChunk = existingReader ?? chunkReader(html, read);
      if (!readChunk) return { ok: false, reason: "not-rspack" };
      const layout = selectLayout(readChunk);
      const modules = Object.entries(layout).map(([kind, id]) => {
        const { url, source } = readChunk(id);
        const result = transform(source, kind, id);
        if (!result.ok) throw Error(result.reason);
        return { url, source: result.source };
      });
      return { ok: true, modules };
    } catch (error) { return { ok: false, reason: error.message }; }
  }

  function prepareSameOrigin(reader, assets) {
    if (assets?.entryScripts.length !== reader.entryScripts.length ||
        !assets.entryScripts.every((name, index) => name === reader.entryScripts[index]))
      throw Error("prediction-assets-build-mismatch");
    if (reader.has("508658")) {
      return Array.from(desktop261212, ([id, kind]) => {
        const url = reader.urlFor(String(id));
        if (!assets.predictions.includes(url.split("/").at(-1))) throw Error("prediction-chunks-unavailable");
        const { source } = reader(String(id));
        const result = transform(source, kind, id, true);
        if (!result.ok) throw Error(result.reason);
        return { url, source: result.source };
      });
    }
    const kinds = ["initial", "composer", "host", "settings"];
    const matches = new Map();
    for (const name of assets.predictions) {
      const id = name.split(".")[0];
      if (!reader.has(id) || !reader.urlFor(id).endsWith("/" + name)) continue;
      const { url, source } = reader(id);
      for (const kind of kinds) {
        const result = transform(source, kind, Number(id), true);
        if (!result.ok) continue;
        if (matches.has(kind)) throw Error("prediction-chunk-ambiguous");
        matches.set(kind, { url, source: result.source });
      }
    }
    if (matches.size !== kinds.length || new Set([...matches.values()].map(module => module.url)).size !== kinds.length)
      throw Error("prediction-chunks-unavailable");
    return kinds.map(kind => matches.get(kind));
  }

  function installModules(modules, onPageHide) {
    const doc = root.document;
    if (!modules.length || !doc || doc.documentElement || !root.HTMLScriptElement?.supports?.("importmap")) return false;
    const imports = {}, blobs = [], preloads = [];
    let container;
    try {
      for (const { url, source } of modules) {
        if (Object.hasOwn(imports, url)) throw Error("duplicate-module");
        const preload = doc.createElement("link");
        if (preload.relList?.supports?.("modulepreload") !== true) throw Error("unsupported-modulepreload");
        // Rspack imports resolve relative to their original chunk, not blob:.
        const absolute = source.replace(/((?:from|import)\s*\(?\s*)(["'])(\.{1,2}\/[^"']+)\2/g,
          (_, prefix, quote, path) => prefix + quote + new URL(path, url).href + quote);
        const blob = root.URL.createObjectURL(new root.Blob([absolute], { type: "text/javascript" }));
        blobs.push(blob); imports[url] = blob;
        preload.rel = "modulepreload"; preload.href = blob; preloads.push(preload);
      }
      const map = doc.createElement("script");
      map.type = "importmap"; map.textContent = JSON.stringify({ imports });
      container = doc.createElement("html");
      doc.appendChild(container); container.appendChild(map);
      // Warm the redirected chunks before the native app requests them.
      preloads.forEach(preload => container.appendChild(preload));
      // Lazy chunks must retain their URLs for the lifetime of this document.
      root.addEventListener("pagehide", () => {
        blobs.forEach(blob => root.URL.revokeObjectURL(blob));
        onPageHide?.();
      }, { once: true });
      return true;
    } catch {
      blobs.forEach(blob => root.URL.revokeObjectURL(blob));
      return false;
    } finally {
      if (container?.parentNode === doc) doc.removeChild(container);
    }
  }

  const api = { transform, prepareSameOrigin, prepare, chunkReader, selectLayout, installModules };
  root.__cockpitPredictionRspack = api;
  if (typeof module === "object" && module.exports) module.exports = api;
})();
