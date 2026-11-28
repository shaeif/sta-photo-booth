#!/usr/bin/env python3
"""Dev-only live view of what reaches the STA stack.

    python3 dev/request-viewer/server.py [--bind 192.168.10.94] [--port 18900] [--project sta-dev]

or as the Compose service `request-viewer` (profile `monitor`; see docker-compose.yml).

Open http://<bind>:<port>/. Shows:
  * Sessions, from MongoDB: name, status (pending -> ready when TouchDesigner's upload
    lands; the backend doesn't log uploads), files, age.
  * Requests: Caddy's access log (kiosk, render, download page, downloads), plus the
    backend's and the fake TouchDesigner's log lines.

Read-only. It shows visitor names and client IPs to anyone who can reach the port, so
bind it to a LAN/loopback address, never a public one. Python 3 stdlib + docker CLI.
"""
import argparse
import collections
import json
import re
import subprocess
import threading
import time
from http.server import BaseHTTPRequestHandler, ThreadingHTTPServer

MAX_EVENTS = 2000
ANSI = re.compile(r'\x1b\[[0-9;]*m')

events = collections.deque(maxlen=MAX_EVENTS)
events_lock = threading.Lock()
next_id = 0
sessions_cache = {'at': 0.0, 'data': []}


def add_event(ev):
    global next_id
    with events_lock:
        next_id += 1
        ev['id'] = next_id
        events.append(ev)


def follow(project, service, since):
    """Tail one service's logs forever (restarts if docker logs exits)."""
    while True:
        proc = subprocess.Popen(
            ['docker', 'logs', '-f', '--since', since, f'{project}-{service}-1'],
            stdout=subprocess.PIPE, stderr=subprocess.STDOUT, text=True, bufsize=1)
        for line in proc.stdout:
            line = ANSI.sub('', line.rstrip('\n'))
            if not line:
                continue
            if service == 'caddy':
                ev = caddy_event(line)
                if ev:
                    add_event(ev)
            else:
                add_event({'ts': time.time(), 'source': service, 'text': line})
        proc.wait()
        since = '1s'
        time.sleep(2)


def caddy_event(line):
    try:
        j = json.loads(line)
    except ValueError:
        return None
    if j.get('logger') != 'http.log.access':
        return None
    req = j.get('request', {})
    return {
        'ts': j.get('ts', time.time()),
        'source': 'caddy',
        'status': j.get('status'),
        'method': req.get('method'),
        'host': req.get('host'),
        'uri': req.get('uri'),
        'client': req.get('client_ip') or req.get('remote_ip'),
        'ua': (req.get('headers', {}).get('User-Agent') or [''])[0],
        'ms': round(j.get('duration', 0) * 1000, 1),
        'size': j.get('size'),
    }


def load_sessions(project):
    if time.time() - sessions_cache['at'] < 2:
        return sessions_cache['data']
    script = ('EJSON.stringify(db.sessions.find({}, {_id: 0}).sort({createdAt: -1})'
              '.limit(100).toArray(), {relaxed: true})')
    try:
        out = subprocess.run(
            ['docker', 'exec', f'{project}-mongodb-1', 'mongosh', 'sta', '--quiet', '--eval', script],
            capture_output=True, text=True, timeout=10).stdout
        data = json.loads(out)
    except (subprocess.SubprocessError, ValueError):
        data = sessions_cache['data']
    sessions_cache.update(at=time.time(), data=data)
    return data


class Handler(BaseHTTPRequestHandler):
    project = 'sta-dev'

    def _send(self, code, body, ctype):
        data = body.encode() if isinstance(body, str) else body
        self.send_response(code)
        self.send_header('Content-Type', ctype)
        self.send_header('Cache-Control', 'no-store')
        self.send_header('Content-Length', str(len(data)))
        self.end_headers()
        self.wfile.write(data)

    def do_GET(self):
        path, _, query = self.path.partition('?')
        if path == '/':
            return self._send(200, PAGE, 'text/html; charset=utf-8')
        if path == '/events':
            after = int(dict(p.split('=', 1) for p in query.split('&') if '=' in p).get('after', 0) or 0)
            with events_lock:
                out = [e for e in events if e['id'] > after]
            return self._send(200, json.dumps(out), 'application/json')
        if path == '/sessions':
            return self._send(200, json.dumps(load_sessions(self.project)), 'application/json')
        self._send(404, 'not found', 'text/plain')

    def log_message(self, *args):
        pass


