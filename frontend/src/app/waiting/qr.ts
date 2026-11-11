import qrcode from 'qrcode-generator';

/** A QR code as a square grid: its side length and the `[x, y]` of every dark module. */
export interface QrModules {
  size: number;
  dark: [number, number][];
}

/** Encodes `text` as a QR code (smallest version that fits, error correction level M). */
export function qrModules(text: string): QrModules {
  const code = qrcode(0, 'M');
  code.addData(text);
  code.make();
  const size = code.getModuleCount();
  const dark: [number, number][] = [];
  for (let y = 0; y < size; y++) {
    for (let x = 0; x < size; x++) {
      if (code.isDark(y, x)) dark.push([x, y]);
    }
  }
  return { size, dark };
}
