/** How a file is shown on its card. */
export type Preview = 'image' | 'video' | 'icon';

/** Image types every current mobile browser can display in an `<img>`. */
const DISPLAYABLE_IMAGES = new Set([
  'image/png',
  'image/jpeg',
  'image/gif',
  'image/webp',
  'image/avif',
  'image/svg+xml',
  'image/bmp',
]);

/**
 * Videos tried inline: MP4 and WebM, plus QuickTime (.mov), which TouchDesigner may
 * export. Whether a .mov plays depends on its codec and the browser (iOS usually yes,
 * Android Chrome often not), so the page falls back to the file icon if it fails.
 */
const INLINE_VIDEOS = new Set(['video/mp4', 'video/webm', 'video/quicktime']);

export function previewFor(contentType: string): Preview {
  const type = contentType.split(';')[0].trim().toLowerCase();
  if (DISPLAYABLE_IMAGES.has(type)) return 'image';
  if (INLINE_VIDEOS.has(type)) return 'video';
  return 'icon';
}

const UNITS = ['KB', 'MB', 'GB', 'TB'];

/** Human-readable size in 1024-based units, e.g. `512 B`, `1.5 MB`, `3 GB`. */
export function formatSize(bytes: number): string {
  if (bytes < 1024) return `${bytes} B`;
  let value = bytes / 1024;
  let unit = 0;
  while (value >= 1024 && unit < UNITS.length - 1) {
    value /= 1024;
    unit++;
  }
  const rounded = value >= 10 ? Math.round(value) : Math.round(value * 10) / 10;
  return `${rounded} ${UNITS[unit]}`;
}
