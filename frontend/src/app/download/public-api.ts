import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import type { Observable } from 'rxjs';

export interface PublicFile {
  name: string;
  contentType: string;
  size: number;
}

/** `GET /public/sessions/{uuid}` for a `ready` session (ticket 06 adds `pending`). */
export interface ReadySession {
  fullName: string;
  status: 'ready';
  files: PublicFile[];
}

/** Read-only calls made by the download page (`/public/*`, open to everyone via Caddy). */
@Injectable({ providedIn: 'root' })
export class PublicApi {
  private readonly http = inject(HttpClient);

  session(uuid: string): Observable<ReadySession> {
    return this.http.get<ReadySession>(`/public/sessions/${encodeURIComponent(uuid)}`);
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
