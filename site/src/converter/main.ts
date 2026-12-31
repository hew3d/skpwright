// The converter's page script (design D35 to D38): one component whose root
// carries data-converter-state. Every element it shows is in the markup of
// Converter.astro; `render` decides from the state which of them are shown.
// Nothing here writes a style attribute, which the policy forbids.

import { classify } from './failure';
import { holdIcon } from './favicon';
import { bindHewGroup, type HewGroup } from './hew';
import { clearPreview, showPreview } from './preview';
import type { FailureKind, FileInfo, Request, Response } from './protocol';
import { strings } from './strings';
import { attachViewer } from './viewer';

type State =
  | 'starting'
  | 'unavailable'
  | 'idle'
  | 'reading'
  | 'ready'
  | 'converting'
  | 'done'
  | 'failed';

/** From this size on, reading warns and any failure points at the tool. */
const LARGE_FILE = 300_000_000;

interface Failure {
  kind: FailureKind;
  message: string;
}

interface Chosen {
  file: File;
  /** Other files came with it in one drop and were not opened. */
  others: boolean;
}

const root = document.querySelector<HTMLElement>('#converter')!;

function part<T extends HTMLElement = HTMLElement>(name: string): T {
  return root.querySelector<T>(`[data-part="${name}"]`)!;
}

const ui = {
  announcer: part('announcer'),
  zone: part('zone'),
  loading: part('loading'),
  held: part('held'),
  choose: part<HTMLButtonElement>('choose'),
  picker: part<HTMLInputElement>('picker'),
  dropHint: part('drop-hint'),
  privacy: part('privacy'),
  readyLine: part('ready-line'),
  file: part('file'),
  fileName: part('file-name'),
  fileSize: part('file-size'),
  source: part('source'),
  ignored: part('ignored'),
  preview: part('preview'),
  targets: part('targets'),
  target: part<HTMLSelectElement>('target'),
  convert: part<HTMLButtonElement>('convert'),
  progress: part('progress'),
  progressBar: part('progress-bar'),
  progressText: part('progress-text'),
  sizeWarning: part('size-warning'),
  result: part('result'),
  resultName: part('result-name'),
  resultSize: part('result-size'),
  resultTarget: part('result-target'),
  notes: part('notes'),
  notesHeading: part('notes-heading'),
  notesList: part('notes-list'),
  download: part<HTMLAnchorElement>('download'),
  failure: part('failure'),
  message: part('message'),
  pointer: part('pointer'),
  retry: part<HTMLButtonElement>('retry'),
  startOver: part<HTMLButtonElement>('start-over'),
};

// The Hew integration (README.md): the markup carries these only when the
// build turned the flags on.
const viewerLimit = root.dataset.hewPreview === undefined ? null : Number(root.dataset.hewPreview);
const handoffOn = root.dataset.hewHandoff !== undefined;

let state: State = 'starting';
let worker: Worker | null = null;
let targets: string[] = [];
/** The file being read, or open. In `starting`, the one held until ready. */
let chosen: Chosen | null = null;
let info: FileInfo | null = null;
let failure: Failure | null = null;
let resultUrl: string | null = null;
let resultBlob: Blob | null = null;
let resultName = '';
/** The object URL of the opened file, made when the fallback needs it. */
let originalUrl: string | null = null;
/** True once the page has loaded, so that nothing more is fetched. */
const pageLoaded = new Promise<void>((resolve) => {
  if (document.readyState === 'complete') resolve();
  else window.addEventListener('load', () => resolve(), { once: true });
});
/**
 * True once the page has loaded and every face its stylesheets declare has
 * loaded or failed: a face first drawn by a later state would otherwise be
 * fetched after the ready line.
 */
const pageSettled = pageLoaded.then(() =>
  Promise.allSettled([...document.fonts].map((face) => face.load())),
);

