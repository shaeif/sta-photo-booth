import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import type { Provider } from '@angular/core';
import { TestBed } from '@angular/core/testing';
import { provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';

import { routes } from '../app.routes';

import { formatTimeLeft } from './download.page';
import { IS_ANDROID } from './platform';
import { WEB_SHARE, type WebShare } from './web-share';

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
  expiresAt: '2099-01-01T00:00:00Z',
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

  /** Lets the Save to Photos work (promises) finish and re-renders. */
  async function settle(): Promise<void> {
    await new Promise((resolve) => setTimeout(resolve));
    harness.detectChanges();
  }

  const screen = () => harness.routeNativeElement as HTMLElement;
  const text = () => screen().textContent!.replace(/\s+/g, ' ');

  it('greets the visitor by name', async () => {
    await open();
    answer();

    expect(text()).toContain('Hi Sara Ahmed, here are your files');
  });

  const cards = () => [...screen().querySelectorAll<HTMLElement>('.file-card')];

  it('previews displayable images and MP4/WebM/MOV videos inline, and shows an icon, name and size otherwise', async () => {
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
      [mov, 'take.mov'],
    ] as const) {
      const video = card.querySelector('video')!;
      expect(video.getAttribute('src')).toMatch(new RegExp(`^${FILES_URL}/${name.replace('.', '\\.')}(#|$)`));
      expect(video.hasAttribute('controls')).toBe(true);
      expect(video.hasAttribute('playsinline')).toBe(true); // inline on iOS, not fullscreen
    }
    for (const card of [png, jpg, mp4, webm, mov]) {
      expect(card.querySelector('.file-icon')).toBeNull();
    }

    const iconCards: [HTMLElement, string, string][] = [
      [tarball, 'render data.tar.gz', '1.5 MB'],
      [tiff, 'scan.tiff', '3 GB'],
    ];
    for (const [card, name, size] of iconCards) {
      expect(card.querySelector('img, video')).toBeNull();
      expect(card.querySelector('.file-icon')).not.toBeNull();
      expect(card.textContent).toContain(name);
      expect(card.textContent).toContain(size);
    }
  });

  it("shows the file icon instead when the browser can't play a video preview", async () => {
    await open();
    answer({ ...READY, files: [{ name: 'take.mov', contentType: 'video/quicktime', size: 512 }] });
    const card = () => cards()[0];

    card().querySelector('video')!.dispatchEvent(new Event('error'));
    harness.detectChanges();

    expect(card().querySelector('video')).toBeNull();
    expect(card().querySelector('.file-icon')).not.toBeNull();
    expect(card().textContent).toContain('take.mov');
  });

  it('shows the file icon when a video loads without a picture (unsupported codec)', async () => {
    await open();
    answer({ ...READY, files: [{ name: 'take.mov', contentType: 'video/quicktime', size: 512 }] });
    const card = () => cards()[0];
    const video = card().querySelector('video')!;

    Object.defineProperty(video, 'videoWidth', { value: 0 });
    video.dispatchEvent(new Event('loadedmetadata'));
    harness.detectChanges();

    expect(card().querySelector('video')).toBeNull();
    expect(card().querySelector('.file-icon')).not.toBeNull();
  });

  it('keeps a video preview that has a picture', async () => {
    await open();
    answer({ ...READY, files: [{ name: 'take.mov', contentType: 'video/quicktime', size: 512 }] });
    const video = cards()[0].querySelector('video')!;

    Object.defineProperty(video, 'videoWidth', { value: 1080 });
    video.dispatchEvent(new Event('loadedmetadata'));
    harness.detectChanges();

    expect(cards()[0].querySelector('video')).not.toBeNull();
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

  describe('Save Image / Save Video (share sheet)', () => {
    /** A browser whose Web Share API can (or can't) share files. */
    function browserSharing(canShareFiles: boolean) {
      const share = vi.fn<WebShare['share']>().mockResolvedValue(undefined);
      const webShare: WebShare = {
        canShare: (data) => (data?.files?.length ? canShareFiles : true),
        share,
      };
      return { share, provider: { provide: WEB_SHARE, useValue: webShare } };
    }

    it('is hidden when the browser has no Web Share API', async () => {
      await open([{ provide: WEB_SHARE, useValue: null }]);
      answer();

      for (const card of cards()) expect(card.querySelector('button')).toBeNull();
    });

    it('is hidden when the browser can share links but not files', async () => {
      await open([browserSharing(false).provider]);
      answer();

      for (const card of cards()) expect(card.querySelector('button')).toBeNull();
    });

    it('replaces Download with Save Image / Save Video when the browser can share files', async () => {
      await open([browserSharing(true).provider]);
      answer();
      const [photo, video, tarball] = cards();

      for (const [card, label] of [
        [photo, 'Save Image'],
        [video, 'Save Video'],
      ] as const) {
        expect(button(card, label)).toBeDefined();
        expect(button(card, 'Download')).toBeUndefined();
      }
      // Not a photo or video: it can't go in the gallery, so it stays a download.
      expect(tarball.querySelector('button')).toBeNull();
      expect(button(tarball, 'Download')).toBeDefined();
    });

    it('shows no hint text under the buttons', async () => {
      await open([browserSharing(true).provider]);
      answer();

      expect(screen().querySelector('.share-status')).toBeNull();
    });

    it('offers Save Video for any video type, even one the page cannot preview', async () => {
      await open([browserSharing(true).provider]);
      answer({ ...READY, files: [{ name: 'take.mov', contentType: 'video/quicktime', size: 512 }] });

      expect(button(cards()[0], 'Save Video')).toBeDefined();
      expect(button(cards()[0], 'Download')).toBeUndefined();
    });

    it('falls back to a Download link when the file cannot be loaded for saving', async () => {
      await open([browserSharing(true).provider]);
      answer();
      const card = () => cards()[0];

      button(card(), 'Save Image')!.click();
      http.expectOne(`${FILES_URL}/portrait.png`).error(new ProgressEvent('error'));
      await settle();

      expect(card().textContent).toContain("Couldn't load this file");
      expect(button(card(), 'Download')).toBeDefined();
    });

    it('shares the file itself through the share sheet when the browser can share files', async () => {
      const { share, provider } = browserSharing(true);
      await open([provider]);
      answer();

      button(cards()[1], 'Save Video')!.click();
      http
        .expectOne({ method: 'GET', url: `${FILES_URL}/clip.mp4` })
        .flush(new Blob(['video bytes'], { type: 'video/mp4' }));
      await settle();

      expect(share).toHaveBeenCalledTimes(1);
      const [file] = share.mock.calls[0][0]!.files!;
      expect(file.name).toBe('clip.mp4');
      expect(file.type).toBe('video/mp4');
      expect(await file.text()).toBe('video bytes');
    });

    it('asks for a second tap when the browser refuses to share after a slow download', async () => {
      const { share, provider } = browserSharing(true);
      // Safari only allows share() shortly after a tap; fetching a big video can outlast that.
      share.mockRejectedValueOnce(new DOMException('needs a tap', 'NotAllowedError'));
      await open([provider]);
      answer();
      const card = () => cards()[1];

      button(card(), 'Save Video')!.click();
      http.expectOne(`${FILES_URL}/clip.mp4`).flush(new Blob(['video bytes'], { type: 'video/mp4' }));
      await settle();
      expect(card().textContent).toContain('tap Save Video again');

      button(card(), 'Save Video')!.click(); // no second download
      await settle();
      expect(share).toHaveBeenCalledTimes(2);
      expect(share.mock.calls[1][0]!.files![0].name).toBe('clip.mp4');
      expect(card().textContent).not.toContain('tap Save Video again');
    });
  });

  describe('on Android', () => {
    // Android's share sheet usually has no "save to gallery" action, but a download
    // lands in the gallery's Download album.
    const android = { provide: IS_ANDROID, useValue: true };
    const sharing: Provider = {
      provide: WEB_SHARE,
      useValue: { canShare: () => true, share: vi.fn() } satisfies WebShare,
    };

    it('saves photos and videos with a direct download instead of the share sheet', async () => {
      await open([android, sharing]);
      answer();
      const [photo, video, tarball] = cards();

      for (const [card, name, label] of [
        [photo, 'portrait.png', 'Save Image'],
        [video, 'clip.mp4', 'Save Video'],
      ] as const) {
        const link = button(card, label) as HTMLAnchorElement;
        expect(link.hasAttribute('download')).toBe(true);
        expect(link.getAttribute('href')).toBe(`${FILES_URL}/${name}?download=1`);
        expect(card.querySelector('button')).toBeNull();
        expect(button(card, 'Download')).toBeUndefined();
      }
      expect(button(tarball, 'Save Image')).toBeUndefined();
      expect(button(tarball, 'Download')).toBeDefined();
    });

    it('works without the Web Share API too', async () => {
      await open([android, { provide: WEB_SHARE, useValue: null }]);
      answer();

      expect(button(cards()[1], 'Save Video')).toBeDefined();
    });
  });

  it('has no "download all" or ZIP option', async () => {
    await open();
    answer();

    expect(text()).not.toMatch(/download all|zip/i);
    expect(screen().querySelectorAll('a[href*="download=1"]')).toHaveLength(3);
  });
});

