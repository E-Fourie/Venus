<img src="assets/logo.svg" width="96" alt="">

# Venus

Converts almost anything on a Mac: images, documents, 3D and CAD models, image sizes, text case and time zones. Use it
as an app, from [Raycast](https://raycast.com), in a terminal, or from an assistant such as Claude.

## Install

Needs a Mac with Apple silicon (M1 or newer) and macOS 12 or newer. Paste this into Terminal:

```bash
curl -fsSL https://raw.githubusercontent.com/E-Fourie/Venus/main/install.sh | bash
```

If you have Raycast, Venus adds itself there. To update, run the same line again; the Raycast part updates with it.

You can also download [Venus.dmg](https://github.com/E-Fourie/Venus/releases/latest) and drag Venus to Applications.
macOS will then say it can't check who made it, because it isn't signed with a paid Apple developer account. Open it
once, then allow it in System Settings → Privacy & Security.

## What it converts

| From | To |
| --- | --- |
| Images (JPG, PNG, HEIC, WebP, AVIF, TIFF, GIF, BMP, SVG, PSD, camera raw, icons) | JPG, PNG, PDF, WebP, HEIC, AVIF, TIFF, GIF, BMP |
| Any image, to a size | A percentage, pixels, or a file size such as 500 KB |
| Several images | One PDF |
| PDF | JPG or PNG, one per page |
| Word and other documents, slides, sheets | PDF |
| 3D and CAD (STL, OBJ, 3MF, STEP, IGES, BREP, GLB, glTF, PLY, OFF) | STL, 3MF, STEP, OBJ, IGES, DXF, GLB, PLY, BREP, OFF |
| Text | UPPERCASE, lowercase, Title Case, Sentence case, camelCase, PascalCase, snake_case, CONSTANT_CASE, kebab-case and more |
| A time | The same time anywhere, allowing for daylight saving |

Copies are saved next to the original with the same name. If that name is taken it becomes `name 2.jpg`; nothing is ever
replaced, and originals aren't touched. Everything happens on your Mac.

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
| Change Case | Every style of the text you've selected or copied; Enter pastes it |
| Convert Time | Type `3pm Friday Sydney to London` |
| Convert to PDF / JPG / PNG | One step |

## In a terminal

Choose **Venus → Add the "venus" Command** in the app, then:

```bash
venus photo.heic --to jpg
venus part.step --to stl
venus resize photo.jpg 500kb
venus case snake "Some Text"
venus time "3pm Friday Sydney to London"
venus --help
```

## With Claude

For Claude Code: `claude mcp add venus -- /Applications/Venus.app/Contents/MacOS/Venus mcp`

For Claude Desktop and others, choose **Venus → Copy MCP Settings** in the app and paste it into their MCP settings.

## Working on it

- `core/`: the app, command line and MCP server, one Rust program. `cargo test` runs anywhere.
- `helpers/image.swift`: images and PDFs, using what's built into macOS
- `helpers/cad.cpp`: STEP, IGES and BREP, using [OpenCascade](https://dev.opencascade.org) (LGPL 2.1 with its exception)
- `raycast/`: the Raycast extension, which asks the app to do everything
- `mac/app.sh`: builds the app and disk image on a Mac. The first time takes a while, for OpenCascade.

The helpers start when there's something to convert and stop when it's done, so nothing stays in memory. A new version in
`core/Cargo.toml` on `main` is built, tried on a Mac and released by GitHub Actions.