/** The "Open in Hew" groups: the file as opened, and the converted file. */
let hewOriginal: HewGroup | null = null;
let hewResult: HewGroup | null = null;
if (handoffOn) {
  hewOriginal = bindHewGroup(
    root.querySelector<HTMLElement>('[data-part="hew-original"]')!,
    strings.hewOriginal,
    () =>
      chosen && {
        name: chosen.file.name,
        blob: chosen.file,
        href: () => (originalUrl ??= URL.createObjectURL(chosen!.file)),
      },
  );
  hewResult = bindHewGroup(
    root.querySelector<HTMLElement>('[data-part="hew-result"]')!,
    strings.hewResult,
    () =>
      resultBlob && resultUrl
        ? { name: resultName, blob: resultBlob, href: () => resultUrl! }
        : null,
  );
}

const isLarge = () => (chosen?.file.size ?? 0) >= LARGE_FILE;

/** Whether a file may be chosen or dropped now. */
function acceptsFile(): boolean {
  return (
    state === 'starting' ||
    state === 'idle' ||
    state === 'ready' ||
    state === 'done' ||
    (state === 'failed' && failure?.kind === 'file')
  );
}

function show(element: HTMLElement, shown: boolean): void {
  element.hidden = !shown;
}

/** Shows what the state shows, and nothing else (the table of D38). */
function render(): void {
  const busy = state === 'reading' || state === 'converting';
  const open = state === 'ready' || state === 'converting' || state === 'done';
  const fileFailed = state === 'failed' && failure?.kind === 'file';
  const memoryFailed = state === 'failed' && failure?.kind === 'memory';
  const zone = busy || acceptsFile();

  show(ui.zone, zone);
  ui.zone.setAttribute('aria-disabled', String(busy));
  ui.choose.disabled = busy;
  show(ui.dropHint, zone && !busy);
  show(ui.loading, state === 'starting');
  show(ui.held, state === 'starting' && chosen !== null);
  ui.held.textContent = state === 'starting' && chosen ? strings.heldFile(chosen.file.name) : '';
  show(ui.privacy, state === 'idle');
  show(ui.readyLine, state === 'idle');

  show(ui.file, open || state === 'reading');
  ui.fileName.textContent = chosen?.file.name ?? '';
  ui.fileSize.textContent = chosen ? strings.fileSize(chosen.file.size) : '';
  show(ui.source, open);
  ui.source.textContent = open && info ? strings.source(info.target ?? info.version ?? '') : '';
  const ignored = state === 'ready' && chosen?.others === true;
  show(ui.ignored, ignored);
  ui.ignored.textContent = ignored ? strings.ignoredFiles(chosen!.file.name) : '';
  show(ui.preview, open);
  show(ui.targets, open);
  if (handoffOn) {
    const originalGroup = root.querySelector<HTMLElement>('[data-part="hew-original"]')!;
    const resultGroup = root.querySelector<HTMLElement>('[data-part="hew-result"]')!;
    show(originalGroup, open);
    show(resultGroup, state === 'done');
    hewOriginal?.setEnabled(state !== 'converting');
    hewResult?.setEnabled(state === 'done');
  }
  ui.target.disabled = state === 'converting';
  ui.convert.disabled = state === 'converting';

  show(ui.progress, busy);
  const progressText = state === 'converting' ? strings.convertingProgress : strings.readingProgress;
  ui.progressText.textContent = busy ? progressText : '';
  ui.progressBar.setAttribute('aria-label', progressText);
  show(ui.sizeWarning, state === 'reading' && isLarge());

  show(ui.result, state === 'done');

  const failed = state === 'failed' || state === 'unavailable';
  show(ui.failure, failed);
  ui.message.textContent =
    state === 'unavailable'
      ? strings.unavailable
      : memoryFailed
        ? strings.memoryFailure
        : (failure?.message ?? '');
  show(ui.pointer, state === 'unavailable' || memoryFailed || (fileFailed && isLarge()));
  show(ui.retry, state === 'unavailable' || memoryFailed);
  show(ui.startOver, state === 'ready' || state === 'done' || fileFailed);
}

function announcement(): string {
  const lines: string[] = [strings.announce[state]];
  if (state === 'starting' && chosen) lines.push(ui.held.textContent ?? '');
  if (state === 'reading' && isLarge()) lines.push(strings.sizeWarning);
  if (state === 'ready' && chosen?.others) lines.push(ui.ignored.textContent ?? '');
  // In `unavailable` the message is the state's own announcement.
  if (state === 'failed') lines.push(ui.message.textContent ?? '');
  return lines.join(' ');
}