// Re-checks are driven by Vitest's fake clock (see page 2's spec for why not `fakeAsync`).
describe('Page 3 — download page, not ready', () => {
  let harness: RouterTestingHarness;
  let http: HttpTestingController;

  beforeEach(async () => {
    vi.useFakeTimers();
    TestBed.configureTestingModule({
      providers: [provideHttpClient(), provideHttpClientTesting(), provideRouter(routes, withComponentInputBinding())],
    });
    http = TestBed.inject(HttpTestingController);
    harness = await RouterTestingHarness.create(`/s/${UUID}`);
  });

  afterEach(() => {
    http.verify();
    vi.useRealTimers();
  });

  const text = () => (harness.routeNativeElement as HTMLElement).textContent!.replace(/\s+/g, ' ');

  function notFound(): void {
    http
      .expectOne({ method: 'GET', url: SESSION_URL })
      .flush({ error: 'unknown session' }, { status: 404, statusText: 'Not Found' });
    harness.detectChanges();
  }

  it('says the link has expired or does not exist when the session is unknown', () => {
    notFound();

    expect(text()).toContain("This link has expired or doesn't exist");
  });

  function pending(): void {
    http.expectOne({ method: 'GET', url: SESSION_URL }).flush({ status: 'pending' });
    harness.detectChanges();
  }

  it('says the files are still being created while the session is pending', () => {
    pending();

    expect(text()).toContain('Your files are still being created…');
  });

  it('re-checks every 5 seconds while pending', async () => {
    pending();

    await vi.advanceTimersByTimeAsync(4_999);
    http.expectNone(SESSION_URL);
    await vi.advanceTimersByTimeAsync(1);
    pending();

    await vi.advanceTimersByTimeAsync(4_999);
    http.expectNone(SESSION_URL);
    await vi.advanceTimersByTimeAsync(1);
    pending();

    expect(text()).toContain('Your files are still being created…');
  });

  it('shows the files once they are ready, and stops re-checking', async () => {
    pending();

    await vi.advanceTimersByTimeAsync(5_000);
    http.expectOne({ method: 'GET', url: SESSION_URL }).flush(READY);
    harness.detectChanges();

    expect(text()).not.toContain('still being created');
    expect(text()).toContain('Hi Sara Ahmed, here are your files');
    expect((harness.routeNativeElement as HTMLElement).querySelectorAll('.file-card')).toHaveLength(3);

    await vi.advanceTimersByTimeAsync(60_000);
    http.expectNone(SESSION_URL);
  });

  it('says the link has expired if the session disappears while waiting', async () => {
    pending();

    await vi.advanceTimersByTimeAsync(5_000);
    notFound();

    expect(text()).toContain("This link has expired or doesn't exist");
    await vi.advanceTimersByTimeAsync(60_000);
    http.expectNone(SESSION_URL);
  });

  it('keeps trying after a failed check instead of giving up', async () => {
    pending();

    await vi.advanceTimersByTimeAsync(5_000);
    http.expectOne(SESSION_URL).error(new ProgressEvent('error'));
    harness.detectChanges();
    expect(text()).toContain('Your files are still being created…');

    await vi.advanceTimersByTimeAsync(5_000);
    http.expectOne(SESSION_URL).flush(READY);
    harness.detectChanges();
    expect(text()).toContain('Hi Sara Ahmed, here are your files');
  });

  it('stops re-checking when the visitor leaves the page', async () => {
    pending();

    await harness.navigateByUrl('/');
    await vi.advanceTimersByTimeAsync(60_000);
    http.expectNone(SESSION_URL);
  });
});

