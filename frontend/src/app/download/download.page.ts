import { Component, type OnInit, inject, input, signal } from '@angular/core';
import { IonContent } from '@ionic/angular';

import { PublicApi, type ReadySession } from './public-api';

/**
 * What page 3 is showing. Ticket 06 adds `pending` (re-check every 5 s) and
 * `not-found` (expired or unknown link) alongside these.
 */
export type DownloadView = { kind: 'loading' } | { kind: 'ready'; session: ReadySession };

/** Page 3 (visitor's phone, public): greeting and one card per file. */
@Component({
  selector: 'app-download',
  templateUrl: 'download.page.html',
  styleUrls: ['download.page.scss'],
  imports: [IonContent],
})
export class DownloadPage implements OnInit {
  private readonly api = inject(PublicApi);

  /** Session UUID from the route (`/s/:uuid`). */
  readonly uuid = input.required<string>();

  readonly view = signal<DownloadView>({ kind: 'loading' });

  ngOnInit(): void {
    this.api.session(this.uuid()).subscribe((session) => this.view.set({ kind: 'ready', session }));
  }
}
