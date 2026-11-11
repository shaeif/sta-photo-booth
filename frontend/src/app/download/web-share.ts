import { InjectionToken } from '@angular/core';

/** The parts of the Web Share API the download page uses. */
export interface WebShare {
  canShare(data?: ShareData): boolean;
  share(data?: ShareData): Promise<void>;
}

/**
 * The browser's Web Share API, or `null` when it has none (or can't tell what
 * it can share). Tests provide a fake.
 */
export const WEB_SHARE = new InjectionToken<WebShare | null>('WEB_SHARE', {
  providedIn: 'root',
  factory: () => {
    const nav = globalThis.navigator as Partial<Navigator> | undefined;
    if (typeof nav?.share !== 'function' || typeof nav.canShare !== 'function') return null;
    return {
      canShare: (data) => nav.canShare!(data),
      share: (data) => nav.share!(data),
    };
  },
});

/** Whether the browser's share sheet accepts a file like this one. */
export function canShareFile(webShare: WebShare | null, name: string, contentType: string): boolean {
  if (!webShare) return false;
  try {
    return webShare.canShare({ files: [new File([], name, { type: contentType })] });
  } catch {
    return false;
  }
}
