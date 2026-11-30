// What is not yet known, in one place: addresses, and which install channels
// have a first version. Brand colors, fonts and spacing are in
// styles/tokens.css; the logo and social image are in public/brand/.
//
// This module imports nothing, so that astro.config.ts and the tests can
// import it.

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

export const config = {
  name: 'Skpwright',
  /** Placeholder until the site has an address. */
  siteUrl: 'https://skpwright.example',
  /** The contact for commercial licensing; null until there is one. */
  licensingContact: null as string | null,
  repoUrl,
  releasesUrl: `${repoUrl}/releases`,
  hewUrl: 'https://hew3d.com',
  license: 'GPL-3.0-only',
  channels,
};
