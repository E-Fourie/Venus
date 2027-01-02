<img src="assets/logo.svg" width="96" alt="">

# Venus

Converts almost anything on a Mac: images, documents, 3D and CAD models, image sizes, text case and time zones. It also
compresses, combines and splits PDFs, and converts DNA files. Use it
as an app, from [Raycast](https://raycast.com), in a terminal, or from an assistant such as Claude.

## Install

Needs a Mac with Apple silicon (M1 or newer) and macOS 12 or newer. Paste this into Terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/E-Fourie/Venus/main/install.sh | bash
```

If you have Raycast, Venus adds itself there.

**Updates.** Venus asks GitHub once a day whether there's a newer version, and shows an **Update** button when there is.
It downloads the release, checks it against the release's checksum, swaps itself over and reopens; the Raycast part
updates with it. You can also run **Update Venus** in Raycast or `venus update` in a terminal. Turn the daily check off
in the **Venus** menu. Nothing about you or your files is sent. The checksum catches damaged downloads; what protects
you from anyone else's version is that only the owner's GitHub account can publish releases here.

You can also download [Venus.dmg](https://github.com/E-Fourie/Venus/releases/latest) and drag Venus to Applications.
macOS will then say it can't check who made it, because it isn't signed with a paid Apple developer account. Open it
once, then allow it in System Settings → Privacy & Security.

## What it converts

| From | To |
| --- | --- |
| Images (JPG, PNG, HEIC, WebP, AVIF, TIFF, GIF, BMP, SVG, PSD, camera raw, icons) | JPG, PNG, PDF, WebP, HEIC, AVIF, TIFF, GIF, BMP |
| Any image, to a size | A percentage, pixels, or a file size such as 500 KB |
| Several PDFs and images | One PDF |
| PDF | JPG or PNG, one per page |
| PDF, still a PDF | Compressed (to a size such as 2 MB if you like), split, turned, or with pages pulled out or deleted |
| Word and other documents, slides, sheets | PDF |
| 3D and CAD (STL, OBJ, 3MF, STEP, IGES, BREP, GLB, glTF, PLY, OFF) | STL, 3MF, STEP, OBJ, IGES, DXF, GLB, PLY, BREP, OFF |
| DNA, RNA and protein (SnapGene `.dna`, GenBank, EMBL, FASTA, FASTQ, Sanger `.ab1`, also gzipped) | FASTA `.fa`, GenBank, GFF3, CSV, FASTQ, the reverse complement, RNA, DNA, protein |
| Text | UPPERCASE, lowercase, Title Case, Sentence case, camelCase, PascalCase, snake_case, CONSTANT_CASE, kebab-case and more |
| A time | The same time in every time zone, Australian states first, allowing for daylight saving |

Select several files of the same type to convert them all at once. If they're different types, Venus asks you to select
one type. Combining into one PDF and resizing images work with a mix.

Copies are saved next to the original with the same name. If that name is taken it becomes `name 2.jpg`; nothing is ever
replaced, and originals aren't touched. Everything happens on your Mac.

**PDFs.** Compressing makes the pictures lighter and leaves text and drawings sharp, so a PDF that's only text may not get
much smaller. Deleted pages are really gone from the copy, along with their links, notes and form answers. Combining
keeps links and forms but not the table of contents. PDFs that need a password to open can't be used.

**DNA.** In a FASTA file with one sequence, the header is the file's name. Files with several keep each one's own name.
GenBank copies keep the features but not references or organism details. Protein uses the genes marked in the file, or
the whole sequence from its first base if none are, with the standard genetic code.

**CAD.** STEP, IGES and BREP keep their true curves when converted to each other. Models made of triangles, like STL,
can become STEP too, but stay made of flat facets, because the original curves aren't in the file. Files without units,
like STL and OBJ, are taken to be in millimetres. SolidWorks, Fusion and DWG files are private formats: export STEP or
DXF from the program first.

**Documents** go through Word, PowerPoint or Excel when you have them, otherwise Pages, Keynote or Numbers, otherwise
LibreOffice. The first time, macOS asks whether Venus (or Raycast) may control that app, and the app may ask for access to
a folder: allow both. They work from a copy, so documents you have open aren't touched.

## In Raycast

| Command | What it does |
| --- | --- |
| Convert File | Lists everything the files selected in Finder can become |
| Resize Image | Pick or type a size: `50%`, `1200`, `1200x800`, `500 KB` |
| PDF Tools | Compress, combine, split, turn, pull out or delete pages |
| Change Case | Every style of the text you've selected or copied; Enter pastes it |
| Convert Time | Type `3pm Friday Sydney to London` |
| Convert to PDF / JPG / PNG | One step |

## In a terminal

Choose **Venus → Add the "venus" Command** in the app, then:

```bash
venus photo.heic --to jpg
venus part.step --to stl
venus resize photo.jpg 500kb
venus compress report.pdf --size 2mb
venus combine cover.pdf scan.jpg report.pdf
venus extract report.pdf 1-3,5
venus plasmid.dna --to fa
venus revcomp plasmid.gb
venus case snake "Some Text"
venus time "3pm Friday Sydney to London"
venus time 3pm --all
venus --help
```

## With Claude

For Claude Code: `claude mcp add venus -- /Applications/Venus.app/Contents/MacOS/Venus mcp`

For Claude Desktop and others, choose **Venus → Copy MCP Settings** in the app and paste it into their MCP settings.

## Working on it

- `core/`: the app, command line and MCP server, one Rust program. `cargo test` runs anywhere.
- `core/src/pdf.rs`: the PDF tools; `core/src/dna.rs`: sequences
- `helpers/image.swift`: images, and PDFs to and from images, using what's built into macOS
- `helpers/cad.cpp`: STEP, IGES and BREP, using [OpenCascade](https://dev.opencascade.org) (LGPL 2.1 with its exception)
- `raycast/`: the Raycast extension, which asks the app to do everything
- `mac/app.sh`: builds the app and disk image on a Mac. The first time takes a while, for OpenCascade.

The helpers start when there's something to convert and stop when it's done, so nothing stays in memory. A new version in
`core/Cargo.toml` on `main` is built, tried on a Mac and released by GitHub Actions.

## Licence

Made by Elliott Fourie, under the [MIT licence](LICENSE). CAD support is [Open CASCADE Technology](https://dev.opencascade.org),
under LGPL 2.1 with its exception. The app carries the licences of everything it's built with: **Venus → Licences**.
