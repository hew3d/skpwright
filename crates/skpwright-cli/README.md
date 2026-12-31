<img src="https://raw.githubusercontent.com/hew3d/skpwright/main/brand/banner.png" alt="Skpwright" width="560">

# skpwright-cli

Command-line tool for SketchUp `.skp` files, built on
[skpwright](https://crates.io/crates/skpwright) — clean-room, no Trimble
SDK anywhere in its lineage. It reads and writes every SketchUp `.skp` release: 3 to 8 and 2013 to
2027. Installs as the `skpwright` binary:

```
cargo install skpwright-cli

skpwright convert chair.skp        # chair-2027.skp, the latest release
skpwright convert --to 8 chair.skp # chair-8.skp, for SketchUp 8
skpwright convert --to 2023 chair.skp # chair-2023.skp, for SketchUp 2023
skpwright convert models           # every .skp under models/, into models-2027/
skpwright convert -n --to 8 chair.skp # what release 8 cannot hold; writes nothing
skpwright model   house.skp        # what the file holds
skpwright id      house.skp        # version and model identifier, from the header
skpwright json    house.skp        # the model as a JSON document
skpwright build house.json out.skp # the file of a JSON document
skpwright mesh    house.skp        # meshes and the composed scene as JSON
skpwright verify  house.skp        # check a file record by record
skpwright validate house.skp       # what SketchUp refuses or changes
skpwright copy    in.skp out.skp   # rewrite a file byte for byte
```

```
skpwright [global options] <command> [options] <file>...
```

Global options (`--quiet`, `--help`, `--version`) come before the
command, a command's own options after it, and the files last.
`skpwright --help` lists the commands; `skpwright <command> --help` says
what each takes and shows it in use. The exit status is 0 when the
command ran, 1 when a file could not be read or written, 2 when the
command line was not understood, and 3 when `validate` found something
SketchUp refuses or changes.

`convert` checks a model before it writes it: a file holding something
the SketchUp of the release does not open is not written, and
`--unchecked` writes it all the same.

`convert` also takes a directory and converts every `.skp`
file under it into an output directory with the same layout, and
`--dry-run` (`-n`) converts in memory and writes nothing. What a release
cannot hold is listed as notes on stderr.

`json` prints a model as one JSON document, which `build` writes back
as a file. The document can be edited, or written by hand:

```
skpwright json house.skp > house.json
skpwright build --to 2017 house.json house-edited.skp
```

`build` writes release 2027 unless `--to` names another, and `--force`
(`-f`) replaces the output. Its options come before the two files. A
document that does not load fails with the place in it, such as
`/materials/0/color`, and nothing is written. `json --no-binary` prints
each byte value as its length, for reading and comparing; that
document does not load.

The crate also has a library target, which exists for the binary and its
tests. It is not a supported API.

The format specification and evidence corpus live in the
[repository](https://github.com/hew3d/skpwright).

## License

GPL-3.0-only.
