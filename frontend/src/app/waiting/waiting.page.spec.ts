import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed } from '@angular/core/testing';
import { Router, provideRouter, withComponentInputBinding } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';
import jsQR from 'jsqr';

import { routes } from '../app.routes';
import { PUBLIC_ORIGIN } from '../kiosk/public-origin';

const UUID = '3f2b8c1e-9a4d-4e7b-8c2a-1d5e6f7a8b9c';
const STATUS_URL = `/api/kiosk/sessions/${UUID}`;
const DOWNLOAD_URL = `https://sta.example.com/s/${UUID}`;

/** Rasterises the QR code's dark modules (`<rect>`s in the SVG) and decodes it like a phone would. */
function decodeQr(svg: SVGSVGElement): string | null {
  const [, , w, h] = svg.getAttribute('viewBox')!.split(/\s+/).map(Number);
  const scale = 4;
  const width = w * scale;
  const height = h * scale;
  const pixels = new Uint8ClampedArray(width * height * 4).fill(255);
  for (const rect of svg.querySelectorAll('rect.dark')) {
    const x0 = Number(rect.getAttribute('x')) * scale;
    const y0 = Number(rect.getAttribute('y')) * scale;
    for (let y = y0; y < y0 + scale; y++) {
      for (let x = x0; x < x0 + scale; x++) {
        const i = (y * width + x) * 4;
        pixels[i] = pixels[i + 1] = pixels[i + 2] = 0;
      }
    }
  }
  return jsQR(pixels, width, height)?.data ?? null;
}

