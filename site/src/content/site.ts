// The visitor-visible strings of the pages and of the header and footer. The
// FAQ is in faq/, one file a question; the converter's strings are in
// ../converter/strings.ts. Addresses and the install channels' commands are in
// ../config; `cargo add`, which is no channel's command, is here.

export const chrome = {
  skipLink: 'Skip to content',
  mainNavLabel: 'Main',
  footerNavLabel: 'Footer',
  nav: [
    { label: 'Get it', href: '/get/' },
    { label: 'Versions', href: '/versions/' },
    { label: 'Clean-room', href: '/clean-room/' },
    { label: 'FAQ', href: '/faq/' },
  ],
  footerNav: [
    { label: 'Privacy', href: '/privacy/' },
    { label: 'Licensing', href: '/licensing/' },
  ],
  makers: 'By the makers of Hew',
  repository: 'Source on GitHub',
  licenseLabel: 'License:',
  versionLabel: 'Library version',
  trademark:
    'Skpwright is an independent project, not affiliated with or endorsed by Trimble. SketchUp is a trademark of Trimble Inc.',
};

export interface PageText {
  title: string;
  description: string;
  heading: string;
}

export interface LinkText {
  label: string;
  href: string;
}

/** One row of the support table. */
export interface ReleaseRow {
  /** The releases the row covers, by the names the converter lists. */
  releases: readonly string[];
  /** The row's label when the releases are shown as one group. */
  label: string;
  container: string;
  read: 'Yes' | 'No';
  write: 'Yes' | 'No';
}

export const releaseRows: readonly ReleaseRow[] = [
  {
    releases: ['3', '4', '5', '6', '7', '8'],
    label: '3 to 8',
    container: 'Stream',
    read: 'Yes',
    write: 'Yes',
  },
  {
    releases: ['2013', '2014', '2015', '2016', '2017', '2018', '2019', '2020'],
    label: '2013 to 2020',
    container: 'Stream',
    read: 'Yes',
    write: 'Yes',
  },
  {
    releases: ['2021', '2022', '2023', '2024', '2025', '2026', '2027'],
    label: '2021 to 2027',
    container: 'Archive',
    read: 'Yes',
    write: 'Yes',
  },
];

export const releaseTable = {
  caption: 'SketchUp releases Skpwright reads and writes',
  columns: { release: 'Release', container: 'Container', read: 'Read', write: 'Write' },
};

/** A library on /get/ and in the front page's list. */
export interface LibraryText {
  id: 'rust' | 'javascript' | 'python' | 'c';
  name: string;
  /** The channel of config.channels whose `live` flag governs the install line; null when there is none. */
  channel: 'crates' | 'npm' | 'pypi' | null;
  /**
   * Shown when the channel is live and its own commands install the tool (Rust).
   * Null otherwise: the command is then the channel's, in ../config.
   */
  installLine: string | null;
  /** Shown when there is no channel or it is not live; followed by the releases link. */
  fromRelease: string;
  /** One sentence on what the package is. */
  about: string;
  /** Where the example's file name and how it runs are stated. */
  exampleCaption: string;
  example: string;
  docs: LinkText;
}

const repo = 'https://github.com/hew3d/skpwright';

