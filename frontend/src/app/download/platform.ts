import { InjectionToken } from '@angular/core';

/**
 * Whether the page runs on Android. Android's share sheet usually has no "save to
 * gallery" action, but a plain download lands in the gallery's Download album, so
 * Android gets a download where other phones get the share sheet. Tests provide a value.
 */
export const IS_ANDROID = new InjectionToken<boolean>('IS_ANDROID', {
  providedIn: 'root',
  factory: () => /Android/i.test(globalThis.navigator?.userAgent ?? ''),
});