// Timers are driven by Vitest's fake clock rather than `fakeAsync`: page 2's tests navigate
// (Done, 60 s reset), and router navigation doesn't complete inside the fake zone.
describe('Page 2 — waiting for files, then QR code', () => {
  let harness: RouterTestingHarness;
  let http: HttpTestingController;
  let router: Router;

  beforeEach(async () => {
    vi.useFakeTimers();
    TestBed.configureTestingModule({
      providers: [
        provideHttpClient(),
        provideHttpClientTesting(),
        provideRouter(routes, withComponentInputBinding()),
        { provide: PUBLIC_ORIGIN, useValue: 'https://sta.example.com' },
      ],
    });
    http = TestBed.inject(HttpTestingController);
    router = TestBed.inject(Router);
    harness = await RouterTestingHarness.create(`/waiting/${UUID}`);
  });

  afterEach(() => {
    http.match(STATUS_URL); // drop a poll left in flight when the test ended
    http.verify();
    vi.useRealTimers();
  });

  const screen = () => harness.routeNativeElement as HTMLElement;
  const qr = () => screen().querySelector<SVGSVGElement>('svg.qr');
  const doneButton = () => [...screen().querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Done');

  async function advance(ms: number): Promise<void> {
    await vi.advanceTimersByTimeAsync(ms);
    harness.detectChanges();
  }

  function answerPoll(status: 'pending' | 'ready'): void {
    http.expectOne({ method: 'GET', url: STATUS_URL }).flush({ uuid: UUID, status });
    harness.detectChanges();
  }

  async function becomeReady(): Promise<void> {
    await advance(2000);
    answerPoll('ready');
  }

  it('polls the session status every 2 s while it is pending, with no timeout', async () => {
    expect(screen().textContent).toMatch(/creating your media/i);
    http.expectNone(STATUS_URL);

    // Ten minutes of a slow render: one poll every 2 s, and still waiting.
    for (let i = 0; i < 300; i++) {
      await advance(1999);
      http.expectNone(STATUS_URL);
      await advance(1);
      answerPoll('pending');
    }
    expect(screen().textContent).toMatch(/creating your media/i);
    expect(qr()).toBeNull();
  });

  it('keeps polling after a failed poll', async () => {
    await advance(2000);
    http.expectOne(STATUS_URL).flush({ error: 'boom' }, { status: 500, statusText: 'Server Error' });
    await advance(2000);
    http.expectOne(STATUS_URL).error(new ProgressEvent('error'));
    await advance(2000);
    answerPoll('pending');
    expect(screen().textContent).toMatch(/creating your media/i);
  });

  it('waits for a slow poll to answer before scheduling the next one', async () => {
    await advance(2000);
    const slow = http.expectOne(STATUS_URL);
    await advance(10_000);
    http.expectNone(STATUS_URL);
    slow.flush({ uuid: UUID, status: 'pending' });
    await advance(2000);
    answerPoll('pending');
  });

  it('shows a QR code for the download page, the instruction and a Done button once ready', async () => {
    await becomeReady();

    expect(qr()).not.toBeNull();
    expect(decodeQr(qr()!)).toBe(DOWNLOAD_URL);
    expect(screen().textContent).toContain('Scan with your phone camera to get your files');
    expect(doneButton()).toBeTruthy();
    expect(screen().querySelector('[role="progressbar"]')).toBeNull();

    // Polling stops once ready.
    await advance(30_000);
    http.expectNone(STATUS_URL);
  });

  it('returns to a cleared page 1 when Done is tapped', async () => {
    await becomeReady();

    doneButton()!.click();
    await advance(0);

    expect(router.url).toBe('/');
    expect(screen().querySelector<HTMLInputElement>('input[name="fullName"]')!.value).toBe('');
    await advance(120_000);
    http.expectNone(STATUS_URL);
  });

  it('returns to page 1 by itself 60 s after showing the QR code', async () => {
    await becomeReady();

    await advance(59_999);
    expect(router.url).toBe(`/waiting/${UUID}`);
    expect(qr()).not.toBeNull();

    await advance(1);
    expect(router.url).toBe('/');
    expect(screen().querySelector('input[name="fullName"]')).not.toBeNull();
  });

  it('stops polling and returns to a cleared page 1 when the session was cancelled elsewhere', async () => {
    await advance(2000);
    answerPoll('pending');
    await advance(2000);
    http.expectOne(STATUS_URL).flush({ uuid: UUID, status: 'cancelled' });
    await advance(0);

    expect(router.url).toBe('/');
    expect(screen().querySelector<HTMLInputElement>('input[name="fullName"]')!.value).toBe('');
    await advance(120_000);
    http.expectNone(STATUS_URL);
  });

  it('stops polling and returns to a cleared page 1 when the session is gone (404)', async () => {
    await advance(2000);
    http.expectOne(STATUS_URL).flush({ error: 'unknown session' }, { status: 404, statusText: 'Not Found' });
    await advance(0);

    expect(router.url).toBe('/');
    expect(screen().querySelector<HTMLInputElement>('input[name="fullName"]')!.value).toBe('');
    await advance(120_000);
    http.expectNone(STATUS_URL);
  });

  it('stops polling when the kiosk leaves page 2', async () => {
    await harness.navigateByUrl('/');
    await advance(10_000);
    http.expectNone(STATUS_URL);
  });

  describe('operator cancel (hidden long-press in the top-left corner)', () => {
    const CANCEL_URL = `/api/kiosk/sessions/${UUID}/cancel`;
    const corner = () => screen().querySelector<HTMLElement>('[data-testid="operator-corner"]')!;
    const confirmation = () => screen().querySelector<HTMLElement>('[role="alertdialog"]');
    const button = (label: RegExp) =>
      [...(confirmation()?.querySelectorAll('button') ?? [])].find((b) => label.test(b.textContent ?? ''));

    // jsdom has no PointerEvent constructor; the handlers only need the event type.
    const press = () => corner().dispatchEvent(new Event('pointerdown', { bubbles: true }));
    const release = () => corner().dispatchEvent(new Event('pointerup', { bubbles: true }));

    async function longPress(): Promise<void> {
      press();
      await advance(3000);
      release();
      await advance(0);
    }

    it('opens a "Cancel and restart?" confirmation after holding the corner for 3 s', async () => {
      press();
      await advance(2000);
      answerPoll('pending'); // polling carries on underneath
      await advance(999);
      expect(confirmation()).toBeNull();

      await advance(1);
      expect(confirmation()).not.toBeNull();
      expect(confirmation()!.textContent).toContain('Cancel and restart?');
      release();
      await advance(0);
      expect(confirmation()).not.toBeNull();
    });

    it('does nothing for a press shorter than 3 s, nor for taps adding up to more', async () => {
      press();
      await advance(2999);
      release();
      answerPoll('pending');
      await advance(10_000);
      http.match(STATUS_URL).forEach((r) => r.flush({ uuid: UUID, status: 'pending' }));
      expect(confirmation()).toBeNull();

      for (let i = 0; i < 4; i++) {
        press();
        await advance(1000);
        release();
      }
      await advance(5000);
      expect(confirmation()).toBeNull();
      http.expectNone({ method: 'POST', url: CANCEL_URL });
      expect(screen().textContent).toMatch(/creating your media/i);
    });

    it('does nothing when the finger slides off the corner before 3 s', async () => {
      press();
      await advance(1000);
      corner().dispatchEvent(new Event('pointerleave'));
      await advance(5000);
      expect(confirmation()).toBeNull();
    });

    it('dismissing the confirmation keeps waiting without cancelling', async () => {
      await longPress();
      button(/keep waiting/i)!.click();
      await advance(0);

      expect(confirmation()).toBeNull();
      http.expectNone({ method: 'POST', url: CANCEL_URL });
      expect(router.url).toBe(`/waiting/${UUID}`);
      // Still polling, and the QR code still appears when the files arrive.
      http.expectOne(STATUS_URL).flush({ uuid: UUID, status: 'ready' });
      harness.detectChanges();
      expect(qr()).not.toBeNull();
    });

    it('confirming cancels the session, then returns to a cleared page 1', async () => {
      await longPress();
      button(/cancel and restart/i)!.click();
      await advance(0);

      const cancel = http.expectOne({ method: 'POST', url: CANCEL_URL });
      expect(router.url).toBe(`/waiting/${UUID}`); // only once the backend has cancelled it
      cancel.flush({ uuid: UUID, status: 'cancelled', cancelledAt: '2026-11-12T10:00:00Z' });
      await advance(0);

      expect(router.url).toBe('/');
      expect(screen().querySelector<HTMLInputElement>('input[name="fullName"]')!.value).toBe('');
      http.match(STATUS_URL); // a poll already in flight is simply abandoned
      await advance(120_000);
      http.expectNone(STATUS_URL);
    });

    it('still returns to page 1 when the session was already ready or cancelled (409) or is gone (404)', async () => {
      for (const [status, statusText] of [
        [409, 'Conflict'],
        [404, 'Not Found'],
      ] as const) {
        await harness.navigateByUrl(`/waiting/${UUID}`);
        await longPress();
        button(/cancel and restart/i)!.click();
        http.expectOne(CANCEL_URL).flush({ error: 'x' }, { status, statusText });
        await advance(0);
        expect(router.url).toBe('/');
        http.match(STATUS_URL);
      }
    });

    it('stays on the confirmation with an error when the cancel fails, and can be retried', async () => {
      await longPress();
      button(/cancel and restart/i)!.click();
      http.expectOne(CANCEL_URL).error(new ProgressEvent('error'));
      await advance(0);

      expect(router.url).toBe(`/waiting/${UUID}`);
      expect(confirmation()!.textContent).toMatch(/couldn.t cancel/i);

      button(/cancel and restart/i)!.click();
      http.expectOne(CANCEL_URL).flush({ error: 'boom' }, { status: 500, statusText: 'Server Error' });
      await advance(0);
      expect(router.url).toBe(`/waiting/${UUID}`);

      button(/cancel and restart/i)!.click();
      http.expectOne(CANCEL_URL).flush({ uuid: UUID, status: 'cancelled', cancelledAt: '2026-11-12T10:00:00Z' });
      await advance(0);
      expect(router.url).toBe('/');
    });

    it('ignores a second tap on "Cancel and restart" while the first is in flight', async () => {
      await longPress();
      button(/cancel and restart/i)!.click();
      harness.detectChanges();
      button(/cancel and restart/i)!.click();
      http.expectOne(CANCEL_URL).flush({ uuid: UUID, status: 'cancelled', cancelledAt: '2026-11-12T10:00:00Z' });
      await advance(0);
      expect(router.url).toBe('/');
    });
  });
});