export const libraries: readonly LibraryText[] = [
  {
    id: 'rust',
    name: 'Rust',
    channel: 'crates',
    installLine: 'cargo add skpwright',
    fromRelease: 'The crate is skpwright on crates.io.',
    about:
      'The library itself: a pure-Rust crate with two dependencies, a DEFLATE decoder and a JSON parser.',
    exampleCaption: 'Convert chair.skp for SketchUp 2017 and print what that release cannot hold. Every release has a constant, Release::R3 to Release::R2027.',
    example: `use skpwright::{Model, Release, WriteOptions};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let model = Model::read("chair.skp")?;
    let options = WriteOptions::new().release(Release::R2017);
    let notes = model.write("chair-2017.skp", &options)?;
    for note in notes {
        eprintln!("{note}");
    }
    Ok(())
}`,
    docs: { label: 'The SDK guide', href: `${repo}/blob/main/docs/SDK.md` },
  },
  {
    id: 'javascript',
    name: 'JavaScript',
    channel: 'npm',
    installLine: null,
    fromRelease:
      'The npm package is attached to each release as skpwright-<version>.tgz; install it with npm install ./skpwright-<version>.tgz.',
    about:
      'The library compiled to WebAssembly, for Node 22 or later and for browsers. It is what the converter on this site runs.',
    exampleCaption: 'The same conversion in Node, as an ES module.',
    example: `import { readFileSync, writeFileSync } from "node:fs";
import { open } from "skpwright";

const model = open(readFileSync("chair.skp"));
const { bytes, notes, target } = model.convert("2017");
writeFileSync(\`chair-\${target}.skp\`, bytes);
for (const note of notes) {
  console.warn(note);
}
model.free();`,
    docs: { label: 'The package README', href: `${repo}/blob/main/bindings/wasm/README.md` },
  },
  {
    id: 'python',
    name: 'Python',
    channel: 'pypi',
    installLine: null,
    fromRelease:
      'The wheels are attached to each release; install the one for your platform with pip install <file>.whl.',
    about: 'A native module for Python 3.10 and later.',
    exampleCaption: 'The same conversion in Python.',
    example: `import skpwright

model = skpwright.open("chair.skp")
print(model.info.target, "->", "2017")

notes = model.save("chair-2017.skp", "2017")
for note in notes:
    print(note)

# Or in one call, without keeping the model:
# skpwright.convert("chair.skp", "chair-2017.skp", "2017")`,
    docs: { label: 'The package README', href: `${repo}/blob/main/bindings/python/README.md` },
  },
  {
    id: 'c',
    name: 'C',
    channel: null,
    installLine: null,
    fromRelease:
      'The C library is attached to each release as skpwright-c-<platform>-v<version>, with its header, the static and the shared library, and a pkg-config file.',
    about:
      'A plain-C header over the same library, for any language with a C interface.',
    exampleCaption: 'The same conversion in C.',
    example: `#include <stdio.h>
#include "skpwright.h"

int main(void) {
    skpwright_model *m = skpwright_open("chair.skp");
    if (!m) { fprintf(stderr, "%s\\n", skpwright_last_error()); return 1; }
    int code = skpwright_write_target(m, "chair-2017.skp", "2017");
    if (code != 0) fprintf(stderr, "%s\\n", skpwright_last_error());
    else fputs(skpwright_last_notes(m), stderr);
    skpwright_free(m);
    return code;
}`,
    docs: { label: 'The C ABI in the SDK guide', href: `${repo}/blob/main/docs/SDK.md#the-c-abi` },
  },
];

/** The direct downloads of one system; `v` is the library version. */
export interface DownloadText {
  label: string;
  file: (v: string) => string;
}

