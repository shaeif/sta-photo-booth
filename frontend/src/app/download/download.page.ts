import { Component, type OnInit, computed, inject, input, signal } from '@angular/core';
import { IonContent } from '@ionic/angular';

import { type Preview, formatSize, previewFor } from './file-kind';
import { type PublicFile, PublicApi, type ReadySession, fileUrl } from './public-api';

/**
 * What page 3 is showing. Ticket 06 adds `pending` (re-check every 5 s) and
 * `not-found` (expired or unknown link) alongside these.
 */
export type DownloadView = { kind: 'loading' } | { kind: 'ready'; session: ReadySession };

/** Everything one file card needs. */
export interface FileCard {
  file: PublicFile;
  preview: Preview;
  /** Inline URL, for previews. */
  url: string;
  /** Same file with `Content-Disposition: attachment`. */
  downloadUrl: string;
  size: string;
}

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

  readonly cards = computed<FileCard[]>(() => {
    const view = this.view();
    if (view.kind !== 'ready') return [];
    return view.session.files.map((file) => ({
      file,
      preview: previewFor(file.contentType),
      url: fileUrl(this.uuid(), file.name),
      downloadUrl: fileUrl(this.uuid(), file.name, { download: true }),
      size: formatSize(file.size),
    }));
  });

  ngOnInit(): void {
    this.api.session(this.uuid()).subscribe((session) => this.view.set({ kind: 'ready', session }));
  }
}
