// What is not yet known, in one place: addresses, and which install channels
// have a first version. Colors, type and spacing are in styles/tokens.css and
// the faces in styles/fonts.css; the site's icon and social image are in
// public/brand/, and the master logo files in the repository's brand/.
//
// This module imports nothing, so that astro.config.ts and the tests can
// import it. It runs at build time only; the page script gets what it needs
// from data attributes (components/Converter.astro).

export type Os = 'linux' | 'macos' | 'windows';

export interface Channel {
  id: 'crates' | 'binstall' | 'homebrew' | 'scoop' | 'winget' | 'npm' | 'pypi';
  name: string;
  /** What the channel installs. */
  installs: 'tool' | 'javascript' | 'python';
  /** The systems the command applies to. */
  os: readonly Os[];
  /** The install command, one entry a line. */
  commands: readonly string[];
  /** A page shows the channel only when this is true. */
  live: boolean;
}

const ALL_OS: readonly Os[] = ['linux', 'macos', 'windows'];

const channels: readonly Channel[] = [
  {
    id: 'crates',
    name: 'crates.io',
    installs: 'tool',
    os: ALL_OS,
    commands: ['cargo install skpwright-cli'],
    live: true,
  },
  {
    id: 'binstall',
    name: 'cargo binstall',
    installs: 'tool',
    os: ALL_OS,
    commands: ['cargo binstall skpwright-cli'],
    live: false,
  },
  {
    id: 'homebrew',
    name: 'Homebrew',
    installs: 'tool',
    os: ['macos', 'linux'],
    commands: ['brew install hew3d/tap/skpwright'],
    live: false,
  },
  {
    id: 'scoop',
    name: 'Scoop',
    installs: 'tool',
    os: ['windows'],
    commands: [
      'scoop bucket add hew3d https://github.com/hew3d/scoop-bucket',
      'scoop install skpwright',
    ],
    live: false,
  },
  {
    id: 'winget',
    name: 'winget',
    installs: 'tool',
    os: ['windows'],
    commands: ['winget install Hew3D.Skpwright'],
    live: false,
  },
  {
    id: 'npm',
    name: 'npm',
    installs: 'javascript',
    os: ALL_OS,
    commands: ['npm install skpwright'],
    live: false,
  },
  {
    id: 'pypi',
    name: 'PyPI',
    installs: 'python',
    os: ALL_OS,
    commands: ['pip install skpwright'],
    live: false,
  },
];

const repoUrl = 'https://github.com/hew3d/skpwright';

// The Hew integration is built in but off until the Hew 1.6.0 bundle is in
// public/hew-viewer/ (see README.md). A build turns a flag on with the
// environment variable named beside it, set to 1; the tests build that way.
const flag = (name: string): boolean => process.env[name] === '1';
const number = (name: string, fallback: number): number => {
  const value = Number(process.env[name]);
  return Number.isFinite(value) && value > 0 ? value : fallback;
};

export const config = {
  name: 'Skpwright',
  /** Placeholder until the site has an address. */
  siteUrl: 'https://skpwright.example',
  /** The contact for commercial licensing; null hides the address. */
  licensingContact: 'licensing@skpwright.com' as string | null,
  repoUrl,
  releasesUrl: `${repoUrl}/releases`,
  hewUrl: 'https://hew3d.com',
  license: 'GPL-3.0-only',
  channels,
  /** The 3D preview of the opened file, in the embedded Hew viewer. */
  hewViewer: {
    /** SKPWRIGHT_HEW_PREVIEW=1 */
    live: flag('SKPWRIGHT_HEW_PREVIEW'),
    /** From this many bytes the page shows the thumbnail and a "Show in 3D"
     * button, and loads the viewer only on a click. SKPWRIGHT_HEW_AUTO_LIMIT */
    autoLoadLimit: number('SKPWRIGHT_HEW_AUTO_LIMIT', 50_000_000),
  },
  /** The "Open in Hew" button, which hands the file to app.hew3d.com. */
  hewHandoff: {
    /** SKPWRIGHT_HEW_HANDOFF=1 */
    live: flag('SKPWRIGHT_HEW_HANDOFF'),
  },
};
