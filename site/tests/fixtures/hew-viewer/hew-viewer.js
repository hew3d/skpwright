// A stand-in for the Hew viewer, for the tests of the integration only: it
// implements what the page uses of the real element (Hew 1.6.0) and nothing
// else. It is copied into dist-hew/hew-viewer/ by scripts/build-hew-test.mjs
// and is not part of the site.
//
// Tests steer it through window.__hewStub, set before the page loads:
//   mode   'ready' (default) | 'empty' | 'error' | 'late-error' | 'never'
//   Each load() is recorded in window.__hewLoads with the attributes the
//   element had at that moment.

class HewViewerStub extends HTMLElement {
  #state = 'idle';
  #call = 0;

  get state() {
    return this.#state;
  }

  #set(state, extra = {}) {
    this.#state = state;
    this.dispatchEvent(
      new CustomEvent('hew-viewer-state', {
        bubbles: true,
        composed: true,
        detail: { state, ...extra },
      }),
    );
  }

  async load(source) {
    if (!(source instanceof Blob || source instanceof ArrayBuffer || ArrayBuffer.isView(source))) {
      throw new TypeError('load takes a Blob, an ArrayBuffer or a view');
    }
    const call = ++this.#call;
    const mode = globalThis.__hewStub?.mode ?? 'ready';
    (globalThis.__hewLoads ??= []).push({
      units: this.getAttribute('units'),
      view: this.getAttribute('view'),
      isFile: source instanceof File,
      name: source instanceof File ? source.name : null,
      size: source instanceof Blob ? source.size : source.byteLength,
      connected: this.isConnected,
    });
    this.#set('loading');
    if (mode === 'never') return new Promise(() => {});
    await new Promise((resolve) => setTimeout(resolve, 20));
    if (call !== this.#call) return 'superseded';
    if (mode === 'error') {
      this.#set('error', { error: 'stub error' });
      return 'error';
    }
    if (mode === 'empty') {
      this.#set('empty');
      return 'empty';
    }
    this.#set('ready', { format: 'skp', sketchupVersion: '2017' });
    if (mode === 'late-error') {
      setTimeout(() => this.#set('error', { error: 'context lost' }), 50);
    }
    return 'ready';
  }
}

customElements.define('hew-viewer', HewViewerStub);
