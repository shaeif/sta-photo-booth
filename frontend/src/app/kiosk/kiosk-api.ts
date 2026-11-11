import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import { type Observable, map } from 'rxjs';

export type SessionStatus = 'pending' | 'ready' | 'cancelled';

/** `GET /api/kiosk/sessions/{uuid}`. */
export interface SessionStatusResponse {
  uuid: string;
  status: SessionStatus;
}

export interface RegisteredSession {
  uuid: string;
  fullName: string;
  status: SessionStatus;
}

/** Kiosk calls to the backend, same origin via Caddy (`/api/kiosk/*`). */
@Injectable({ providedIn: 'root' })
export class KioskApi {
  private readonly http = inject(HttpClient);

  registerSession(uuid: string, fullName: string): Observable<RegisteredSession> {
    return this.http.post<RegisteredSession>('/api/kiosk/sessions', { uuid, fullName });
  }

  /** Page 2 polls this until the session is `ready`. */
  sessionStatus(uuid: string): Observable<SessionStatusResponse> {
    return this.http.get<SessionStatusResponse>(`/api/kiosk/sessions/${encodeURIComponent(uuid)}`);
  }

  /** Operator cancel from page 2: `pending` → `cancelled` (409 if already ready/cancelled). */
  cancelSession(uuid: string): Observable<void> {
    return this.http.post(`/api/kiosk/sessions/${encodeURIComponent(uuid)}/cancel`, null).pipe(map(() => undefined));
  }

  /**
   * Render request: asks TouchDesigner to produce media for a registered session.
   * Same origin via Caddy (`/td/render` → `TD_BASE_URL` + `/render`), which replies 202.
   */
  requestRender(uuid: string, fullName: string): Observable<void> {
    // Read the reply as text: TouchDesigner's 202 body (if any) need not be JSON.
    return this.http.post('/td/render', { uuid, fullName }, { responseType: 'text' }).pipe(map(() => undefined));
  }
}