/**
 * Keeps keyboard focus on something useful when the state changes. Focus is
 * moved only if it was in the converter, so it is never taken from elsewhere.
 */
function moveFocus(previous: Element): void {
  const wanted: Partial<Record<State, HTMLElement>> = {
    ready: ui.target,
    done: ui.download,
    failed: ui.message,
    unavailable: ui.message,
    reading: ui.progress,
    converting: ui.progress,
  };
  const usable =
    previous.getClientRects().length > 0 && !(previous as HTMLButtonElement).disabled;
  // In `starting` and `idle`, focus stays where it is while that still works.
  const target = wanted[state] ?? (usable ? null : ui.choose);
  target?.focus();
}

function enter(next: State): void {
  const focused = document.activeElement;
  const inside = focused !== null && root.contains(focused);
  state = next;
  render();
  root.setAttribute('data-converter-state', state);
  ui.announcer.textContent = announcement();
  if (inside) moveFocus(focused);
}

function dropResult(): void {
  hewResult?.reset();
  if (resultUrl) URL.revokeObjectURL(resultUrl);
  resultUrl = null;
  resultBlob = null;
  ui.download.removeAttribute('href');
  ui.download.removeAttribute('download');
  ui.notesList.replaceChildren();
}

/** Lets go of everything that belongs to the open file, on this side. */
function dropFile(): void {
  dropResult();
  hewOriginal?.reset();
  if (originalUrl) URL.revokeObjectURL(originalUrl);
  originalUrl = null;
  clearPreview(ui.preview);
  info = null;
}

function post(request: Request, transfer: Transferable[] = []): void {
  worker?.postMessage(request, transfer);
}

function stopWorker(): void {
  worker?.terminate();
  worker = null;
}

/** The Worker can no longer be used. */
function memoryFailure(message: string): void {
  stopWorker();
  dropFile();
  failure = { kind: 'memory', message };
  enter('failed');
}

function unavailable(): void {
  stopWorker();
  enter('unavailable');
}

function startWorker(): void {
  enter('starting');
  if (typeof Worker !== 'function' || typeof WebAssembly !== 'object') {
    unavailable();
    return;
  }
  let created: Worker;
  try {
    created = new Worker(new URL('./worker.ts', import.meta.url), { type: 'module' });
  } catch {
    unavailable();
    return;
  }
  worker = created;
  let started = false;
  created.addEventListener('message', (event: MessageEvent<Response>) => {
    if (worker !== created) return;
    if (event.data.type === 'ready') started = true;
    receive(event.data);
  });
  const broke = (event: Event) => {
    if (worker !== created) return;
    if (started) memoryFailure(event instanceof ErrorEvent ? event.message : '');
    else unavailable();
  };
  created.addEventListener('error', broke);
  created.addEventListener('messageerror', broke);
}

function receive(response: Response): void {
  switch (response.type) {
    case 'ready': {
      targets = [...response.targets].reverse();
      const from = worker;
      void pageSettled.then(() => {
        if (worker !== from || state !== 'starting') return;
        if (chosen) void read(chosen);
        else enter('idle');
      });
      break;
    }
    case 'init-failed':
      unavailable();
      break;
    case 'opened':
      info = response.info;
      fillTargets(response.info.target, response.defaultTarget);
      showPreview(ui.preview, response.thumbnail);
      if (viewerLimit !== null && chosen) attachViewer(ui.preview, chosen.file, viewerLimit);
      enter('ready');
      break;
    case 'converted': {
      const { bytes, notes, target } = response.result;
      showResult(bytes as Uint8Array<ArrayBuffer>, notes, target);
      enter('done');
      break;
    }
    case 'failed':
      fail(response);
      break;
  }
}

function fail({ kind, message }: Failure): void {
  if (kind === 'memory') {
    memoryFailure(message);
    return;
  }
  post({ type: 'close' });
  dropFile();
  failure = { kind, message };
  enter('failed');
}

function fillTargets(own: string | null, preselected: string): void {
  ui.target.replaceChildren(
    ...targets.map((name) => new Option(strings.targetOption(name, name === own), name)),
  );
  ui.target.value = preselected;
}

