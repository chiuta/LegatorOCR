# Audit: competitor facts (read 2026-11-04)

Scope: `COMPARISON.md`, `docs/ADVERSARIAL-ANALYSIS.md`. Method: live pages through a real Chrome browser (GitHub release pages read from their
`datetime` attributes, so years are certain), raw READMEs via curl, PyPI JSON. No program was run. "Repo said" = text before this audit.

## Verified / changed

| Item | Repo said | Source says now | Source (read 2026-11-04) |
|---|---|---|---|
| ScanTailor Advanced PDF export (conflict) | scantailor.net: PDF output; COMPARISON: images only | Project READMEs (vigri, 4lex4, ScanTailor-Advanced): "scanning, optical character recognition, and assembling multi-page documents are out of scope"; no release note v1.0.17-v1.2.1 mentions PDF. scantailor.net itself says both "TIFF, PDF" (step 6) and "Supported formats: TIFF, JPEG, PNG; import ScanTailor's TIFFs to OCR". Verdict: no documented PDF export. Not tested by running. | raw README of the three repos; scantailor.net; scantailor.net/download/ |
| ScanTailor Advanced latest | 1.0.21 "snake" 2025-12-20 | github.com/ScanTailor-Advanced/scantailor-advanced: **v1.2.1 2026-05-24**, v1.2.0 2026-05-24, v1.1.1 2026-04-03 (changelog date), v1.0.19 2023-07-16. Gitea fork 1.0.21 2025-12-20 confirmed (different fork). 4lex4: last release 2019-08-16 (EA). scantailor.net: Windows v1.1.1, Linux v1.2.1, no official macOS | github releases pages; gitea releases; scantailor.net/download |
| ScanTailor Experimental | 1.2026.10.10, "21 Oct", year not shown | 1.2026.10.10 = 2026-10-21; 1.2026.08.08 = 2026-08-07; 1.2026.07.07 = 2026-07-07 | github releases |
| ScanTailor Universal | 0.2.14, "19 Aug", year not shown, "pre-release" | 0.2.14 = **2023-08-19** (0.2.13 2021-10-21); not active | github.com/trufanov-nok/scantailor-universal/releases |
| Tesseract | 5.5.3 vs 5.5.4 conflict | 5.5.4 = 2026-10-28; 5.5.3 = 2026-07-24; 5.5.2 = 2025-12-26 | github.com/tesseract-ocr/tesseract/releases |
| OCRmyPDF | 17.13.0, 2026-09-28 | same (PyPI upload 2026-09-28; 17.12.1 2026-09-16) | pypi.org/pypi/ocrmypdf/json |
| PaddleOCR | 3.7 | 3.7.0 = 2026-06-11 (PyPI). PaddleOCR-VL-1.6 date not re-checked | pypi.org/pypi/paddleocr/json |
| Paperless-ngx | 3.4.0, 2026-10-29 | **v3.4.2 = 2026-11-03** (3.4.1 2026-10-31) | github releases |
| ABBYY FineReader PDF Romanian | vendor spec, 198 languages (from a collapsed list we could not open) | Accordion opened: 198 languages, 53 with dictionaries; "Romanian" has a dictionary mark, "Romanian (Moldova)" listed without | pdf.abbyy.com/specifications |
| ABBYY current version | 16.0.14.7295 (Aug 2023) | Vendor home still says "FineReader PDF 16 for Windows" as current; no newer major seen; build number unknown | pdf.abbyy.com |
| Adobe web OCR languages | Romanian not listed (15) | Confirmed: page "last updated Apr 30, 2026"; 15 entries, no Romanian | helpx.adobe.com/acrobat/web/.../ocr-supported-languages.html |
| Foxit | Romanian OCR ? | Still ?: vendor blog (Apr 2023) confirms multilingual OCR with a language picker, no list | foxit.com/blog/how-to-work-in-multi-language-using-pdf-editor |
| NEW competitor: ScanTailor FanMode | absent | hakami55/ScanTailor-FanMode, GPL-3 fork of ScanTailor Advanced, "0.1.0-alpha.0", Windows x64 primary; adds PDF-to-TIFF import, RTL, covers, dewarp models, **searchable (Arabic/English) or image-only PDF export** (Tesseract, Poppler, QPDF bundled). No GitHub release; commits 2026-04-20 to at least 2026-05-25. Stronger than any earlier ScanTailor-based competitor on the "whole chain" claim; alpha. | github.com/hakami55/ScanTailor-FanMode (README, commits, releases) |
| Other new items | - | scan_book (ThomasHoussin): Windows WIA scanning + auto deskew/crop + image PDF, no text layer, no split/dewarp; its LLM-OCR benchmark on 16 French pages (own figures) shows CER 0.35-0.72 %. pdf-book-ocr (Joffoo): multimodal AI to EPUB/Markdown. Neither is a direct rival. | github.com/ThomasHoussin/scan_book; github.com/topics/book-scanning |

