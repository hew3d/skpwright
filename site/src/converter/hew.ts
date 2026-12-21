// The "Open in Hew" buttons. There is one group of parts for the file as
// opened and one for the converted file, each made in Converter.astro. A group
// runs one handoff at a time (handoff.ts) and shows how it is going; when it
// ends in a way that left the file with the page, it offers the fallback.

import { NEEDS_FALLBACK, FINAL, startHandoff, type HandoffStatus } from './handoff';
import { strings } from './strings';

/** What a group hands over. */
export interface HewSource {
  name: string;
  blob: Blob;
  /** The address of a download of the same bytes, for the fallback. */
  href: () => string;
}

export interface HewGroup {
  /** Abandons a handoff under way and clears the group's messages. */
  reset(): void;
  /** Whether the button can be pressed now. */
  setEnabled(enabled: boolean): void;
}

export function bindHewGroup(
  group: HTMLElement,
  label: string,
  source: () => HewSource | null,
): HewGroup {
  const part = <T extends HTMLElement>(name: string) =>
    group.querySelector<T>(`[data-part="${name}"]`)!;
  const button = part<HTMLButtonElement>('hew-button');
  const status = part('hew-status');
  const fallback = part('hew-fallback');
  const download = part<HTMLAnchorElement>('hew-download');
  let cancel: (() => void) | null = null;
  let enabled = true;

  button.textContent = label;

  const refresh = () => {
    button.disabled = !enabled || cancel !== null;
  };

  function reset(): void {
    cancel?.();
    cancel = null;
    status.textContent = '';
    fallback.hidden = true;
    download.removeAttribute('href');
    download.removeAttribute('download');
    refresh();
  }

  function onStatus(next: HandoffStatus, held: HewSource): void {
    status.textContent = strings.hewStatus[next];
    if (FINAL.includes(next)) cancel = null;
    if (NEEDS_FALLBACK.includes(next)) {
      download.href = held.href();
      download.download = held.name;
      fallback.hidden = false;
    }
    refresh();
  }

  button.addEventListener('click', () => {
    const held = source();
    if (!held || cancel !== null) return;
    reset();
    // The window must open in this click, so the handoff starts before anything is awaited.
    let finished = false;
    const stop = startHandoff(
      held.name,
      () => held.blob.arrayBuffer(),
      (next) => {
        if (finished) return;
        if (FINAL.includes(next)) finished = true;
        onStatus(next, held);
      },
    );
    cancel = finished ? null : stop;
    refresh();
  });

  return {
    reset,
    setEnabled(value) {
      enabled = value;
      refresh();
    },
  };
}