export const pages = {
  home: {
    title: 'Home',
    description:
      'Convert a SketchUp .skp file between any two releases, 3 to 2027, in your browser. The file is not sent anywhere.',
    heading: 'Convert SketchUp files between every version',
    lead: 'Open a .skp file from any SketchUp release, 3 to 2027, and save it for any other, in your browser, without the file leaving your computer.',
    everyVersion: {
      heading: 'Every version',
      paragraphs: [
        'Skpwright reads and writes the file of every SketchUp release: 3 to 8, and every year from 2013 to 2027. Convert a file saved by a new SketchUp and an old one opens it, and the reverse.',
        'Releases up to 2020 share one file format and 2021 to 2027 another. Skpwright reads both into the same model, so any file converts to any release.',
      ],
      /** After a row's releases in the list. */
      support: { readAndWrite: 'read and write', readOnly: 'read', writeOnly: 'write' },
      link: { label: 'The support table, and what an older release cannot hold', href: '/versions/' },
    },
    cleanRoom: {
      heading: 'Clean-room',
      paragraphs: [
        'SketchUp publishes no specification of its file format. Skpwright worked the format out from files alone.',
        'Every fact in it comes from .skp files, from what SketchUp itself exports from them, and from public knowledge of the two general formats the files are built on. None comes from SketchUp’s SDK, its headers or its code.',
        'The result is an open specification, a library and a body of test files that anyone can check and build on.',
      ],
      link: { label: 'How the format was established', href: '/clean-room/' },
    },
    getIt: {
      heading: 'Get it',
      toolIntro: 'The command-line tool converts a file, or a whole folder of them, on your own computer.',
      /** Before the per-system commands. */
      osLabels: { linux: 'Linux', macos: 'macOS', windows: 'Windows' },
      librariesIntro: 'The same converter is a library for four languages.',
      /** In place of the command of a library with no live channel. */
      fromRelease: 'from the release',
      link: { label: 'All downloads and the library examples', href: '/get/' },
    },
    faq: {
      heading: 'Questions',
      link: { label: 'All questions', href: '/faq/' },
    },
  },

  get: {
    title: 'Get it',
    description:
      'Install the Skpwright command-line tool, or use the library from Rust, JavaScript, Python or C.',
    heading: 'Get Skpwright',
    intro:
      'The converter on the front page needs nothing installed. For many files, large files, or use in a program, install the tool or the library.',
    tool: {
      heading: 'The command-line tool',
      intro:
        'skpwright converts a file, or every .skp file under a folder, to any release, and prints what a file holds.',
      usage: `skpwright convert --to 2017 chair.skp      # writes chair-2017.skp
skpwright convert models                   # every file under models/, into models-2027/
skpwright convert --to 8 --dry-run house.skp   # what release 8 cannot hold; writes nothing
skpwright model house.skp                  # what the file holds`,
      os: {
        linux: {
          heading: 'Linux',
          downloadsIntro:
            'Or download a build. The binary is static and runs on any distribution.',
          downloads: [
            { label: 'x86_64', file: (v: string) => `skpwright-x86_64-unknown-linux-musl-v${v}.tar.gz` },
            { label: 'arm64', file: (v: string) => `skpwright-aarch64-unknown-linux-musl-v${v}.tar.gz` },
            { label: 'Debian and Ubuntu, x86_64', file: (v: string) => `skpwright_${v}_amd64.deb` },
            { label: 'Debian and Ubuntu, arm64', file: (v: string) => `skpwright_${v}_arm64.deb` },
            { label: 'Fedora and RHEL, x86_64', file: (v: string) => `skpwright-${v}-1.x86_64.rpm` },
            { label: 'Fedora and RHEL, arm64', file: (v: string) => `skpwright-${v}-1.aarch64.rpm` },
          ] as readonly DownloadText[],
          note: null as string | null,
        },
        macos: {
          heading: 'macOS',
          downloadsIntro: 'Or download a build.',
          downloads: [
            { label: 'Apple silicon', file: (v: string) => `skpwright-aarch64-apple-darwin-v${v}.tar.gz` },
            { label: 'Intel', file: (v: string) => `skpwright-x86_64-apple-darwin-v${v}.tar.gz` },
          ] as readonly DownloadText[],
          note: null as string | null,
        },
        windows: {
          heading: 'Windows',
          downloadsIntro: 'Or download a build.',
          downloads: [
            { label: 'x86_64', file: (v: string) => `skpwright-x86_64-pc-windows-msvc-v${v}.zip` },
            { label: 'arm64', file: (v: string) => `skpwright-aarch64-pc-windows-msvc-v${v}.zip` },
          ] as readonly DownloadText[],
          note: 'The Windows downloads are not signed. Windows may show a SmartScreen warning the first time skpwright.exe runs; choose "More info", then "Run anyway".' as
            | string
            | null,
        },
      },
      /** The link under each system's downloads. */
      releaseLink: 'Download from the latest release',
      checksums:
        'Every file has a .sha256 beside it, holding the line sha256sum prints.',
    },
    library: {
      heading: 'The library',
      intro:
        'One library sits behind the tool, the packages and this site. Each example converts chair.skp for SketchUp 2017.',
      /** The link after a library's `fromRelease` sentence. */
      releaseLink: 'The latest release',
    },
    license: {
      heading: 'License',
      paragraphs: [
        'Skpwright is free software under the GNU General Public License, version 3 only. You may use it for any purpose, commercial work included.',
        'A program that includes the library and is distributed must be offered under the same license. A separate commercial license may be offered later.',
      ],
      link: { label: 'Licensing', href: '/licensing/' },
    },
  },

  versions: {
    title: 'Versions',
    description:
      'The SketchUp releases Skpwright reads and writes, 3 to 2027, and what converting to an older release leaves out.',
    heading: 'Versions',
    intro: [
      'Skpwright reads and writes the file of every SketchUp release. SketchUp numbered its releases 3 to 8 and then by year from 2013, so there are no releases 9 to 12.',
      'There are two file formats. Releases 3 to 8 and 2013 to 2020 use the stream container: one stream of records. Releases 2021 to 2027 use the archive container: a ZIP archive of tagged records. A file written for one of those seven years is the file one build of that year’s SketchUp saves, with the build’s version label, model revision and records.',
    ],
    tableNote:
      'A file of either container converts to any release in the table.',
    drops: {
      heading: 'What converting to an older release leaves out',
      intro:
        'A release cannot hold what SketchUp added after it. Skpwright leaves that content out and lists each thing it left out as a note, in the converter under "Not carried into" and from the tool on the terminal. Geometry, components and groups, materials and layers are carried into every release. The older the release, the less else it stores: some settings are written at their defaults and some details are left out, and each is listed.',
      sections: [
        {
          heading: 'Into 2020 or earlier',
          paragraphs: [
            'The stream container has no place for what SketchUp added after 2017: hatch patterns, physically based material properties, environments, the coordinate reference system, snaps, and the results of Solid Tools. Layer folders are kept from 2020 on, and a layer’s line style from 2019 on.',
            'A release before 2017 stores no persistent ids, so SketchUp assigns new ones when it opens the file.',
          ],
        },
        {
          heading: 'Into 2021 to 2027',
          paragraphs: [
            'A file for one of these years holds what that year’s SketchUp saves. Layer folders are kept from 2022 on and physically based material properties from 2025 on. Hatch patterns, environments, the coordinate reference system, snaps and the results of Solid Tools are kept only in 2027. What a year does not hold is left out, with a note for each kind.',
          ],
        },
        {
          heading: 'Into release 3',
          paragraphs: [
            'Release 3 is the oldest and holds the least. A file written for it has no attribute dictionaries, texture placements, styles or preview image, among others. The notes list every one.',
          ],
        },
        {
          heading: 'Thumbnails',
          paragraphs: [
            'A converted file carries the thumbnail of the file it came from, where the release stores one. SketchUp draws a new thumbnail the next time it saves the file.',
          ],
        },
      ],
    },
    evidence: {
      text: 'The evidence behind each release is in the support matrix of the project README.',
      link: { label: 'Support matrix', href: `${repo}#support-matrix` },
    },
  },

  cleanRoom: {
    title: 'Clean-room',
    description:
      'How Skpwright established the SketchUp file format from files alone, with no SketchUp SDK or code.',
    heading: 'Clean-room',
    /** Under the box drawing in the second section: two lines of facts. */
    drawingCaption: ['1 m = 39.37007874015748 in', '8 vertices / 12 edges / 6 faces'],
    sections: [
      {
        heading: 'What clean-room means here',
        paragraphs: [
          'SketchUp’s file format has no public specification. Skpwright wrote one, from the files.',
          'Every fact in Skpwright comes from one of three places: .skp files, what SketchUp itself exports from those files, and public knowledge of the two general formats the files are built on: the serialization of Microsoft’s MFC library for releases up to 2020, and ZIP for 2021 and later. None comes from SketchUp’s SDK, its headers, its constants or its code.',
          'That matters to anyone who builds on it. The specification and the library hold no code and no knowledge taken from the SDK, and every claim cites files that anyone can examine.',
        ],
      },
      {
        heading: 'How a fact is established',
        paragraphs: [
          'Most facts come from pairs of files that differ by one change. A model is saved, one thing is changed, and it is saved again. What differs between the two files is how the format records that change.',
          'The models are drawn from the origin, along the axes, with typed dimensions: a line of exactly one meter, a box of exactly one meter a side. The coordinates are then known in advance and can be searched for in the bytes.',
          'SketchUp’s own exports are the check. A file’s COLLADA export gives the coordinates, connectivity, colors and texture coordinates the reader must reproduce. A one-meter box must come out as 8 vertices, 12 edges and 6 faces.',
          'A finding that is inferred and not yet verified is marked as a candidate in the specification.',
        ],
      },
      {
        heading: 'Where the evidence is',
        paragraphs: [
          'The specification states each layout and cites the files and offsets it came from. The corpus holds those files: authored pairs, a set of files for every release, and SketchUp’s exports of them. The test suite reads every corpus file, writes it back and compares the result with the file. Where the corpus holds SketchUp’s export of a model, the suite compares what it read with the export too.',
        ],
        links: [
          { label: 'The format specification', href: `${repo}/blob/main/docs/SKP_FORMAT.md` },
          { label: 'The corpus', href: `${repo}/tree/main/corpus` },
          { label: 'How the project was built and tested', href: `${repo}/blob/main/docs/DEVELOPMENT.md` },
        ] as readonly LinkText[],
      },
    ],
  },

  faq: {
    title: 'FAQ',
    description:
      'Questions about converting SketchUp files with Skpwright: privacy, versions, what a conversion leaves out, licensing.',
    heading: 'Questions',
  },

  privacy: {
    title: 'Privacy',
    description:
      'Skpwright converts your file in your browser. The file is not sent anywhere, and the site sets no cookie.',
    heading: 'Privacy',
    statements: [
      {
        heading: 'Your file stays on your computer',
        text: 'The converter is code that runs in your browser. It reads the file you open and writes the converted file there. The file is not sent anywhere.',
      },
      {
        heading: 'No cookies and no storage',
        text: 'The site sets no cookie and stores nothing in your browser.',
      },
      {
        heading: 'Nothing from other sites',
        text: 'The site loads no script, font or image from any other site.',
      },
      {
        heading: 'No analytics',
        text: 'The site has no analytics and does not track visits.',
      },
      {
        heading: 'What the host receives',
        text: 'The site is hosted by Cloudflare. Like any web host, Cloudflare receives the ordinary data of each page request: your network address, the address of the page, and your browser’s identifying string. The site’s owner does not use that data.',
      },
    ],
    /** Shown only when the "Open in Hew" button is on (config.hewHandoff). */
    hew: {
      heading: 'Open in Hew',
      text: 'The Open in Hew button opens app.hew3d.com in a new tab and passes the file to that page from this one, in your browser. Nothing is uploaded to Skpwright or to any server. Once you press the button, you are using the Hew page, which has its own terms.',
    },
    check: {
      heading: 'Check it yourself',
      intro: 'You do not have to take this on trust.',
      steps: [
        'Open the front page and wait until the converter says it is ready and that nothing more will be loaded.',
        'Disconnect from the network.',
        'Open a file and convert it.',
      ],
      outro:
        'The conversion works with no connection, because nothing is sent. The site’s response headers also tell the browser to let the page’s code fetch only from this site, and the source of the site and of the converter is public.',
      link: { label: 'Source on GitHub', href: repo },
    },
  },

  licensing: {
    title: 'Licensing',
    description:
      'Skpwright is licensed under GPL-3.0-only. A separate commercial license may be offered later, for programs that cannot take those terms.',
    heading: 'Licensing',
    sections: [
      {
        heading: 'GPL-3.0-only',
        paragraphs: [
          'The library, the command-line tool, the C library, the JavaScript and Python packages and this site are free software under the GNU General Public License, version 3 only.',
          'You may use them for any purpose, commercial work included.',
        ],
      },
      {
        heading: 'What the license asks of a program that uses the library',
        paragraphs: [
          'A program that includes or links the library and is distributed to others must be offered to them under GPL-3.0, with its source code. That holds for every form of the library: the Rust crate, the C library, the npm package and the Python package.',
          'A program you write and do not distribute carries no such condition.',
          'This is a summary and not legal advice. The license text governs.',
        ],
        link: { label: 'The license text', href: `${repo}/blob/main/LICENSE` },
      },
      {
        heading: 'Commercial licensing',
        paragraphs: [
          'Today the GPL is the only license Skpwright is offered under. A separate commercial license may be offered later, for a program that cannot be distributed under the GPL, such as a closed-source product.',
        ],
        /** Followed by the address as a mailto link, when config.licensingContact is set. */
        contact: 'To ask about one, write to',
        /** Shown in place of `contact` while config.licensingContact is null. */
        noContact: 'The contact address for commercial licensing is not yet listed here.',
      },
    ],
  },

  notFound: {
    title: 'Page not found',
    description: 'This page does not exist.',
    heading: 'Page not found',
    body: 'There is no page at this address.',
    homeLink: 'Go to the home page',
  },
};
