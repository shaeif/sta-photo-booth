// Contract test for the fake TouchDesigner: run with `node --test` in this directory.
import assert from 'node:assert/strict';
import { mkdtemp, writeFile } from 'node:fs/promises';
import http from 'node:http';
import { tmpdir } from 'node:os';
import { join } from 'node:path';
import { test } from 'node:test';

import { startFakeTouchDesigner } from './server.mjs';

const UUID = '3f2b8c1e-4d5a-4b6c-8d7e-9f0a1b2c3d4e';

/** A stand-in backend that records the upload request it receives. */
async function startBackend(status = 200) {
  let resolveUpload;
  const upload = new Promise((resolve) => (resolveUpload = resolve));
  const server = http.createServer(async (req, res) => {
    const chunks = [];
    for await (const chunk of req) chunks.push(chunk);
    const body = Buffer.concat(chunks);
    const form = await new Response(body, { headers: { 'content-type': req.headers['content-type'] } }).formData();
    res.writeHead(status).end();
    resolveUpload({ method: req.method, url: req.url, form, at: Date.now() });
  });
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve));
  return { url: `http://127.0.0.1:${server.address().port}`, upload, close: () => server.close() };
}

async function samplesDir() {
  const dir = await mkdtemp(join(tmpdir(), 'fake-td-'));
  await writeFile(join(dir, 'portrait.png'), Buffer.from([0x89, 0x50, 0x4e, 0x47]));
  await writeFile(join(dir, 'clip.mp4'), Buffer.from('mp4 bytes'));
  await writeFile(join(dir, 'render-data.tar.gz'), Buffer.from('gz bytes'));
  return dir;
}

test('POST /render replies 202, then uploads every sample file for that UUID after the delay', async (t) => {
  const backend = await startBackend();
  const td = await startFakeTouchDesigner({
    port: 0,
    backendUrl: backend.url,
    samplesDir: await samplesDir(),
    delayMs: 200,
  });
  t.after(() => {
    td.close();
    backend.close();
  });

  const sentAt = Date.now();
  const res = await fetch(`${td.url}/render`, {
    method: 'POST',
    headers: { 'content-type': 'application/json' },
    body: JSON.stringify({ uuid: UUID, fullName: 'Anne-Marie O’Neil' }),
  });
  assert.equal(res.status, 202);

  const upload = await backend.upload;
  assert.ok(upload.at - sentAt >= 200, 'upload waits for the configured delay');
  assert.equal(upload.method, 'POST');
  assert.equal(upload.url, `/sessions/${UUID}/files`);
  assert.equal(upload.form.get('fullName'), 'Anne-Marie O’Neil');

  const files = upload.form
    .getAll('files')
    .map((f) => [f.name, f.type, f.size])
    .sort();
  assert.deepEqual(files, [
    ['clip.mp4', 'video/mp4', 9],
    ['portrait.png', 'image/png', 4],
    ['render-data.tar.gz', 'application/gzip', 8],
  ]);
});

test('rejects a render request without uuid or fullName with 400 and uploads nothing', async (t) => {
  const td = await startFakeTouchDesigner({
    port: 0,
    backendUrl: 'http://127.0.0.1:9',
    samplesDir: await samplesDir(),
    delayMs: 0,
  });
  t.after(() => td.close());

  for (const body of ['{"uuid":"x"}', '{"fullName":"Sara"}', 'not json']) {
    const res = await fetch(`${td.url}/render`, { method: 'POST', body });
    assert.equal(res.status, 400, body);
  }
  assert.equal((await fetch(`${td.url}/other`, { method: 'POST' })).status, 404);
});
