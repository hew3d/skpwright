// Every string the converter shows or announces. The design fixes some of the
// wording: "Choose a file", "SketchUp <release>", "this file", "Not carried
// into <release>" and "Thumbnail saved in the file". The site says "open a
// file", never "upload". A failure of the library shows the library's own
// message, which is not held here.

export const strings = {
  noScript: 'The converter needs JavaScript. The rest of this page reads without it.',

  chooseFile: 'Choose a file',
  dropHint: 'or drop a .skp file here to open it',
  loading: 'Loading the converter…',
  heldFile: (name: string) => `${name} will open when the converter has loaded.`,

  privacyLine: 'Your file is read here, in your browser. It is not sent anywhere.',
  readyLine:
    'Ready. Nothing more will be loaded: the converter now works without a network connection.',

  unavailable: 'The converter could not load.',
  retry: 'Try again',
  toolPointer: 'The command-line tool converts the same files on your computer.',
  toolLink: 'Get the tool',

  /** A file's size, in decimal units. */
  fileSize: (bytes: number) => {
    if (bytes < 1000) return `${bytes} bytes`;
    if (bytes < 999_500) return `${Math.round(bytes / 1000)} kB`;
    return `${(bytes / 1_000_000).toFixed(1)} MB`;
  },

  readingProgress: 'Reading the file…',
  sizeWarning:
    'This file is 300 MB or larger. The browser may run out of memory before it is read.',

  source: (release: string) => `SketchUp ${release}`,
  ignoredFiles: (name: string) =>
    `Opened ${name}. The other files were ignored: the converter takes one file at a time.`,

  thumbnailAlt: 'Thumbnail of the model',
  thumbnailCaption: 'Thumbnail saved in the file',

  targetLabel: 'Save for SketchUp',
  targetOption: (release: string, thisFile: boolean) =>
    thisFile ? `${release} (this file)` : release,
  convert: 'Convert',
  convertingProgress: 'Converting…',
  startOver: 'Start over',

  resultLabel: 'Converted file',
  resultTarget: (release: string) => `For SketchUp ${release}`,
  download: 'Download',
  notesHeading: (release: string) => `Not carried into ${release}`,

  memoryFailure:
    'The browser ran out of memory while working on this file. Try again reloads the page.',
  readFailure: 'The browser could not read this file.',

  /** What the live region says on entering each state. */
  announce: {
    starting: 'The converter is loading.',
    unavailable: 'The converter could not load.',
    idle: 'The converter is ready. Choose a file to open.',
    reading: 'Reading the file.',
    ready: 'The file is open. Choose a release and convert.',
    converting: 'Converting.',
    done: 'The converted file is ready to download.',
    failed: 'The file could not be converted.',
  },
};
