// Dev-only fake TouchDesigner (never deploy to production).
//
// Implements the render request contract from docs/touchdesigner.md:
//   POST /render  {uuid, fullName}  → 202 immediately
// then, after FAKE_TD_DELAY_MS, uploads every file in SAMPLES_DIR to the backend in one
// multipart request: POST {BACKEND_URL}/sessions/{uuid}/files with a `fullName` field and
// one `files` part per file. No dependencies — Node 22's built-in fetch/FormData/Blob.
import { readFile, readdir } from 'node:fs/promises';
import http from 'node:http';
import { extname, join } from 'node:path';
import { pathToFileURL } from 'node:url';

const CONTENT_TYPES = {
  '.png': 'image/png',
  '.jpg': 'image/jpeg',
  '.jpeg': 'image/jpeg',
  '.mp4': 'video/mp4',
  '.webm': 'video/webm',
  '.gz': 'application/gzip',
  '.zip': 'application/zip',
};

const contentType = (name) => CONTENT_TYPES[extname(name).toLowerCase()] ?? 'application/octet-stream';

async function upload({ backendUrl, samplesDir }, uuid, fullName) {
  const form = new FormData();
  form.append('fullName', fullName);
  for (const name of (await readdir(samplesDir)).sort()) {
    const bytes = await readFile(join(samplesDir, name));
    form.append('files', new Blob([bytes], { type: contentType(name) }), name);
  }
  const url = `${backendUrl}/sessions/${encodeURIComponent(uuid)}/files`;
  const res = await fetch(url, { method: 'POST', body: form });
  const text = await res.text();
  console.log(`[fake-td] upload ${uuid} → ${res.status} ${text.slice(0, 200)}`);
}

async function readJson(req) {
  const chunks = [];
  for await (const chunk of req) chunks.push(chunk);
  try {
    return JSON.parse(Buffer.concat(chunks).toString('utf8'));
  } catch {
    return null;
  }
}

/** Starts the fake; resolves to `{url, close}`. */
export async function startFakeTouchDesigner({ port, host = '127.0.0.1', backendUrl, samplesDir, delayMs }) {
  const server = http.createServer(async (req, res) => {
    if (req.method !== 'POST' || req.url !== '/render') {
      res.writeHead(404).end();
      return;
    }
    const body = await readJson(req);
    const { uuid, fullName } = body ?? {};
    if (typeof uuid !== 'string' || typeof fullName !== 'string' || !uuid || !fullName) {
      res.writeHead(400, { 'content-type': 'application/json' }).end('{"error":"expected {uuid, fullName}"}');
      return;
    }
    console.log(`[fake-td] render ${uuid} for "${fullName}"; uploading in ${delayMs} ms`);
    res.writeHead(202).end();
    setTimeout(() => {
      upload({ backendUrl, samplesDir }, uuid, fullName).catch((err) =>
        console.error(`[fake-td] upload ${uuid} failed: ${err.cause?.message ?? err.message}`),
      );
    }, delayMs);
  });
  await new Promise((resolve) => server.listen(port, host, resolve));
  return { url: `http://${host}:${server.address().port}`, close: () => server.close() };
}

if (import.meta.url === pathToFileURL(process.argv[1]).href) {
  const config = {
    port: Number(process.env.PORT ?? 9980),
    host: '0.0.0.0',
    backendUrl: process.env.BACKEND_URL ?? 'http://backend:8080',
    samplesDir: process.env.SAMPLES_DIR ?? '/samples',
    delayMs: Number(process.env.FAKE_TD_DELAY_MS ?? 5000),
  };
  const { url } = await startFakeTouchDesigner(config);
  console.log(`[fake-td] listening on ${url}; uploads to ${config.backendUrl} after ${config.delayMs} ms`);
}
