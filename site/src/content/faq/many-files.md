---
question: "How do I convert many files?"
order: 11
---

With the command-line tool. The page converts one file at a time; the
tool converts every `.skp` file under a folder in one run:

    skpwright convert --to 2017 models

That writes each file to the same place under a new folder,
`models-2017`, and leaves the originals as they are. A file that fails
is reported and the rest are still converted.

[Get the tool](/get/).
