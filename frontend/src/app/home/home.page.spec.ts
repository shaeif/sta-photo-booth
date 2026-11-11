import { provideHttpClient } from '@angular/common/http';
import { HttpTestingController, provideHttpClientTesting } from '@angular/common/http/testing';
import type { ComponentFixture } from '@angular/core/testing';
import { TestBed, fakeAsync, tick } from '@angular/core/testing';

import { HomePage } from './home.page';

describe('HomePage (placeholder)', () => {
  let fixture: ComponentFixture<HomePage>;
  let http: HttpTestingController;

  beforeEach(() => {
    TestBed.configureTestingModule({
      providers: [provideHttpClient(), provideHttpClientTesting()],
    });
    http = TestBed.inject(HttpTestingController);
    fixture = TestBed.createComponent(HomePage);
  });

  afterEach(() => http.verify());

  const screenText = () => (fixture.nativeElement as HTMLElement).textContent ?? '';

  it('shows "backend OK" read from the backend health endpoint', fakeAsync(() => {
    fixture.detectChanges();

    http.expectOne({ method: 'GET', url: '/api/health' }).flush({ status: 'ok', mongodb: 'ok', storage: 'ok' });
    tick();
    fixture.detectChanges();

    expect(screenText()).toContain('backend OK');
  }));

  it('shows that the backend is unavailable when the health check fails', fakeAsync(() => {
    fixture.detectChanges();

    http
      .expectOne('/api/health')
      .flush({ status: 'error', mongodb: 'error', storage: 'ok' }, { status: 503, statusText: 'Service Unavailable' });
    tick();
    fixture.detectChanges();

    expect(screenText()).toContain('backend unavailable');
    expect(screenText()).not.toContain('backend OK');
  }));
});
