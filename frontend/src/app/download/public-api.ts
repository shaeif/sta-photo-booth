import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import type { Observable } from 'rxjs';

export interface PublicFile {
  name: string;
  contentType: string;
  size: number;
}

/** `GET /public/sessions/{uuid}` for a `ready` session. */
export interface ReadySession {
  fullName: string;
  status: 'ready';
  files: PublicFile[];
  /** When the files are deleted (RFC 3339, UTC): 72 hours after the upload by default. */
  expiresAt: string;
}

/** `GET /public/sessions/{uuid}` while files are being created: no name, no files. */
export interface PendingSession {
  status: 'pending';
}

/** Unknown, expired and cancelled sessions are a 404 instead. */
export type PublicSession = ReadySession | PendingSession;

/** Read-only calls made by the download page (`/public/*`, open to everyone via Caddy). */
@Injectable({ providedIn: 'root' })
export class PublicApi {
  private readonly http = inject(HttpClient);

  session(uuid: string): Observable<PublicSession> {
    return this.http.get<PublicSession>(`/public/sessions/${encodeURIComponent(uuid)}`);
  }

  /** The file itself, e.g. to hand it to the share sheet. */
  fileBlob(uuid: string, name: string): Observable<Blob> {
    return this.http.get(fileUrl(uuid, name), { responseType: 'blob' });
  }
}

/** URL of one file; `download` makes the backend send `Content-Disposition: attachment`. */
export function fileUrl(uuid: string, name: string, options: { download?: boolean } = {}): string {
  const url = `/public/sessions/${encodeURIComponent(uuid)}/files/${encodeURIComponent(name)}`;
  return options.download ? `${url}?download=1` : url;
}
