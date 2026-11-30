---
question: "Why does Windows warn about the download?"
order: 12
---

Because the Windows builds are not signed, and Windows may show a
SmartScreen warning for an unsigned program. To run it, choose
"More info", then "Run anyway".

Each download has a `.sha256` file beside it, so you can check that the
file is the one the project built. The source is public, and
`cargo install skpwright-cli` builds the tool from it on your own
machine.
