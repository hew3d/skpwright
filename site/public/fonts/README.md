# Fonts

The site's five font files and their two license texts. The site
serves them from its own origin, and `src/styles/fonts.css` declares
them. The five files total 174,636 bytes.

Every file is an unmodified copy of its source. No font package is a
dependency: each file was downloaded once and committed.

## Files

| File | Source | Bytes | SHA-256 |
| --- | --- | --- | --- |
| `ArchivoExpanded-ExtraBold.woff2` | `fonts/webfonts/` of `github.com/Omnibus-Type/Archivo` at commit `2111276` | 53,308 | `513cbc434e515858d67a16c4085261652fd615c50740970416b5a1a8f409ede2` |
| `IBMPlexSansVar-Roman-Latin1.woff2` | `fonts/split/woff2/` of npm `@ibm/plex-sans-variable` 1.0.0 | 68,044 | `c9b893129ff599a5ac0e396344631ba5814bec464b5616b985bdc294c82b44e9` |
| `IBMPlexMono-Regular-Latin1.woff2` | `fonts/split/woff2/` of npm `@ibm/plex-mono` 2.5.0 | 17,544 | `e8993d946649b9d01abb1ed06d574b19d8ea3e66b5c3948602db335c44c18e56` |
| `IBMPlexMono-Medium-Latin1.woff2` | the same | 17,868 | `41201b658a328b9d00368215c2f1102770f80b15952ab82631e4006255e6365d` |
| `IBMPlexMono-SemiBold-Latin1.woff2` | the same | 17,872 | `b7acd05041ab65f3b7039e218ddd893065e11a07e85ea85019473152a51b6b7d` |

One file is renamed. The Plex Sans package calls its file
`IBM Plex Sans Var-Roman-Latin1.woff2`; here the name has no spaces,
and the contents are the same bytes.

## Licenses

All five files are under the SIL Open Font License 1.1, which requires
the copyright notice and the license to travel with the files.

| Text | Covers | Source |
| --- | --- | --- |
| `Archivo-OFL.txt` | The Archivo file | `OFL.txt` of the Archivo repository |
| `Plex-OFL.txt` | The four Plex files | The license of the Plex packages |

The Plex license reserves the name "Plex" to unmodified copies. A
subset or any other edit of a Plex file must not be shipped under that
name.

## How the faces are declared

| Family in CSS | Weight | File |
| --- | --- | --- |
| `Archivo Expanded` | 800 | `ArchivoExpanded-ExtraBold.woff2` |
| `IBM Plex Sans` | 400 to 600 | `IBMPlexSansVar-Roman-Latin1.woff2` |
| `IBM Plex Mono` | 400 | `IBMPlexMono-Regular-Latin1.woff2` |
| `IBM Plex Mono` | 500 | `IBMPlexMono-Medium-Latin1.woff2` |
| `IBM Plex Mono` | 600 | `IBMPlexMono-SemiBold-Latin1.woff2` |

The Archivo file holds one width and one weight of the family, so it
is declared as the family `Archivo Expanded` at weight 800 and not as
a width of `Archivo`. The Plex Sans file is variable, with weights 100
to 700, and is declared once for the range the site uses.

No declaration has a `local()` source. A copy of a font installed on
the visitor's machine is never used in place of the file served here.

## Replace a file

Download the new file from its source, check that every character of
the site's text is still in it (`pnpm test` does), and update the
version, the byte count and the hash in this file. The tests name the
five files, so a file added or renamed needs its test changed too.
