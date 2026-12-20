# Simple mode

The window that opens first is meant for people who use LegatorOCR now and then. It asks two
questions and does the rest. Everything the full window offers is still there, one click away.

[Română](SIMPLE-MODE.ro.md) · accessibility: [ACCESSIBILITY.md](../ACCESSIBILITY.md)

## The three screens

1. **Files.** Drop a PDF, scans or photos into the window, or press *Choose files…*. A folder works too.
2. **Two quick questions.**
   *What kind of document is it?* (printed document, book, newspaper or magazine, form or table,
   old or worn document, photo taken with a phone). The answer sets the cleaning, the page
   cutting and the layout settings that suit it.
   *Which formats do you want?* Tick one or more: Word, PDF with searchable text, plain text,
   OpenDocument, Excel, e-book; *More formats* adds HTML and Markdown. The button *Convert* stays
   in view at the foot of the window and says what it will make.
3. **Result.** The pages are read on your computer (nothing is sent anywhere). The documents are
   written next to the pages you gave, or into the folder you chose; a file that already exists
   is never replaced (the new one gets `(2)` in its name).

The language is recognised page by page among Romanian, English and French, so a mixed batch
needs no setting. *More options* lets you fix the language yourself (also two at once, e.g.
Romanian and English).

## Looking at the result and correcting it

The result has three tabs.

* **Correct.** The page picture is on the left (with a frame round the words the program was
  unsure about) and its text on the right. Correct the text as in any editor. A pause of about a
  second and a half after typing is enough: the files are written again by themselves, there is
  no *Save* button. *Next doubtful word* jumps to the next word marked as uncertain.
* **Preview.** How each chosen format will look: the page for PDF, the text for TXT and Markdown,
  the headings, paragraphs and tables for Word, OpenDocument, e-book and HTML, the tables for
  Excel. The look in the real program (Word, LibreOffice) can differ in details.
* **Files.** Each file with *Open* and *Show in folder*.

A PDF cannot be rewritten at every key press, because that means reading the pages again. After
corrections, the *Files* tab says that the PDF is older than the text and offers
*Update the PDF*. Leaving the window with an out-of-date PDF warns you once.

## More options, step by step

*More options* (below the two questions) opens the language, the careful reading (every line read
three times, slower, built-in engine only), Romanian in today's spelling (sînt → sunt), and PDF/A.
At its end *All options, in advanced mode…* opens the full window with your answers handed
over (the kind of document and the language). The button *Advanced mode* in the top bar opens the
same window without touching its settings. In the full window the menu entry *Simple mode* comes
back here. The choice is remembered between sessions.

## Precision

* With Tesseract installed (with the data of the language), it reads the pages; without it, the
  built-in engine does, which is weaker on real scans. The window says which case it is in.
* The language of a page is decided by the words that were read (the small common words of each
  language), so it does not depend on which engine read the page.
* The words the engine was unsure about are marked in the editor and in the page picture.
* The PDF is made from the page picture with the recognised text laid under it, as in the full
  window. A page whose corrected text is erased completely keeps its recognised words in the PDF.

## Where things are kept

The choices are in the settings file next to the full window's (`simple_*`, `contrast`,
`reduce_motion`). The working copies of the pages live in a private temporary folder that is
removed when the program closes.

`LEGATOROCR_GUI_SIMPLE=0` (or `1`) forces the full (or the simple) window, whatever was saved; the
test hooks of the full window (`LEGATOROCR_GUI_MODE`, `…_AUTOEXPORT_PDF`, `…_TEST_ADJUST`) do so
too.

## For developers

* Code: `crates/legatorocr-gui/src/simple/` (`model` choices and settings, `run` the conversion in
  the background, `review` and `autosave` the corrections, `ui` and `result` the screens, `widgets`
  and `theme` the look, `strings` the texts in eight languages).
* `cargo test -p legatorocr-gui -- simple` runs the unit tests, among them: the texts of the eight
  languages agree with the code, colours reach their contrast, every action is reachable with the
  keyboard alone, and every control has a name in the accessibility tree.
* `scripts/gui-simple-probe.sh target/release/legatorocr-gui PAGE.png…` runs the real window
  under a virtual display: it walks through every screen (also in the dark and the high-contrast
  look and in a narrow window), saves a picture of each, and checks that a typed correction reaches
  the text file without any button.
* `LEGATOROCR_E2E_PAGES=a.png:b.png LEGATOROCR_E2E_OUT=/tmp/out cargo test --release -p
  legatorocr-gui e2e -- --ignored --nocapture` converts real pages the way the window does (also
  `LEGATOROCR_E2E_TYPE`, `_LANG`, `_FORMATS`, `_CAREFUL`) and prints what it found, for checking
  precision by hand.
* `LEGATOROCR_E2E_PAGES=a.png:b.png cargo test --release -p legatorocr-engine autolang_scores --
  --ignored --nocapture` prints, per page and language, which engine read it and how well the
  words fit the language.
