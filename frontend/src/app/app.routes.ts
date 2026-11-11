import type { Routes } from '@angular/router';

import { DownloadPage } from './download/download.page';
import { NameEntryPage } from './name-entry/name-entry.page';
import { WaitingPage } from './waiting/waiting.page';

// Kiosk pages are loaded eagerly: the app is tiny, and it lets component tests
// drive navigation with fakeAsync (lazy imports resolve outside the fake clock).
export const routes: Routes = [
  { path: '', component: NameEntryPage, pathMatch: 'full' },
  { path: 'waiting/:uuid', component: WaitingPage },
  // Page 3: the visitor's download page, opened from the QR code (public).
  { path: 's/:uuid', component: DownloadPage },
  { path: '**', redirectTo: '' },
];
