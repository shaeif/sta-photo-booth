import { Component, computed, signal } from '@angular/core';
import { IonContent } from '@ionic/angular';

import { FULL_NAME_MAX_CHARS, checkFullName } from './full-name';

/** Page 1 (kiosk): the visitor enters their full name and taps Continue. */
@Component({
  selector: 'app-name-entry',
  templateUrl: 'name-entry.page.html',
  styleUrls: ['name-entry.page.scss'],
  imports: [IonContent],
})
export class NameEntryPage {
  readonly maxChars = FULL_NAME_MAX_CHARS;
  readonly fullName = signal('');
  readonly check = computed(() => checkFullName(this.fullName()));
  readonly canContinue = computed(() => this.check().valid);
  readonly problem = computed(() => {
    const check = this.check();
    return check.valid ? null : check.problem;
  });

  onInput(event: Event): void {
    this.fullName.set((event.target as HTMLInputElement).value);
  }
}
