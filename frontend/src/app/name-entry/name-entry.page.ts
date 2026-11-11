import { Component, computed, inject, signal } from '@angular/core';
import { Router } from '@angular/router';
import { IonContent } from '@ionic/angular';
import { switchMap } from 'rxjs';

import { KioskApi } from '../kiosk/kiosk-api';
import { newUuidV4 } from '../kiosk/uuid';

import { FULL_NAME_MAX_CHARS, checkFullName } from './full-name';

/** Page 1 (kiosk): the visitor enters their full name and taps Continue. */
@Component({
  selector: 'app-name-entry',
  templateUrl: 'name-entry.page.html',
  styleUrls: ['name-entry.page.scss'],
  imports: [IonContent],
})
export class NameEntryPage {
  private readonly api = inject(KioskApi);
  private readonly router = inject(Router);

  readonly maxChars = FULL_NAME_MAX_CHARS;
  readonly fullName = signal('');
  readonly submitting = signal(false);
  readonly failed = signal(false);
  readonly check = computed(() => checkFullName(this.fullName()));
  readonly problem = computed(() => {
    const check = this.check();
    return check.valid ? null : check.problem;
  });
  readonly canContinue = computed(() => this.check().valid && !this.submitting());

  /**
   * Ionic lifecycle hook, called every time page 1 is shown. Ionic's router outlet keeps
   * page 1 alive in its stack, so returning to it from page 2 (Done, 60 s reset) reuses this
   * instance: clear it so the next visitor never sees the previous visitor's name.
   */
  ionViewWillEnter(): void {
    this.fullName.set('');
    this.failed.set(false);
    this.submitting.set(false);
  }

  onInput(event: Event): void {
    this.fullName.set((event.target as HTMLInputElement).value);
    this.failed.set(false);
  }

  submit(event: Event): void {
    event.preventDefault();
    const check = this.check();
    if (!check.valid || this.submitting()) return;

    const uuid = newUuidV4();
    this.submitting.set(true);
    this.failed.set(false);
    // Registration strictly first; the render request is only sent once it succeeded.
    this.api
      .registerSession(uuid, check.name)
      .pipe(switchMap(() => this.api.requestRender(uuid, check.name)))
      .subscribe({
        next: () => {
          this.submitting.set(false);
          void this.router.navigate(['/waiting', uuid]);
        },
        // Any failure of either call (network, 4xx, 5xx): stay on page 1 with the name kept so the
        // visitor can retry. After a failed render the orphan pending session is left to expire.
        error: () => {
          this.submitting.set(false);
          this.failed.set(true);
        },
      });
  }
}
