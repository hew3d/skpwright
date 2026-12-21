// The 3D view of the opened file, in the embedded Hew viewer (`<hew-viewer>`,
// Hew 1.6.0). The bundle is self-hosted in public/hew-viewer/ and is fetched
// only here, after a file has been chosen. Until the viewer shows the file the
// slot keeps the thumbnail (preview.ts); a file the viewer cannot show, or one
// too large to load without being asked, keeps it.

import { strings } from './strings';

const BUNDLE = '/hew-viewer/hew-viewer.js';

interface HewViewer extends HTMLElement {
  load(source: Blob | ArrayBuffer | ArrayBufferView): Promise<string>;
  readonly state: string;
}

/** What the viewer is set to before the first load. Hew does not read the
 * file's own unit setting, and without `units` it uses the visitor's region. */
function viewerSettings(): Record<string, string> {
  return { units: 'm', view: 'fit' };
}

let defined: Promise<void> | null = null;

/** Loads the viewer's script once, and waits for the element to be defined. */
function loadBundle(): Promise<void> {
  defined ??= import(/* @vite-ignore */ BUNDLE)
    .then(() => customElements.whenDefined('hew-viewer'))
    .then(() => undefined)
    .catch((error: unknown) => {
      // A later file may try again.
      defined = null;
      throw error;
    });
  return defined;
}

/** What each slot holds, so that a file replaced or let go ends the old one. */
const sessions = new WeakMap<HTMLElement, () => void>();

/**
 * Adds the 3D view for `file` to the slot, which already holds the thumbnail
 * (or nothing). A file of `autoLoadLimit` bytes or more waits for a click.
 */
export function attachViewer(slot: HTMLElement, file: File, autoLoadLimit: number): void {
  detachViewer(slot);
  let alive = true;
  let viewer: HewViewer | null = null;
  const thumbnail = () => slot.querySelector<HTMLElement>('.converter-thumbnail');

  const status = document.createElement('p');
  status.className = 'converter-muted';
  status.setAttribute('role', 'status');
  status.setAttribute('data-testid', 'viewer-status');
  slot.append(status);

  const giveUp = (message: string) => {
    viewer?.remove();
    viewer = null;
    const image = thumbnail();
    if (image) image.hidden = false;
    status.textContent = message;
  };

  async function mount(): Promise<void> {
    status.textContent = strings.viewerLoading;
    try {
      await loadBundle();
    } catch {
      if (alive) giveUp(strings.viewerUnavailable);
      return;
    }
    if (!alive) return;
    const element = document.createElement('hew-viewer') as HewViewer;
    // Before the first load: units and view.
    for (const [name, value] of Object.entries(viewerSettings())) element.setAttribute(name, value);
    element.setAttribute('data-testid', 'viewer');
    element.setAttribute('aria-label', strings.viewerLabel);
    element.addEventListener('hew-viewer-state', (event) => {
      const state = (event as CustomEvent<{ state?: string }>).detail?.state;
      if (!alive || viewer !== element) return;
      if (state === 'error') giveUp(strings.viewerFailed);
      else if (state === 'empty') giveUp(strings.viewerEmpty);
    });
    viewer = element;
    const image = thumbnail();
    if (image) image.hidden = true;
    slot.insertBefore(element, status);
    let result: string;
    try {
      result = await element.load(file);
    } catch {
      result = 'error';
    }
    if (!alive || viewer !== element || result === 'superseded') return;
    if (result === 'ready') {
      status.textContent = strings.viewerCaption;
    } else {
      giveUp(result === 'empty' ? strings.viewerEmpty : strings.viewerFailed);
    }
  }

  if (file.size >= autoLoadLimit) {
    status.textContent = strings.viewerLarge;
    const button = document.createElement('button');
    button.type = 'button';
    button.className = 'button';
    button.setAttribute('data-testid', 'show-in-3d');
    button.textContent = strings.viewerShow;
    button.addEventListener('click', () => {
      button.remove();
      void mount();
    });
    slot.append(button);
  } else {
    void mount();
  }
  sessions.set(slot, () => {
    alive = false;
  });
}

/** Ends the slot's 3D view, if it has one. The caller empties the slot. */
export function detachViewer(slot: HTMLElement): void {
  sessions.get(slot)?.();
  sessions.delete(slot);
}
