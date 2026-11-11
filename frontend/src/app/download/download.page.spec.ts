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
});
