# openskp-cli

Command-line tool for SketchUp `.skp` files, built on
[openskp](https://crates.io/crates/openskp) — clean-room, no Trimble
SDK anywhere in its lineage. It reads and writes every SketchUp `.skp` release: 3 to 8, 2013 to
2017 and 2026. Installs as the `openskp` binary:

```
cargo install openskp-cli

openskp convert chair.skp        # 2026 in, chair-2017.skp out (and the reverse)
openskp convert --to 8 chair.skp # chair-8.skp, for SketchUp 8
openskp model   house.skp        # what the file holds
openskp id      house.skp        # version and model identifier, from the header
openskp json    house.skp        # the whole model as JSON
openskp mesh    house.skp        # meshes and the composed scene as JSON
openskp verify  house.skp        # check a file record by record
openskp copy    in.skp out.skp   # rewrite a file byte for byte
```

```
openskp [global options] <command> [options] <file>...
```

Global options (`--quiet`, `--help`, `--version`) come before the
command, a command's own options after it, and the files last.
`openskp --help` lists the commands; `openskp <command> --help` says
what each takes and shows it in use. The exit status is 0 when the
command ran, 1 when a file could not be read or written, and 2 when the
command line was not understood.

The format specification and evidence corpus live in the
[repository](https://github.com/hew3d/openskp).

## License

GPL-3.0-only.