## Could not verify (left as "?" in COMPARISON.md; do not treat as "no")

- ABBYY edition prices (vendor buy page redirected back to the spec page; aggregator figures kept) and the newest 16.x build.
- Adobe Acrobat **desktop** OCR language list (help pages name a language choice without a list; page guesses returned 404).
- Foxit and Nitro Romanian OCR (Nitro's FAQ "supports multiple languages?" would not expand; a cookie banner was in the way and was not accepted).
- Readiris 17: readiris.com did not load, and Readiris was not on iriscorporate.com/products; status unknown.
- scantailor.net/ScanTailor Advanced: gh API is blocked, so release assets and download counts were not read; v1.1.1 vs v1.2.1 binaries for Windows not checked.
- PaddleOCR-VL-1.6, Mistral OCR 4/4.1, Chandra, olmOCR dates and Google Document AI price (not re-read this pass).
- GitHub "trending" has no stable page; new-competitor search was web search plus GitHub topics (scantailor, book-scanning) sorted by update. It is not exhaustive.
- Whether FanMode can use `ron` Tesseract data (README mentions only Arabic/English data), and its real output quality.

Deleted afterwards: scratch downloads in the session scratchpad.

## Added 2026-11-05 (live pages in a real browser; GitHub search by recent activity; nothing was run)

| Tool | What the page says | Read |
|---|---|---|
| ScanTailor OCR (github.com/2ndmax/scantailor-ocr, scantailorocr.eu) | GPL-3, built on ScanTailor Advanced; built-in PDF export (lossless JBIG2 for B/W, layered for mixed, PDF/A-2b), Tesseract text layer, watched folder, `scantailor-ocr-cli`; Windows + Linux; UI English and German; 1.0.11 on 2026-11-01; 356 commits, 0 stars, 0 forks. Romanian OCR not confirmed. | **Direct competitor**: it does what COMPARISON.md called LegatorOCR's distinguishing chain, on a mature interactive base. |
| EVB Viewer (github.com/evb0110/evb-viewer) | MIT; Rust cleanup engine (deskew, despeckle, binarise, crop, split), Tesseract OCR in 31 languages (English and Russian bundled), searchable PDF, DOCX, DjVu, annotations, local MCP server; macOS (Apple Silicon), Windows, Linux x64/ARM64, browser build; v0.1.502 on 2026-11-02; SHA256SUMS and provenance files. Romanian not named in the page text read. | Direct competitor with more platforms than LegatorOCR has verified. |
| Aglaïa (github.com/yb85/aglaia) | Webcam/PDF book scanner, deskew + dewarp, searchable PDF; PolyForm Shield licence (not an OSI open-source licence); 0.1.0rc11 on 2026-10-28; "alpha, it will crash", tested mainly on macOS. | Overlaps on book scanning; different capture focus. |
| ScanTailor PDF+ (github.com/Atelier-Recherche/scantailor-pdf-plus) | GPL-3 fork of ScanTailor Experimental; PDF import/export; Windows x64 zip; 1.2026.08.08 on 2026-08-20; OCR "out of scope". | PDF without OCR. |
| NAPS2 | 8.6.0 on 2026-10-25. | Scanning + OCR; not a post-processor. |

Not read, seen only in lists or search results: scantailor-deviant, mrcpdf / mrc-pdf-kompressor (MRC compression), scanbutler, ocrmypdf-rs (Rust crate), franken_ocr, hocr-files-template-repo, ScanPostProcess. Commercial book tools (BookDrive Editor Pro, Booksorber, LIMB, ScanGate LWF) come from an awesome-list; activity today not checked.

Measured on 2026-11-05 on the 12 evaluation pages: OCRmyPDF 17.13.0 (Tesseract `ron` fast, PDF/A-2b, no unpaper/pngquant/JBIG2) CER 4.82 % GOOD8, 7.88 % ALL12, against 4.54 % / 7.81 % for LegatorOCR with the same Tesseract; PDFs 4.2-7.6 MB against 0.7-1.4 MB (not equal image quality); 3.3-7.7 s against 2.0-5.7 s (Tesseract) and 1.6-3.3 s (native) per page. Prices read from vendor pages: ABBYY FineReader PDF 99 EUR/yr Standard, 165 EUR/yr Corporate, 69 EUR/yr Mac (pdf.abbyy.com/pricing); Adobe Acrobat Pro 24.19 EUR/month, Standard 18.30 EUR/month incl. VAT, annual billed monthly (adobe.com/acrobat/pricing, Romania). IRIS lists Readiris 16 and its Readiris 17 page returned 404.

## Re-checked 2026-11-17 (pages opened through the web tools; GitHub pages are not reachable from this environment)

| Item | Result | Source |
|---|---|---|
| ScanTailor Advanced (Gitea fork) | 1.0.21 "snake", 2025-12-20, GPL-3; README: scanning, OCR and assembling documents are out of scope | gitea.com/ImageProcessing-ElectronicPublications/scantailor-advanced |
| ScanTailor Experimental (Gitea mirror) | newest listed 1.2025.12.21; 4 Nov GitHub reading was 1.2026.10.10; mirror lag assumed, unconfirmed | gitea.com/.../scantailor-experimental/releases |
| ScanTailor Advanced on Flathub (4lex4 id) | v1.0.16, "more than 8 years ago" | flathub.org/it/apps/com.github._4lex4.ScanTailor-Advanced |
| OCRmyPDF | docs titled 17.14.2; v17.7.1 notes read (Windows read-buffer fix, variable fonts, CJK fonts) | ocrmypdf.readthedocs.io; newreleases.io |
| ABBYY FineReader PDF | Capterra as of 2026-10-21: Windows Standard US$16/month, Corporate US$24/month, Mac US$69/year; 4.7 from 451 reviews, many invited; reviewers report uneven OCR | capterra.com/p/65868 |
| EVB Viewer | MIT; scan clean-up desktop only; OCR languages not listed; exports DOCX, images, multi-page TIFF; searchable PDF not stated; version not stated | evb-viewer.vercel.app/docs |
| page-dewarp | MIT library; hosted service with credits (from GBP 2 per pack) | page-dewarp-web.pages.dev |
| Not reachable | GitHub release pages, pdf.abbyy.com buy page, Book Restorer (i2S) | - |


## Re-checked 2026-11-25 (web search results; GitHub pages are not reachable from this environment)

| Item | Result | Source |
|---|---|---|
| NEW: ScanTailor Spectre (abandoned-industries/scantailor-spectre) | "Version 2.0b7", macOS (Apple Silicon, macOS 15+); README: "turns scanned books into cleaned-up, searchable PDFs"; stages include Select Content, Margins, Finalize, Output and OCR; not intended for copyrighted works. Another ScanTailor-based chain with OCR and searchable PDF, macOS only. Licence and release date not read. | raw README on raw.githubusercontent.com |
| ScanTailor Universal | Gitea mirror: latest 2023-08-19 (0.2.14); not active | gitea.com/ImageProcessing-ElectronicPublications/scantailor-universal |
| ScanTailor Deviant (Gitea) | beta-3, 2025-04-02 | gitea.com/.../scantailor-deviant |
| Tesseract | Wikipedia and Arch: **5.5.3, 2026-07-24**. The 5.5.4 (2026-10-28) of the 4 Nov reading was not confirmed today. | en.wikipedia.org/wiki/Tesseract_(software); archlinux.org package page |
| OCRmyPDF | release notes of 17.12.0 / 17.12.1 seen; the 17.13 / 17.14 entries above not re-read | newreleases.io; ocrmypdf.readthedocs.io |
| ABBYY FineReader PDF | Capterra: Windows Standard from US$16 per month, Mac US$69 per year; reviewers' main complaint is uneven text-conversion accuracy | capterra.com/p/65868 |
| EVB Viewer | docs: PDFs and DjVu workspace with OCR, annotations, page operations; installers unsigned. Languages of OCR not listed (the 5 Nov "31 languages" reading is not repeated). | evb-viewer.vercel.app/docs |


## Re-checked 2027-01-01 (web search + fetch; many pages are stored copies, their retrieval date is given; GitHub pages of the small projects are not reachable or show no dates)

| Item | Repo said | Reading now | Source (retrieval date) |
|---|---|---|---|
| Tesseract | 5.5.4, 2026-10-28 | GitHub releases copy of 2026-10-28 still shows 5.5.4. A newreleases.io page (2027-01-01) lists **5.5.5** ("one month ago") and **5.5.6** as latest; exact dates not shown. Newer than the repo. Dates unconfirmed. | github.com/tesseract-ocr/tesseract/releases; newreleases.io/project/github/tesseract-ocr/tesseract/release/5.5.5 |
| OCRmyPDF | 17.13.0 (2026-09-28) | **17.16.1, 2026-12-30** | pypi.org/p/ocrmypdf |
| PaddleOCR | 3.7.0, 2026-06-11 | **3.8.0, 2026-12-03** (PyPI). PaddleOCR-VL-1.6 dated 2026-05-28, no newer VL version named on its Hugging Face page (copy of 2026-12-28); Romanian not stated there | pypi.org/pypi/paddleocr; huggingface.co/paddlepaddle/paddleocr-vl-1.6 |
| Paperless-ngx | 3.4.2, 2026-11-03 | **v3.6.3, 2026-12-21** (3.6.2 2026-12-17, 3.6.1 2026-12-15) | releasebot.io/updates/paperless-ngx (copy of 2026-12-31); docs.paperless-ngx.com/changelog lists 3.6.3 first |
| ScanTailor Advanced | 1.2.1 (Linux) / 1.1.1 (Windows); Gitea fork 1.0.21 2025-12-20 | Gitea fork: 1.0.21, 2025-12-20, still newest (copy of 2026-12-28). scantailor.net: "Community Release v1.1.1"; no date on page; it says "no official macOS build"; still lists PDF in its export text, as before. GitHub release page of ScanTailor-Advanced org not reachable. | gitea.com/.../scantailor-advanced/releases; scantailor.net |
| ScanTailor OCR (2ndmax) | 1.0.10 latest on 6 Nov; 1.0.11 (2026-11-01) unconfirmed | Not resolved. Repo page copy of 2026-10-04: 688 commits (not 356), releases not shown; OCR data English and German, more downloadable in the program (script models "Latin"/"Fraktur"); Romanian not mentioned. scantailorocr.eu: free, GPLv3, Windows ZIP, .deb, AppImage; no version or date on the page. | github.com/2ndmax/scantailor-ocr; scantailorocr.eu |
| ScanTailor FanMode | 0.1.0-alpha.0, no release | Not reachable this run (search returned nothing, direct fetch needed approval that was not given). Unconfirmed. | - |
| EVB Viewer | 0.1.502 (2026-11-02), MIT | docs page: desktop installers for macOS, Windows, Linux (.deb), browser version and Chrome extension; OCR makes the document searchable and searchable PDFs can be saved; language picker with Selected/Installed/Available groups, Romanian not named; no version or date. Repo releases page not reachable. | evb-viewer.vercel.app/docs |
| ABBYY FineReader PDF | US$99/yr Standard, 165 Corporate, Mac 69 (and 99/165 EUR on the 5 Nov reading) | vendor pricing page (copy of 2026-12-31) lists **US$** 99/yr, 267 for 3 yrs, 16/month Standard; 165/yr, 446 for 3 yrs, 24/month Corporate; Mac 69/yr, 186 for 3 yrs. Current version named: FineReader PDF 16. The EUR vs US$ difference is probably regional; not resolved. | pdf.abbyy.com/pricing |
| Adobe Acrobat (Romania) | Pro 24.19 EUR/month, Standard 18.30 EUR/month, annual billed monthly | Unchanged: Standard 18.30 / 216.57 per year prepaid / 30.49 monthly; Pro 24.19 / 288.80 / 36.29, incl. VAT | adobe.com/ro/acrobat/pricing |
| Adobe Acrobat OCR languages | web list of 15, no Romanian (30 Apr 2026) | Not re-read (help page fetch was not approved). Unconfirmed. Desktop list still unknown. | - |
| ScanTailor Experimental | 1.2026.10.10 (2026-10-21) | Not re-read (GitHub not reachable; Gitea mirror lags). Unconfirmed. | - |
| ScanTailor Spectre | 2.0b7, macOS, release date not read | README (copy of 2026-11-20): 2.0b7, Apple Silicon, macOS 15+, OCR stage with language setting or auto-detect, searchable PDF on export; Romanian not mentioned. GitHub page copy of 2026-10-05 showed 2.0b3 (2026-09-01), GPL-3.0. | raw.githubusercontent.com/abandoned-industries/scantailor-spectre/main/README.md |
| **NEW:** ScanTailor OCR Unified (dralperenpolat/scantailor-unified-ocr-ai) | absent | Built on ScanTailor Experimental; book-photo cleanup, searchable PDF export (OCR after PDF creation), three PDF compression levels, optional Paddle/UVDoc AI review; Windows 10/11 x64 and Linux x64 (Ubuntu 22.04+); UI English and Turkish; Tesseract Fast data for Turkish, German, English (Best adds French), a Latin Paddle model, more languages downloadable; **Romanian not mentioned**. Version 0.6.8 newest listed (page copy of 2026-12-25), no date. Licence: Python bridge AGPL-3.0-or-later, ScanTailor sources GPL-3.0-or-later. Same chain as LegatorOCR (clean-up + searchable PDF); Romanian support unconfirmed, not "no". | github.com/dralperenpolat/scantailor-unified-ocr-ai |

Not confirmed this run (do not read as "no"): dates of Tesseract 5.5.5 / 5.5.6; versions and dates of ScanTailor OCR, EVB Viewer, FanMode, ScanTailor Advanced on GitHub, ScanTailor Experimental; Adobe OCR language lists (web and desktop); PaddleOCR-VL newer than 1.6; whether any of the ScanTailor-based chains (OCR, Unified, Spectre, FanMode, EVB) can OCR Romanian with `ron` data and at what quality; release dates of Unified and Spectre.
