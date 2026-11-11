import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import { TestBed, fakeAsync, tick } from '@angular/core/testing';
import { Router, provideRouter } from '@angular/router';
import { RouterTestingHarness } from '@angular/router/testing';

import { routes } from '../app.routes';

const UUID_V4 = /^[0-9a-f]{8}-[0-9a-f]{4}-4[0-9a-f]{3}-[89ab][0-9a-f]{3}-[0-9a-f]{12}$/;

describe('Page 1 — name entry', () => {
  let harness: RouterTestingHarness;
  let http: HttpTestingController;

  beforeEach(async () => {
    TestBed.configureTestingModule({
      providers: [provideHttpClient(), provideHttpClientTesting(), provideRouter(routes)],
    });
    http = TestBed.inject(HttpTestingController);
    harness = await RouterTestingHarness.create('/');
  });

  afterEach(() => http.verify());

  const screen = () => harness.routeNativeElement as HTMLElement;
  const nameField = () => screen().querySelector<HTMLInputElement>('input[name="fullName"]')!;
  const continueButton = () =>
    [...screen().querySelectorAll('button')].find((b) => b.textContent?.trim() === 'Continue')!;

  function typeName(value: string): void {
    nameField().value = value;
    nameField().dispatchEvent(new Event('input'));
    harness.detectChanges();
  }

  it('asks for the full name with a single field and a Continue button', () => {
    expect(screen().textContent).toMatch(/full name/i);
    expect(screen().querySelectorAll('input').length).toBe(1);
    expect(nameField()).toBeTruthy();
    expect(continueButton()).toBeTruthy();
  });

  it('keeps Continue disabled while the name is empty or only spaces', () => {
    expect(continueButton().disabled).toBe(true);

    typeName('   ');
    expect(continueButton().disabled).toBe(true);
  });

  it('enables Continue for names in any script, with hyphens, apostrophes and spaces', () => {
    const accepted = ["Anne-Marie O'Neil", 'سارة أحمد', '王小明', '  José  ', 'D’Arcy', 'Renée'];
    for (const fullName of accepted) {
      typeName(fullName);
      expect(continueButton().disabled, fullName).toBe(false);
    }
    expect(screen().querySelector('.error')).toBeNull();
  });

  it('accepts exactly 60 characters but explains when the name is longer', () => {
    typeName('a'.repeat(60));
    expect(continueButton().disabled).toBe(false);
    expect(screen().textContent).not.toMatch(/60 characters/);

    typeName('a'.repeat(61));
    expect(continueButton().disabled).toBe(true);
    expect(screen().textContent).toContain('Your name can be at most 60 characters');
  });

  it('explains which characters are allowed when the name contains anything else', () => {
    for (const fullName of ['Sara2', 'Sara!', 'Sara_Ahmed', 'Sara 😀']) {
      typeName(fullName);
      expect(continueButton().disabled, fullName).toBe(true);
      expect(screen().textContent).toContain('Please use only letters, spaces, hyphens (-) and apostrophes');
    }

    typeName('Sara');
    expect(screen().textContent).not.toContain('Please use only letters');
  });

  it('shows no message for an empty field', () => {
    typeName('');
    expect(screen().querySelector('.error')).toBeNull();
  });

  it('registers a new session with a fresh UUID v4 and the trimmed name, then shows the loading screen', async () => {
    typeName('  Anne-Marie O’Neil ');
    continueButton().click();
    harness.detectChanges();

    const req = http.expectOne({ method: 'POST', url: '/api/kiosk/sessions' });
    const { uuid, fullName } = req.request.body as { uuid: string; fullName: string };
    expect(uuid).toMatch(UUID_V4);
    expect(fullName).toBe('Anne-Marie O’Neil');
    expect(continueButton().disabled).toBe(true); // no double submit while waiting

    req.flush({ uuid, fullName, status: 'pending' }, { status: 201, statusText: 'Created' });
    await harness.fixture.whenStable();
    harness.detectChanges();

    expect(TestBed.inject(Router).url).toBe(`/waiting/${uuid}`);
    expect(screen().querySelector('input')).toBeNull();
    expect(screen().querySelector('[role="progressbar"]')).not.toBeNull();
    expect(screen().textContent).toMatch(/creating your media/i);
  });

  for (const [label, status] of [
    ['a server error', 500],
    ['a conflict', 409],
    ['a network failure', 0],
  ] as const) {
    it(`shows "Something went wrong" on page 1 and keeps the name after ${label}`, fakeAsync(() => {
      typeName('سارة أحمد');
      continueButton().click();
      harness.detectChanges();

      const req = http.expectOne('/api/kiosk/sessions');
      if (status === 0) req.error(new ProgressEvent('error'));
      else req.flush({ error: 'nope' }, { status, statusText: 'Error' });
      tick();
      harness.detectChanges();

      expect(TestBed.inject(Router).url).toBe('/');
      expect(screen().textContent).toContain('Something went wrong, please try again');
      expect(nameField().value).toBe('سارة أحمد');
      expect(continueButton().disabled).toBe(false); // can retry
    }));
  }

  it('clears the error message once the visitor edits the name or retries', fakeAsync(() => {
    typeName('Sara');
    continueButton().click();
    http.expectOne('/api/kiosk/sessions').flush(null, { status: 500, statusText: 'Error' });
    tick();
    harness.detectChanges();
    expect(screen().textContent).toContain('Something went wrong');

    typeName('Sara Ahmed');
    expect(screen().textContent).not.toContain('Something went wrong');

    continueButton().click();
    http.expectOne('/api/kiosk/sessions').flush(null, { status: 500, statusText: 'Error' });
    tick();
    harness.detectChanges();
    expect(screen().textContent).toContain('Something went wrong');

    continueButton().click();
    harness.detectChanges();
    expect(screen().textContent).not.toContain('Something went wrong');
    http.expectOne('/api/kiosk/sessions');
  }));

  it('uses a different UUID for every session', fakeAsync(() => {
    const seen = new Set<string>();
    for (let i = 0; i < 2; i++) {
      typeName('Sara');
      continueButton().click();
      const req = http.expectOne('/api/kiosk/sessions');
      seen.add((req.request.body as { uuid: string }).uuid);
      req.flush({ error: 'boom' }, { status: 500, statusText: 'Server Error' });
      tick();
      harness.detectChanges();
    }
    expect(seen.size).toBe(2);
  }));
});
