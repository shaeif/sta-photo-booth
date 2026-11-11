# TouchDesigner integration — notes for the TouchDesigner developer

The kiosk (an iPad web app) asks TouchDesigner to render personalised media for one
visitor, then waits until TouchDesigner has uploaded the results to our backend. Two HTTP
calls connect TouchDesigner to the rest of the system: one **into** TouchDesigner and one
**out of** it. Everything runs over the venue VPN; nothing on the TouchDesigner machine
needs to be reachable from the internet, and there is no authentication token.

```
iPad ──POST /td/render──▶ Caddy ──POST /render──▶ TouchDesigner
                                                       │ (renders)
TouchDesigner ──POST /sessions/{uuid}/files──▶ Backend (VPN address)
```

## 1. Render request (you implement this)

`POST /render` on TouchDesigner's VPN address (we configure it as `TD_BASE_URL`, e.g.
`http://10.0.0.20:9980`). The request comes from our Caddy proxy, not from the browser,
so **no CORS headers are needed**.

Request body (JSON, `Content-Type: application/json`):

```json
{ "uuid": "3f2b8c1e-4d5a-4b6c-8d7e-9f0a1b2c3d4e", "fullName": "Anne-Marie O’Neil" }
```

- `uuid` — the session id (UUID v4, lower case). Use it in the upload URL below.
- `fullName` — the visitor's name, already validated and trimmed: **1–60 characters**,
  letters of any script (Latin, Arabic, Chinese, …), combining marks, spaces, hyphens and
  apostrophes (`'` or the typographic `’`). If you draw the name into the media, make sure
  60 characters and non-Latin scripts fit and render correctly.

Response: **`202 Accepted` immediately**, before rendering starts; the body is ignored.
Render asynchronously afterwards. Any other status, or no answer, makes the kiosk show
"Something went wrong, please try again" and the visitor retries with a new session —
so reply quickly (a few seconds at most). Answer `400` if the body is malformed.

## 2. Upload (you call this when rendering is done)

`POST http://{backend VPN address}/sessions/{uuid}/files` — directly to the backend over
the VPN, **not** through the public domain. (We will give you the backend's VPN address
and port.)

A **single** `multipart/form-data` request containing everything for the session:

- one text field `fullName` — the name you received in the render request;
- one or more file parts (we use the part name `files`), each with a filename and a
  content type. Any file type is accepted. A part without a filename counts as a form
  field and is ignored, so make sure every file part has one.

Example with curl:

```sh
curl -X POST "http://10.0.0.5:8080/sessions/$UUID/files" \
  -F "fullName=Anne-Marie O’Neil" \
  -F "files=@portrait.png;type=image/png" \
  -F "files=@clip.mp4;type=video/mp4"
```

The session becomes ready (the kiosk shows the visitor's QR code) only once the whole
request has been stored. Responses:

| Status | Meaning | What to do |
|---|---|---|
| 200 | Stored; the visitor can download the files | — |
| 400 | Not `multipart/form-data`, malformed, or no file parts | Fix the request |
| 404 | Unknown session (wrong UUID, or older than 30 days) | Log; don't retry |
| 409 | Session is not waiting for files: it was cancelled by the operator, or already uploaded | Log; don't retry |
| 413 | Too large: more than 2 GB in total or more than 50 files (configurable) | Log; reduce output |
| 5xx / network error | Nothing was kept; the session is still waiting | Retry the whole upload |

Error responses carry a JSON body `{"error": "..."}` worth logging.

Operator cancellations are **not** sent to TouchDesigner; you'll simply get a 409 when
uploading for a cancelled session.

## 3. Media format

- **Videos: export H.264 MP4** (AAC audio if any; `yuv420p`, "fast start"/moov atom at the
  front if your exporter offers it). Visitors watch and save files on their phones — HAP,
  ProRes and other TouchDesigner-friendly codecs will **not** play on iOS/Android. Files
  are served exactly as uploaded; we don't transcode.
- **Images:** PNG or JPEG preview inline on phones. Other file types are offered as a
  plain download.
- File names are sanitised and made unique per session, so any name is fine.

## Trying it without the installation

`dev/fake-touchdesigner/` is a stand-in that implements exactly this contract (202, then
one multipart upload of a PNG, an H.264 MP4 and a `.tar.gz` after `FAKE_TD_DELAY_MS`). Its
`server.mjs` is a compact reference for both calls.
