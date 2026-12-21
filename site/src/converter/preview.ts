// The preview pane (design D40), a slot with two fillings. Until the Hew
// viewer can show a `.skp`, the slot holds the thumbnail the file saved, as an
// image with its caption, when the bytes begin with a PNG or JPEG signature;
// otherwise the slot stays empty. With the viewer on (viewer.ts), the slot
// also holds the 3D view. The converter calls showPreview when a file
// has opened and clearPreview when the file is replaced, let go or lost. The
// object URL made for the image is revoked by clearPreview.

import { strings } from './strings';
import { detachViewer } from './viewer';

/** The Blob URL each slot holds for its image. */
const urls = new WeakMap<HTMLElement, string>();

const PNG = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];
const JPEG = [0xff, 0xd8, 0xff];

function startsWith(bytes: Uint8Array, signature: number[]): boolean {
  return signature.every((byte, index) => bytes[index] === byte);
}

/** The image type the bytes hold, or null when neither signature matches. */
function imageType(bytes: Uint8Array): string | null {
  if (startsWith(bytes, PNG)) return 'image/png';
  if (startsWith(bytes, JPEG)) return 'image/jpeg';
  return null;
}

/** Fills the slot from the thumbnail bytes the file holds, if any. */
export function showPreview(slot: HTMLElement, thumbnail: Uint8Array | undefined): void {
  clearPreview(slot);
  if (!thumbnail) return;
  const type = imageType(thumbnail);
  if (type === null) return;

  const url = URL.createObjectURL(
    new Blob([thumbnail as Uint8Array<ArrayBuffer>], { type }),
  );
  urls.set(slot, url);

  const image = document.createElement('img');
  image.setAttribute('data-testid', 'thumbnail');
  image.src = url;
  image.alt = strings.thumbnailAlt;

  const caption = document.createElement('figcaption');
  caption.textContent = strings.thumbnailCaption;

  const figure = document.createElement('figure');
  figure.className = 'converter-thumbnail';
  figure.append(image, caption);
  slot.append(figure);
}

/** Empties the slot and revokes the object URL it made. */
export function clearPreview(slot: HTMLElement): void {
  detachViewer(slot);
  const url = urls.get(slot);
  if (url !== undefined) {
    URL.revokeObjectURL(url);
    urls.delete(slot);
  }
  slot.replaceChildren();
}
