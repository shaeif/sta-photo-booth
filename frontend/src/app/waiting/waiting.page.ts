import { Component, DestroyRef, type OnInit, computed, inject, input, signal } from '@angular/core';
import { Router } from '@angular/router';
import { IonContent } from '@ionic/angular';

import { KioskApi } from '../kiosk/kiosk-api';
import { PUBLIC_ORIGIN } from '../kiosk/public-origin';

import { qrModules } from './qr';

/** How often page 2 asks whether the session's files have arrived. */
export const POLL_INTERVAL_MS = 2000;
/** How long the QR code stays up without interaction before the kiosk resets. */
export const QR_TIMEOUT_MS = 60_000;

/** Quiet zone around the QR code, in modules (the QR spec asks for 4). */
const QR_MARGIN = 4;

/**
 * Page 2 (kiosk): loading screen while TouchDesigner renders the session's media,
 * then the QR code for the download page once the files are uploaded.
 */
@Component({
  selector: 'app-waiting',
  templateUrl: 'waiting.page.html',
  styleUrls: ['waiting.page.scss'],
  imports: [IonContent],
})
export class WaitingPage implements OnInit {
  private readonly api = inject(KioskApi);
  private readonly router = inject(Router);
  private readonly publicOrigin = inject(PUBLIC_ORIGIN);

  /** Session UUID from the route (`/waiting/:uuid`). */
  readonly uuid = input.required<string>();

  readonly ready = signal(false);
  readonly downloadUrl = computed(() => `${this.publicOrigin}/s/${this.uuid()}`);
  readonly qr = computed(() => {
    const { size, dark } = qrModules(this.downloadUrl());
    return {
      viewBox: `0 0 ${size + 2 * QR_MARGIN} ${size + 2 * QR_MARGIN}`,
      dark: dark.map(([x, y]) => ({ x: x + QR_MARGIN, y: y + QR_MARGIN })),
    };
  });

  private timer: ReturnType<typeof setTimeout> | undefined;
  private destroyed = false;

  constructor() {
    inject(DestroyRef).onDestroy(() => {
      this.destroyed = true;
      clearTimeout(this.timer);
    });
  }

  ngOnInit(): void {
    this.schedulePoll();
  }

  done(): void {
    clearTimeout(this.timer);
    void this.router.navigateByUrl('/');
  }

  /** Polls until `ready`, with no automatic timeout (the operator cancels a stuck session). */
  private schedulePoll(): void {
    if (this.destroyed) return;
    this.timer = setTimeout(() => {
      this.api.sessionStatus(this.uuid()).subscribe({
        next: ({ status }) => (status === 'ready' ? this.showQr() : this.schedulePoll()),
        // A failed poll (network blip, backend restart) is retried on the next tick.
        error: () => this.schedulePoll(),
      });
    }, POLL_INTERVAL_MS);
  }

  private showQr(): void {
    if (this.destroyed) return;
    this.ready.set(true);
    this.timer = setTimeout(() => this.done(), QR_TIMEOUT_MS);
  }
}
