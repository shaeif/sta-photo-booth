import { InjectionToken } from '@angular/core';

/**
 * Origin of the public download page (`https://{SITE_DOMAIN}`), used to build QR links.
 *
 * The kiosk loads the web app from the same Caddy site that serves page 3, so in production
 * the page's own origin *is* `https://{SITE_DOMAIN}`. Using it (rather than baking the domain
 * into the static build) keeps one build valid for any venue, and makes local stacks produce
 * links that actually open (e.g. `http://localhost:18080`).
 */
export const PUBLIC_ORIGIN = new InjectionToken<string>('PUBLIC_ORIGIN', {
  providedIn: 'root',
  factory: () => window.location.origin,
});
