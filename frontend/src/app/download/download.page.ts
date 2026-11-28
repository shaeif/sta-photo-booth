import { HttpErrorResponse } from '@angular/common/http';
import { Component, DestroyRef, type OnInit, computed, inject, input, signal } from '@angular/core';
import { takeUntilDestroyed } from '@angular/core/rxjs-interop';
import { IonContent } from '@ionic/angular';
import { catchError, firstValueFrom, map, of, repeat, retry, takeWhile, throwError } from 'rxjs';

import { type Preview, formatSize, previewFor } from './file-kind';
import { IS_ANDROID } from './platform';
import { type PublicFile, PublicApi, type ReadySession, fileUrl } from './public-api';
import { WEB_SHARE, canShareFile } from './web-share';

/** What page 3 is showing. */
export type DownloadView =
  | { kind: 'loading' }
  | { kind: 'ready'; session: ReadySession }
  /** Files still being created; re-checked every {@link RECHECK_MS}. */
  | { kind: 'pending' }
  /** Unknown, expired or cancelled: the backend's 404. */
  | { kind: 'not-found' };

/** How often a pending session is fetched again. */
export const RECHECK_MS = 5_000;

/** Everything one file card needs. */
export interface FileCard {
  file: PublicFile;
  preview: Preview;
  /** Inline URL, for previews. */
  url: string;
  /** Same file with `Content-Disposition: attachment`. */
  downloadUrl: string;
  size: string;
  /** How the card saves the file; see {@link SaveAction}. */
  save: SaveAction;
  /** Label of the save button: "Save Image" or "Save Video". */
  saveLabel: string;
}

/**
 * How a file card saves its file. A web page can't write to the gallery directly:
 * - `share`: Save Image/Video opens the share sheet, whose "Save Image"/"Save Video"
 *   puts it in the gallery (photos and videos, browsers that can share files; iOS).
 * - `gallery`: Save Image/Video downloads it; Android's gallery shows downloads in its
 *   Download album, while its share sheet usually has no save action.
 * - `download`: a plain Download (other files, or no way to reach the gallery).
 */
export type SaveAction = 'share' | 'gallery' | 'download';

/** Where a card's share-sheet save is: fetching the file, or waiting for a second tap. */
export type ShareState = 'preparing' | 'tap-again' | 'failed';

/** Page 3 (visitor's phone, public): greeting and one card per file. */
@Component({
  selector: 'app-download',
  templateUrl: 'download.page.html',
  styleUrls: ['download.page.scss'],
  imports: [IonContent],
})
export class DownloadPage implements OnInit {
  private readonly api = inject(PublicApi);
  private readonly webShare = inject(WEB_SHARE);
  private readonly isAndroid = inject(IS_ANDROID);
  private readonly destroyRef = inject(DestroyRef);

  /** Session UUID from the route (`/s/:uuid`). */
  readonly uuid = input.required<string>();

  readonly view = signal<DownloadView>({ kind: 'loading' });

  readonly cards = computed<FileCard[]>(() => {
    const view = this.view();
    if (view.kind !== 'ready') return [];
    return view.session.files.map((file) => ({
      file,
      preview: previewFor(file.contentType),
      url: fileUrl(this.uuid(), file.name),
      downloadUrl: fileUrl(this.uuid(), file.name, { download: true }),
      size: formatSize(file.size),
      save: this.saveAction(file),
      saveLabel: file.contentType.startsWith('video/') ? 'Save Video' : 'Save Image',
    }));
  });

  private saveAction(file: PublicFile): SaveAction {
    if (!isPhotoOrVideo(file.contentType)) return 'download';
    if (this.isAndroid) return 'gallery';
    return canShareFile(this.webShare, file.name, file.contentType) ? 'share' : 'download';
  }

  /** Share-sheet save progress per file name (absent = idle). */
  readonly shareStates = signal<Record<string, ShareState>>({});

  /** Files whose inline preview the browser couldn't play (shown as an icon instead). */
  readonly brokenPreviews = signal<ReadonlySet<string>>(new Set());

  previewFailed(card: FileCard): void {
    this.brokenPreviews.update((names) => new Set(names).add(card.file.name));
  }

  /**
   * A browser that can read a video's container but not its codec (e.g. a .mov in
   * MPEG-4 Part 2 on Android Chrome) loads it without an error but with no picture:
   * treat that as a failed preview too.
   */
  checkVideoPreview(card: FileCard, event: Event): void {
    const video = event.target as HTMLVideoElement;
    if (video.videoWidth === 0) this.previewFailed(card);
  }

  /** Files already fetched for sharing, so a second tap shares immediately. */
  private readonly fetched = new Map<string, File>();

  /**
   * Fetches the session; while it's `pending`, fetches it again every 5 s
   * until it's ready or gone. Stops when the visitor leaves the page.
   */
  ngOnInit(): void {
    this.api
      .session(this.uuid())
      .pipe(
        map((session): DownloadView => (session.status === 'ready' ? { kind: 'ready', session } : { kind: 'pending' })),
        catchError((err: unknown) =>
          err instanceof HttpErrorResponse && err.status === 404
            ? of<DownloadView>({ kind: 'not-found' })
            : throwError(() => err),
        ),
        // Network hiccup or server error: try again on the same schedule.
        retry({ delay: RECHECK_MS }),
        repeat({ delay: RECHECK_MS }),
        takeWhile((view) => view.kind === 'pending', true),
        takeUntilDestroyed(this.destroyRef),
      )
      .subscribe((view) => this.view.set(view));
  }

  /**
   * Fetches the file and opens the share sheet with it ("Save Image"/"Save Video" on iOS).
   *
   * Browsers only allow `share()` shortly after a tap; if fetching a large file
   * takes longer than that, the share is refused with `NotAllowedError`. The
   * file is then kept and the visitor is asked to tap again, which shares
   * straight away.
   */
  async share(card: FileCard): Promise<void> {
    const { name, contentType } = card.file;
    if (!this.webShare || this.shareStates()[name] === 'preparing') return;

    let file = this.fetched.get(name);
    if (!file) {
      this.setShareState(name, 'preparing');
      try {
        const blob = await firstValueFrom(this.api.fileBlob(this.uuid(), name));
        file = new File([blob], name, { type: contentType });
        this.fetched.set(name, file);
      } catch {
        this.setShareState(name, 'failed');
        return;
      }
    }

    try {
      await this.webShare.share({ files: [file] });
      this.setShareState(name, undefined);
    } catch (err) {
      const reason = (err as { name?: string } | null)?.name;
      // AbortError: the visitor closed the share sheet — nothing to report.
      this.setShareState(name, reason === 'NotAllowedError' ? 'tap-again' : undefined);
    }
  }

  private setShareState(name: string, state: ShareState | undefined): void {
    this.shareStates.update((states) => {
      const { [name]: _previous, ...rest } = states;
      return state ? { ...rest, [name]: state } : rest;
    });
  }
}

/** Whether the gallery can hold this file (any image or video type, previewable or not). */
function isPhotoOrVideo(contentType: string): boolean {
  const type = contentType.split(';')[0].trim().toLowerCase();
  return type.startsWith('image/') || type.startsWith('video/');
}