/** The input's name without its last extension, as the tool names outputs. */
function stem(name: string): string {
  const dot = name.lastIndexOf('.');
  return dot > 0 ? name.slice(0, dot) : name;
}

function showResult(bytes: Uint8Array<ArrayBuffer>, notes: string[], target: string): void {
  dropResult();
  const name = `${stem(chosen!.file.name)}-${target}.skp`;
  resultBlob = new Blob([bytes], { type: 'application/octet-stream' });
  resultUrl = URL.createObjectURL(resultBlob);
  resultName = name;
  ui.download.href = resultUrl;
  ui.download.download = name;
  ui.resultName.textContent = name;
  ui.resultSize.textContent = strings.fileSize(bytes.byteLength);
  ui.resultTarget.textContent = strings.resultTarget(target);
  ui.notesHeading.textContent = strings.notesHeading(target);
  ui.notesList.replaceChildren(
    ...notes.map((note) => {
      const item = document.createElement('li');
      item.textContent = note;
      return item;
    }),
  );
  show(ui.notes, notes.length > 0);
}

/** Opens a file: lets go of the last one, reads this one, hands it over. */
async function read(next: Chosen): Promise<void> {
  const from = worker;
  dropFile();
  failure = null;
  chosen = next;
  enter('reading');
  // Before the new bytes are read, so that two files are not held at once.
  post({ type: 'close' });
  let bytes: ArrayBuffer;
  try {
    bytes = await next.file.arrayBuffer();
  } catch (error) {
    if (worker !== from || chosen !== next) return;
    // The browser's own message speaks of permissions even when the file is
    // merely too large for it, so a file failure here has the page's wording.
    const { kind, message } = classify(error);
    fail({ kind, message: kind === 'file' ? strings.readFailure : message });
    return;
  }
  if (worker !== from || chosen !== next) return;
  try {
    post({ type: 'open', bytes }, [bytes]);
  } catch (error) {
    fail(classify(error));
  }
}

/** A file from the button or a drop. While starting it is held. */
function take(files: FileList | null | undefined): void {
  const file = files?.[0];
  if (!file || !acceptsFile()) return;
  const next = { file, others: files.length > 1 };
  if (state === 'starting') {
    chosen = next;
    render();
    ui.announcer.textContent = announcement();
  } else {
    void read(next);
  }
}

ui.choose.addEventListener('click', () => ui.picker.click());
ui.picker.addEventListener('change', () => {
  take(ui.picker.files);
  // So that choosing the same file again is a change.
  ui.picker.value = '';
});

ui.convert.addEventListener('click', () => {
  if (state !== 'ready' && state !== 'done') return;
  const target = ui.target.value;
  dropResult();
  enter('converting');
  post({ type: 'convert', target });
});

ui.startOver.addEventListener('click', () => {
  post({ type: 'close' });
  dropFile();
  chosen = null;
  failure = null;
  enter('idle');
});

ui.retry.addEventListener('click', () => {
  if (state === 'unavailable') startWorker();
  else window.location.reload();
});

// Drops. The browser's own handling, which would open the file in place of the
// page, is cancelled everywhere; only the zone takes the files.
let dragDepth = 0;

function inZone(event: DragEvent): boolean {
  return event.target instanceof Node && ui.zone.contains(event.target);
}

function highlight(on: boolean): void {
  ui.zone.classList.toggle('is-over', on);
}

function onDrag(event: DragEvent): void {
  event.preventDefault();
  const takes = inZone(event) && acceptsFile();
  if (event.dataTransfer) event.dataTransfer.dropEffect = takes ? 'copy' : 'none';
}

window.addEventListener('dragenter', onDrag);
window.addEventListener('dragover', onDrag);
window.addEventListener('drop', (event) => {
  event.preventDefault();
  dragDepth = 0;
  highlight(false);
  if (inZone(event)) take(event.dataTransfer?.files);
});
// Entering a child of the zone leaves its parent, so count.
ui.zone.addEventListener('dragenter', () => {
  dragDepth += 1;
  highlight(acceptsFile());
});
ui.zone.addEventListener('dragleave', () => {
  dragDepth = Math.max(0, dragDepth - 1);
  if (dragDepth === 0) highlight(false);
});

holdIcon();
startWorker();
