import { HttpClient } from '@angular/common/http';
import { Injectable, inject } from '@angular/core';
import type { Observable } from 'rxjs';

export type SessionStatus = 'pending' | 'ready' | 'cancelled';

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
}
