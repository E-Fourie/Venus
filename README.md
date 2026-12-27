<img src="assets/logo.svg" width="96" alt="">

# Venus

Convert the files you've selected in Finder, from [Raycast](https://raycast.com). Images to any image type, documents,
slides and sheets to PDF, and PDFs to images. The copy is saved next to the original.

## Install

Needs a Mac with Raycast, Node.js 22+ (`brew install node`) and Apple's command line tools (`xcode-select --install`).

```bash
git clone https://github.com/E-Fourie/Venus.git
cd Venus
./install.sh
```

Press Ctrl-C when it says it's ready; it stays installed, as **Convert Files**. To update, `git pull` and run it again.

## Use it

Click one or more files in Finder, then open Raycast.

| Command | What it does |
| --- | --- |
| Convert File | Lists every type the selection can become; pick one. Several images can also become **One PDF**. |
| Convert to PDF / JPG / PNG | The same in one step. |

| From | To |
| --- | --- |
| Images (JPG, PNG, HEIC, WebP, AVIF, TIFF, GIF, BMP, SVG, PSD, camera raw, icons) | JPG, PNG, PDF, WebP, HEIC, AVIF, TIFF, GIF, BMP |
| Word and other documents (docx, doc, rtf, odt, txt, html, Pages) | PDF |
| Slides (pptx, ppt, Keynote) and sheets (xlsx, xls, csv, Numbers) | PDF |
| PDF | JPG or PNG, one per page at 200 dpi |

The copy is saved next to the original with the same name. If that name is taken it becomes `name 2.jpg`; nothing is
ever replaced, and the original isn't touched. Everything happens on your Mac.

Documents go through Word, PowerPoint or Excel when you have them, otherwise Pages, Keynote or Numbers, otherwise
LibreOffice. **The first time, macOS asks whether Raycast may control that app, and the app may ask for access to a
folder: allow both.** Office documents are converted from a copy, so ones you have open aren't touched.

## Working on it

`npm run dev` reloads it in Raycast as you edit. `npm run selftest` tries every conversion on your Mac.

- `helper/convert.swift`: images and PDFs, using what's built into macOS
- `src/lib/office.ts`: documents, slides and sheets, through the apps you have
- `src/lib/targets.ts`: what each type can become, and the names of the copies
