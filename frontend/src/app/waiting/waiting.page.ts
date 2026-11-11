import { HttpErrorResponse } from '@angular/common/http';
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
/** How long the operator holds the hidden top-left corner to bring up "Cancel and restart?". */
export const LONG_PRESS_MS = 3000;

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

  /** The operator's "Cancel and restart?" confirmation is showing. */
  readonly confirmingCancel = signal(false);
  readonly cancelling = signal(false);
  readonly cancelFailed = signal(false);

  private timer: ReturnType<typeof setTimeout> | undefined;
  private longPressTimer: ReturnType<typeof setTimeout> | undefined;
  private destroyed = false;

  constructor() {
    inject(DestroyRef).onDestroy(() => {
      this.destroyed = true;
      clearTimeout(this.timer);
      clearTimeout(this.longPressTimer);
    });
  }

  /** Operator corner: a press held for `LONG_PRESS_MS` opens the cancel confirmation. */
  pressStart(event: Event): void {
    event.preventDefault(); // no iOS text selection / callout on a long touch
    clearTimeout(this.longPressTimer);
    this.longPressTimer = setTimeout(() => this.confirmingCancel.set(true), LONG_PRESS_MS);
  }

  /** "Cancel and restart": cancels the session on the backend, then back to page 1. */
  confirmCancel(): void {
    if (this.cancelling()) return;
    this.cancelling.set(true);
    this.cancelFailed.set(false);
    this.api.cancelSession(this.uuid()).subscribe({
      next: () => this.done(),
      error: (err: unknown) => {
        // 409 (already ready/cancelled) or 404 (gone): nothing left to cancel, so restart anyway.
        if (err instanceof HttpErrorResponse && (err.status === 409 || err.status === 404)) {
          this.done();
          return;
        }
        this.cancelling.set(false);
        this.cancelFailed.set(true);
      },
    });
  }

  dismissCancel(): void {
    this.confirmingCancel.set(false);
    this.cancelFailed.set(false);
  }

  /** Releasing (or sliding off) the corner before the threshold does nothing. */
  pressEnd(): void {
    clearTimeout(this.longPressTimer);
  }

  ngOnInit(): void {
    this.schedulePoll();
  }

  done(): void {
    clearTimeout(this.timer);
    void this.router.navigateByUrl('/');
  }

  /**
   * Polls until `ready`, with no automatic timeout (the operator cancels a stuck session).
   * A session that was cancelled (e.g. from another tab) or no longer exists (404) has
   * nothing left to wait for, so the kiosk goes back to page 1.
   */
  private schedulePoll(): void {
    if (this.destroyed) return;
    this.timer = setTimeout(() => {
      this.api.sessionStatus(this.uuid()).subscribe({
        next: ({ status }) => {
          if (status === 'ready') this.showQr();
          else if (status === 'cancelled') this.done();
          else this.schedulePoll();
        },
        error: (err: unknown) => {
          if (err instanceof HttpErrorResponse && err.status === 404) {
            this.done();
            return;
          }
          // A failed poll (network blip, backend restart) is retried on the next tick.
          this.schedulePoll();
        },
      });
    }, POLL_INTERVAL_MS);
  }

  private showQr(): void {
    if (this.destroyed) return;
    this.ready.set(true);
    this.timer = setTimeout(() => this.done(), QR_TIMEOUT_MS);
  }
}