describe('Page 3 — download page, deletion countdown', () => {
  let harness: RouterTestingHarness;
  let http: HttpTestingController;
  const NOW = Date.parse('2026-11-29T06:00:00Z');

  beforeEach(async () => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    TestBed.configureTestingModule({
      providers: [provideHttpClient(), provideHttpClientTesting(), provideRouter(routes, withComponentInputBinding())],
    });
    http = TestBed.inject(HttpTestingController);
    harness = await RouterTestingHarness.create(`/s/${UUID}`);
  });

  afterEach(() => {
    http.verify();
    vi.useRealTimers();
  });

  const text = () => (harness.routeNativeElement as HTMLElement).textContent!.replace(/\s+/g, ' ');
  const expiry = () => (harness.routeNativeElement as HTMLElement).querySelector('.expiry');

  function ready(msLeft: number): void {
    http
      .expectOne({ method: 'GET', url: SESSION_URL })
      .flush({ ...READY, expiresAt: new Date(NOW + msLeft).toISOString() });
    harness.detectChanges();
  }

  it('shows a small line counting down to deletion, every second', async () => {
    ready(72 * 3_600_000);

    expect(expiry()!.textContent!.trim()).toBe('Deleted in 72h 00m 00s');

    await vi.advanceTimersByTimeAsync(1_000);
    harness.detectChanges();
    expect(expiry()!.textContent!.trim()).toBe('Deleted in 71h 59m 59s');

    await vi.advanceTimersByTimeAsync(3_600_000);
    harness.detectChanges();
    expect(expiry()!.textContent!.trim()).toBe('Deleted in 70h 59m 59s');
  });

  it('switches to the expired message when the countdown reaches zero', async () => {
    ready(2_000);
    expect(text()).toContain('Deleted in 2s');

    await vi.advanceTimersByTimeAsync(2_000);
    harness.detectChanges();

    expect(expiry()).toBeNull();
    expect(text()).toContain("This link has expired or doesn't exist");
    expect(text()).not.toContain('Hi Sara Ahmed');
  });

  it('shows the expired message straight away for a session already past its time', () => {
    ready(-1);

    expect(text()).toContain("This link has expired or doesn't exist");
  });
});

describe('formatTimeLeft', () => {
  it('drops leading zero units and pads the rest', () => {
    expect(formatTimeLeft(72 * 3_600_000)).toBe('72h 00m 00s');
    expect(formatTimeLeft(3_600_000 + 61_000)).toBe('1h 01m 01s');
    expect(formatTimeLeft(245_000)).toBe('4m 05s');
    expect(formatTimeLeft(9_000)).toBe('9s');
    expect(formatTimeLeft(1)).toBe('1s');
    expect(formatTimeLeft(-5_000)).toBe('0s');
  });
});
