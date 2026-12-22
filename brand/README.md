# Skpwright brand assets

The Skpwright logo: the mark, the wordmark, the two together, and the
icons and images made from them. These files are the masters. The
wordmark is outlined in every SVG, so no file needs a font, a
stylesheet or another file to draw.

## Files

| File | What it is | Size |
| --- | --- | --- |
| `mark.svg`, `mark-dark.svg` | The mark with two tails, for light and for dark grounds | 96 × 96 |
| `mark-small.svg`, `mark-small-dark.svg` | The mark with one tail, for sizes under 32 px | 96 × 96 |
| `lockup.svg`, `lockup-dark.svg` | The mark and the wordmark in a row | 554 × 128 |
| `wordmark.svg`, `wordmark-dark.svg` | The wordmark alone | 413 × 88 |
| `icon.svg` | The two-tail mark on an ink square, for a tile that may sit on any ground | 64 × 64 |
| `icon-small.svg` | The same with the one-tail mark | 64 × 64 |
| `mark.png`, `mark-dark.png`, `mark-small.png`, `mark-small-dark.png` | Transparent renders of the marks | 192 × 192 |
| `lockup.png`, `lockup-dark.png` | Transparent renders of the lockups | 1108 × 256 |
| `wordmark.png`, `wordmark-dark.png` | Transparent renders of the wordmarks | 826 × 176 |
| `icon.png`, `icon-small.png` | Renders of the icons | 256 × 256, 64 × 64 |
| `banner.png` | The light-ground lockup on paper `#FBFCFB` with a 1 px `#C9D0CE` edge | 1120 × 280 |
| `social.png` | The light-ground lockup on vellum `#EEF1F0`, with the dovetail strip along the foot | 1280 × 640 |
| `LICENSE` | The legal code of CC BY 4.0 | |

A file without `-dark` in its name is drawn for a light ground. The
`-dark` files are drawn for a dark one.

The repository's README shows `lockup.svg` and `lockup-dark.svg`,
switched by the reader's color scheme. The package READMEs show
`banner.png`, and the crates' pages on docs.rs show `icon.png` and
`icon-small.png`. The site's icon, `site/public/brand/logo.svg`, is a
copy of `icon-small.svg`, and a test holds the two equal.

Every published package version points at these files by path. Do not
rename or remove a file here.

## The mark

The mark is two interlocking pieces in a square of six units by six.
On the 96 grid of `mark.svg` one unit is 12, and the pieces span 12 to
84.

| Form | Piece | Path |
| --- | --- | --- |
| Two tails | Upper | `M12 12H84V44H72L75 62H57L60 44H36L39 62H21L24 44H12z` |
| Two tails | Lower | `M12 48H19.33L16.33 66H43.67L40.67 48H55.33L52.33 66H79.67L76.67 48H84V84H12z` |
| One tail | Upper | `M12 12H84V44H60L63 62H33L36 44H12z` |
| One tail | Lower | `M12 49H30.17L27.17 67H68.83L65.83 49H84V84H12z` |

Use two tails where the mark is drawn 32 px or larger, and one tail
below that.

The dovetail strip repeats a tile 18 wide and 20 tall: upper piece
`M0 0H18V7H12L13 13H5L6 7H0z`, lower piece
`M0 8.25H4.54L3.5 14.5H14.5L13.46 8.25H18V20H0z`.

## Colors

| Ground | Upper piece, "skp" | Lower piece, "wright" |
| --- | --- | --- |
| Light | ink `#10151A` | vermilion `#C42D17` |
| Dark | `#EEF1F0` | `#FF6A4D` |

The icons draw the dark-ground colors on an ink square, `#10151A`.

## The wordmark

The wordmark is "skpwright" in lower case, set in Archivo Expanded
ExtraBold (weight 800) with tracking of −0.02em. "skp" takes the upper
piece's color and "wright" the lower piece's.

## The lockup

The lockup is the mark, a gap and the wordmark in a row. Its
proportions are set against the mark's box: the square of the mark
with a third of a unit on each side, 80 of the 96 grid.

| Part | Share of the box's side | In `lockup.svg` |
| --- | --- | --- |
| Box | 1 | 112 |
| Gap between the box and the wordmark | 28/112 | 28 |
| Wordmark's font size | 66/112 | 66 |

The wordmark's line, at a line height of 1, is centered on the box.

## Clear space

Keep one unit clear on every side of the mark's square, and one unit
to the right of the wordmark's ink. One unit is a sixth of the square,
which is 15% of the mark's box.

Each file here holds a margin already:

| File | Margin |
| --- | --- |
| `mark*.svg` | One unit on every side: 12 on the 96 grid |
| `lockup*.svg` | 8 beyond the box at the left, top and bottom, which is 13.6 beyond the square where one unit is 16.8. To the right of the wordmark's ink, 16.8 |
| `wordmark*.svg` | 13.2 on every side of the ink |

The lockup's margin at the left, top and bottom is 3.2 short of one
unit. Add at least that much when you place it against other content.

## License

Everything in this directory, including the PNG renders, is licensed
under [Creative Commons Attribution 4.0 International](LICENSE)
(CC BY 4.0), © Kurt Granroth. You may share and adapt these files for
any purpose, including commercially, as long as you give credit and
indicate changes.

This applies to the brand assets only; the rest of the repository
stays under [GPL-3.0-only](../LICENSE). The CC license does not grant
trademark rights: the name "Skpwright" and its mark may not be used to
suggest that your work is the official Skpwright or endorsed by it.
