import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import type { Provider } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';

import { routes } from '../app.routes';

const UUID = '3f2b8c1e-9a4d-4e7b-8c2a-1d5e6f7a8b9c';
const SESSION_URL = `/public/sessions/${UUID}`;
const FILES_URL = `/public/sessions/${UUID}/files`;

const READY = {
  fullName: 'Sara Ahmed',
  status: 'ready',
  files: [
    { name: 'portrait.png', contentType: 'image/png', size: 524_288 },
    { name: 'clip.mp4', contentType: 'video/mp4', size: 12_582_912 },
    { name: 'render data.tar.gz', contentType: 'application/gzip', size: 1_572_864 },
  ],
};

describe('Page 3 — download page, ready', () => {
  let harness: RouterTestingHarness;
  let http: HttpTestingController;

  async function open(providers: Provider[] = []): Promise<void> {
    TestBed.configureTestingModule({
      providers: [
        provideHttpClient(),
        provideHttpClientTesting(),
        provideRouter(routes, withComponentInputBinding()),
        ...providers,
      ],
    });
    http = TestBed.inject(HttpTestingController);
    harness = await RouterTestingHarness.create(`/s/${UUID}`);
  }

  function answer(body: object = READY): void {
    http.expectOne({ method: 'GET', url: SESSION_URL }).flush(body);
    harness.detectChanges();
  }

  afterEach(() => http.verify());

  const screen = () => harness.routeNativeElement as HTMLElement;
  const text = () => screen().textContent!.replace(/\s+/g, ' ');

  it('greets the visitor by name', async () => {
    await open();
    answer();

    expect(text()).toContain('Hi Sara Ahmed, here are your files');
  });

  const cards = () => [...screen().querySelectorAll<HTMLElement>('.file-card')];

  it('previews displayable images and MP4/WebM videos inline, and shows an icon, name and size otherwise', async () => {
    await open();
    answer({
      ...READY,
      files: [
        { name: 'portrait.png', contentType: 'image/png', size: 524_288 },
        { name: 'photo.jpg', contentType: 'image/jpeg', size: 2_000 },
        { name: 'clip.mp4', contentType: 'video/mp4', size: 12_582_912 },
        { name: 'loop.webm', contentType: 'video/webm', size: 900 },
        { name: 'render data.tar.gz', contentType: 'application/gzip', size: 1_572_864 },
        { name: 'scan.tiff', contentType: 'image/tiff', size: 3_221_225_472 },
        { name: 'take.mov', contentType: 'video/quicktime', size: 512 },
      ],
    });

    const [png, jpg, mp4, webm, tarball, tiff, mov] = cards();
    expect(cards()).toHaveLength(7);

    expect(png.querySelector('img')!.getAttribute('src')).toBe(`${FILES_URL}/portrait.png`);
    expect(jpg.querySelector('img')!.getAttribute('src')).toBe(`${FILES_URL}/photo.jpg`);
    for (const [card, name] of [
      [mp4, 'clip.mp4'],
      [webm, 'loop.webm'],
    ] as const) {
      const video = card.querySelector('video')!;
      expect(video.getAttribute('src')).toMatch(new RegExp(`^${FILES_URL}/${name.replace('.', '\\.')}(#|$)`));
      expect(video.hasAttribute('controls')).toBe(true);
      expect(video.hasAttribute('playsinline')).toBe(true); // inline on iOS, not fullscreen
    }
    for (const card of [png, jpg, mp4, webm]) {
      expect(card.querySelector('.file-icon')).toBeNull();
    }

    const iconCards: [HTMLElement, string, string][] = [
      [tarball, 'render data.tar.gz', '1.5 MB'],
      [tiff, 'scan.tiff', '3 GB'],
      [mov, 'take.mov', '512 B'],
    ];
    for (const [card, name, size] of iconCards) {
      expect(card.querySelector('img, video')).toBeNull();
      expect(card.querySelector('.file-icon')).not.toBeNull();
      expect(card.textContent).toContain(name);
      expect(card.textContent).toContain(size);
    }
  });

  const button = (card: HTMLElement, label: string) =>
    [...card.querySelectorAll<HTMLElement>('a, button')].find((b) => b.textContent?.trim() === label);

  it('offers a Download link per file that asks the backend for an attachment', async () => {
    await open();
    answer();

    const hrefs = cards().map((card) => {
      const link = button(card, 'Download') as HTMLAnchorElement;
      expect(link.hasAttribute('download')).toBe(true);
      return link.getAttribute('href');
    });
    expect(hrefs).toEqual([
      `${FILES_URL}/portrait.png?download=1`,
      `${FILES_URL}/clip.mp4?download=1`,
      `${FILES_URL}/render%20data.tar.gz?download=1`,
    ]);
  });

  it('has no "download all" or ZIP option', async () => {
    await open();
    answer();

    expect(text()).not.toMatch(/download all|zip/i);
    expect(screen().querySelectorAll('a[href*="download=1"]')).toHaveLength(3);
  });
});
