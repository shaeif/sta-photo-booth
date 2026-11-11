import { HttpClient } from '@angular/common/http';
import type { OnInit } from '@angular/core';
import { Component, inject, signal } from '@angular/core';
import { IonContent } from '@ionic/angular';

type BackendState = 'checking' | 'ok' | 'unavailable';

interface HealthResponse {
  status: string;
}

/** Walking-skeleton placeholder: shows whether the backend is reachable (same origin, via Caddy). */
@Component({
  selector: 'app-home',
  templateUrl: 'home.page.html',
  styleUrls: ['home.page.scss'],
  imports: [IonContent],
})
export class HomePage implements OnInit {
  private readonly http = inject(HttpClient);

  readonly backend = signal<BackendState>('checking');

  ngOnInit(): void {
    this.http.get<HealthResponse>('/api/health').subscribe({
      next: (res) => this.backend.set(res.status === 'ok' ? 'ok' : 'unavailable'),
      error: () => this.backend.set('unavailable'),
    });
  }
}