PAGE = r"""<!doctype html>
<html lang="en"><head><meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>STA requests</title>
<style>
:root { --bg:#f6f7f9; --card:#fff; --fg:#1b1f24; --mut:#667085; --line:#e4e7ec;
  --ok:#067647; --okbg:#ecfdf3; --warn:#b54708; --warnbg:#fffaeb; --err:#b42318; --errbg:#fef3f2;
  --info:#175cd3; --infobg:#eff8ff; }
@media (prefers-color-scheme: dark) { :root { --bg:#0f1115; --card:#171a21; --fg:#e6e8eb; --mut:#98a2b3;
  --line:#2a2f3a; --okbg:#0b2a1c; --ok:#6ce9a6; --warnbg:#2e1f0a; --warn:#fdb022; --errbg:#2d0f0d;
  --err:#fda29b; --infobg:#0d2140; --info:#84caff; } }
* { box-sizing:border-box; }
body { margin:0; background:var(--bg); color:var(--fg); font:14px/1.45 system-ui, sans-serif; }
header { position:sticky; top:0; z-index:2; background:var(--bg); border-bottom:1px solid var(--line);
  padding:12px 16px; display:flex; flex-wrap:wrap; gap:12px; align-items:center; }
h1 { font-size:16px; margin:0 12px 0 0; }
h2 { font-size:13px; text-transform:uppercase; letter-spacing:.04em; color:var(--mut); margin:20px 16px 8px; }
label { color:var(--mut); display:flex; gap:6px; align-items:center; }
input[type=search] { padding:6px 10px; border:1px solid var(--line); border-radius:8px; background:var(--card);
  color:var(--fg); min-width:200px; }
.dot { width:8px; height:8px; border-radius:50%; background:var(--ok); display:inline-block; }
.dot.off { background:var(--err); }
.wrap { margin:0 16px; background:var(--card); border:1px solid var(--line); border-radius:12px; overflow-x:auto; }
table { width:100%; border-collapse:collapse; font-variant-numeric:tabular-nums; }
th, td { text-align:left; padding:7px 10px; border-bottom:1px solid var(--line); vertical-align:top; white-space:nowrap; }
th { font-weight:600; color:var(--mut); font-size:12px; }
tr:last-child td { border-bottom:0; }
td.wide { white-space:normal; word-break:break-all; }
.mono { font-family:ui-monospace, SFMono-Regular, Menlo, monospace; font-size:12.5px; }
.pill { display:inline-block; padding:1px 8px; border-radius:999px; font-size:12px; font-weight:600; }
.s2 { color:var(--ok); background:var(--okbg); } .s3 { color:var(--info); background:var(--infobg); }
.s4 { color:var(--warn); background:var(--warnbg); } .s5 { color:var(--err); background:var(--errbg); }
.pending { color:var(--warn); background:var(--warnbg); } .ready { color:var(--ok); background:var(--okbg); }
.cancelled { color:var(--mut); background:var(--line); }
.src { color:var(--mut); }
.new { animation: flash 1.2s ease-out; }
@keyframes flash { from { background:var(--infobg); } to { background:transparent; } }
.empty { padding:16px; color:var(--mut); }
</style></head><body>
<header>
  <h1>STA requests</h1>
  <span title="live updates"><span id="dot" class="dot"></span></span>
  <input id="q" type="search" placeholder="Filter (path, IP, uuid, name…)">
  <label><input id="assets" type="checkbox"> show static files</label>
  <label><input id="logs" type="checkbox" checked> show service logs</label>
  <label><input id="pause" type="checkbox"> pause</label>
</header>

<h2>Sessions</h2>
<div class="wrap"><table><thead><tr><th>Created</th><th>Name</th><th>Status</th><th>Files</th><th>UUID</th></tr></thead>
<tbody id="sessions"><tr><td class="empty" colspan="5">Loading…</td></tr></tbody></table></div>

<h2>Requests <span id="count" class="src"></span></h2>
<div class="wrap"><table><thead><tr><th>Time</th><th>Source</th><th>Status</th><th>Request</th><th>Client</th><th>ms</th></tr></thead>
<tbody id="events"></tbody></table></div>
<p style="height:24px"></p>

<script>
const $ = (id) => document.getElementById(id);
let after = 0, all = [];
const esc = (s) => String(s ?? '').replace(/[&<>"]/g, (c) => ({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;'}[c]));
const time = (ts) => new Date(ts * 1000).toLocaleTimeString();
const isAsset = (e) => e.source === 'caddy' && /\.(js|css|png|svg|ico|woff2?|map|webmanifest)(\?|$)/.test(e.uri || '')
  && !(e.uri || '').startsWith('/public/');
const ago = (d) => { const s = (Date.now() - new Date(d)) / 1000;
  return s < 60 ? Math.floor(s) + 's ago' : s < 3600 ? Math.floor(s/60) + 'm ago' : s < 86400 ? Math.floor(s/3600) + 'h ago' : new Date(d).toLocaleString(); };
const size = (n) => n < 1024 ? n + ' B' : n < 1048576 ? (n/1024).toFixed(0) + ' KB' : (n/1048576).toFixed(1) + ' MB';

function row(e, fresh) {
  const cls = fresh ? ' class="new"' : '';
  if (e.source !== 'caddy')
    return `<tr${cls}><td class="mono">${time(e.ts)}</td><td class="src">${esc(e.source)}</td><td></td>
      <td class="wide mono" colspan="3">${esc(e.text)}</td></tr>`;
  const k = 's' + String(e.status)[0];
  return `<tr${cls}><td class="mono">${time(e.ts)}</td><td class="src">caddy</td>
    <td><span class="pill ${k}">${e.status}</span></td>
    <td class="wide mono"><b>${esc(e.method)}</b> ${esc(e.uri)}</td>
    <td class="mono" title="${esc(e.ua)}">${esc(e.client)}</td><td class="mono">${e.ms}</td></tr>`;
}

function render(freshFrom) {
  const q = $('q').value.toLowerCase();
  const shown = all.filter((e) => ($('assets').checked || !isAsset(e)) && ($('logs').checked || e.source === 'caddy')
    && (!q || JSON.stringify(e).toLowerCase().includes(q))).slice(-500).reverse();
  $('events').innerHTML = shown.map((e) => row(e, e.id > freshFrom)).join('')
    || '<tr><td class="empty" colspan="6">No requests yet.</td></tr>';
  $('count').textContent = `(${shown.length} shown)`;
}

async function pollEvents() {
  if ($('pause').checked) return;
  const r = await fetch('/events?after=' + after);
  const evs = await r.json();
  if (!evs.length) return;
  const fresh = after; after = evs[evs.length - 1].id;
  all = all.concat(evs).slice(-2000);
  render(fresh === 0 ? Infinity : fresh);
}

async function pollSessions() {
  const r = await fetch('/sessions');
  const ss = await r.json();
  const q = $('q').value.toLowerCase();
  $('sessions').innerHTML = ss.filter((s) => !q || JSON.stringify(s).toLowerCase().includes(q)).map((s) => `<tr>
    <td>${ago(s.createdAt?.$date ?? s.createdAt)}</td><td>${esc(s.fullName)}</td>
    <td><span class="pill ${esc(s.status)}">${esc(s.status)}</span></td>
    <td class="wide">${(s.files || []).map((f) => `${esc(f.name)} <span class="src">${size(f.size)}</span>`).join('<br>') || '<span class="src">—</span>'}</td>
    <td class="mono"><a href="#" onclick="$('q').value='${esc(s.uuid)}';render(Infinity);return false">${esc(s.uuid)}</a></td></tr>`).join('')
    || '<tr><td class="empty" colspan="5">No sessions.</td></tr>';
}

async function tick() {
  try { await Promise.all([pollEvents(), pollSessions()]); $('dot').classList.remove('off'); }
  catch { $('dot').classList.add('off'); }
}
['q', 'assets', 'logs'].forEach((id) => $(id).addEventListener('input', () => { render(Infinity); pollSessions(); }));
tick(); setInterval(tick, 2000);
</script></body></html>
"""


def own_project():
    """The Compose project of the container this runs in (None outside one)."""
    try:
        host = open('/etc/hostname').read().strip()
        out = subprocess.run(
            ['docker', 'inspect', '-f', '{{index .Config.Labels "com.docker.compose.project"}}', host],
            capture_output=True, text=True, timeout=10)
        return out.stdout.strip() or None if out.returncode == 0 else None
    except (OSError, subprocess.SubprocessError):
        return None


def main():
    ap = argparse.ArgumentParser()
    ap.add_argument('--bind', default='127.0.0.1')
    ap.add_argument('--port', type=int, default=18900)
    ap.add_argument('--project', help='Compose project name (default: own container\'s, else sta-dev)')
    ap.add_argument('--since', default='24h', help='how much log history to load at start')
    a = ap.parse_args()
    a.project = a.project or own_project() or 'sta-dev'
    Handler.project = a.project
    for svc in ('caddy', 'backend', 'fake-touchdesigner'):
        threading.Thread(target=follow, args=(a.project, svc, a.since), daemon=True).start()
    print(f'STA request viewer for project {a.project} on http://{a.bind}:{a.port}/')
    ThreadingHTTPServer((a.bind, a.port), Handler).serve_forever()


if __name__ == '__main__':
    main()
