// Serves web/public for development and for the PWA test: the manifest and icons without auth, `no-cache`, with the right types,
// and a CSP that names the manifest. No service worker (a cached shell is the stale-page bug). Standard library only.
// The web build (web/build.sh) adds build-info.json and app-info.json (no-cache) and the modules they name (by their hash, so cached for good).
// /firmware/ is bundled-firmware/, the permissive tier with its licences, source and notices: only paths that stay inside it, never the copyleft pack.
//   node web/server.ts [port]        (default 8080)
import { createServer, type Server } from 'node:http';
import { readFile } from 'node:fs/promises';
import { fileURLToPath } from 'node:url';

const ROOT = fileURLToPath(new URL('./public/', import.meta.url));
const FIRMWARE = fileURLToPath(new URL('../bundled-firmware/', import.meta.url));
const TYPES: Record<string, string> = {
  '/': 'text/html; charset=utf-8',
  '/index.html': 'text/html; charset=utf-8',
  '/manifest.webmanifest': 'application/manifest+json',
  '/icon-192.png': 'image/png',
  '/icon-512.png': 'image/png',
  '/icon-maskable-512.png': 'image/png',
  '/apple-touch-icon.png': 'image/png',
  ...Object.fromEntries(['fm1ntt', 'app', 'host', 'layout', 'worker', 'worklet'].map((n) => [`/${n}.js`, 'text/javascript; charset=utf-8'])),
  '/app.css': 'text/css; charset=utf-8',
  '/app-info.json': 'application/json',
  '/build-info.json': 'application/json',
};
const WASM = /^\/fm1ntt-(app-)?[0-9a-f]{12}\.wasm$/;
const SHIPPED = /^\/firmware\/((?:[A-Za-z0-9_-][A-Za-z0-9._-]*\/)*[A-Za-z0-9_-][A-Za-z0-9._-]*)$/;
// 'wasm-unsafe-eval' lets the page compile WebAssembly (the core, and the small modules its JIT makes); it does not allow eval() of text. worker-src: the core runs in a Worker.
// The two Cross-Origin headers let a Worker sleep instead of spin during the Device report and give it a finer clock; the app runs without them too.
const CSP = "default-src 'self'; script-src 'self' 'wasm-unsafe-eval'; worker-src 'self'; connect-src 'self'; style-src 'self' 'unsafe-inline'; img-src 'self' data:; manifest-src 'self'; frame-ancestors 'none'";

export function makeServer(): Server {
  return createServer(async (req, res) => {
    const path = new URL(req.url ?? '/', 'http://x').pathname;
    const isWasm = WASM.test(path);
    const shipped = SHIPPED.exec(path)?.[1];
    const type = shipped ? (/\.(txt|md|tsv)$|\/(LICENSE|NOTICE)$/.test(path) ? 'text/plain; charset=utf-8' : 'application/octet-stream') : isWasm ? 'application/wasm' : Object.hasOwn(TYPES, path) ? TYPES[path] : undefined;
    if (!type) return void res.writeHead(404, { 'Content-Type': 'text/plain' }).end('not found');
    try {
      const body = await readFile(shipped ? FIRMWARE + shipped : ROOT + (path === '/' ? 'index.html' : path.slice(1)));
      res.writeHead(200, { 'Content-Type': type, 'Cache-Control': isWasm ? 'public, max-age=31536000, immutable' : 'no-cache', 'Content-Security-Policy': CSP, 'X-Content-Type-Options': 'nosniff', 'Cross-Origin-Opener-Policy': 'same-origin', 'Cross-Origin-Embedder-Policy': 'require-corp' }).end(body);
    } catch (e) {
      // a build that has not been made yet is a 404, not a server error
      if (['ENOENT', 'EISDIR'].includes((e as NodeJS.ErrnoException).code ?? '')) return void res.writeHead(404, { 'Content-Type': 'text/plain' }).end('not found');
      res.writeHead(500, { 'Content-Type': 'text/plain' }).end('error');
    }
  });
}

if (process.argv[1] && fileURLToPath(import.meta.url) === process.argv[1]) {
  const port = Number(process.argv[2] ?? 8080);
  makeServer().listen(port, () => console.log(`FM1-NTT on http://localhost:${port}`));
}
