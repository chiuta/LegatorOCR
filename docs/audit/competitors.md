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

## Re-checked 2026-12-01 (scheduled run; pages opened through the web tools; nothing was run; nothing filled from memory)

Years are given only where the page shows them; "year not shown" means GitHub's release list printed day and month only.

| Item | Result | Compared with this file |
|---|---|---|
| ScanTailor OCR (2ndmax) | Releases page: **1.0.10, "21 Oct" (year not shown)** is "Latest"; 1.0.9 18 Oct, 1.0.8 13 Oct. GPL-3, fork of ScanTailor Advanced 1.2.1, searchable PDF with Tesseract. OCR languages: "German and English are included", more downloadable in the program (tessdata_best); Romanian not mentioned. | The 5 Nov row (1.0.11, 2026-11-01) is **still not reproduced**; same discrepancy as on 6 Nov. Treat 1.0.11 as unconfirmed. |
| ScanTailor FanMode (hakami55) | Still **no GitHub release**; README "Current release: 0.1.0-alpha.0"; searchable PDF Arabic/English or image-only; GPL-3. Commit dates not readable (page shows 696 commits, no dates). | Unchanged; the "commits up to 2026-05-25" claim was not re-checked. |
| EVB Viewer (evb0110) | MIT. **v0.1.534, 2026-12-01** (asset timestamp); v0.1.525 was 28 Nov. Tesseract in 31 languages, English and Russian bundled, 29 download on demand (Ancient Greek, Hebrew, Arabic, Syriac, Latin named); Romanian not named. Searchable PDF export stated on the repo page. | **Changed**: 0.1.502 (2026-11-02) -> 0.1.534. The 17 Nov note "searchable PDF not stated" (docs site) disagrees with the repo page, which states it; the repo page is the newer reading. |
| ScanTailor Advanced | GitHub v1.2.1, "24 May" (year not shown; 2026 inferred from the v1.1.1 changelog). Gitea fork 1.0.21, 2025-12-20. scantailor.net (community site) still shows v1.1.1 and repeats "TIFF, PDF, or layers" and a "Searchable PDF" workflow link (not followed). | Unchanged. |
| ScanTailor Experimental | GitHub 1.2026.10.10, "21 Oct" (year not shown). Gitea mirror still newest 1.2025.12.21 (2025-12-21). | Unchanged; mirror lag still assumed. |
| OCRmyPDF | PyPI: **17.14.2 = 2026-11-16**, 17.14.1 = 2026-11-09, 17.14.0 = 2026-11-08. GitHub releases page still lists 17.13.0 (28 Sep) as Latest. | **Changed**: the comparison table says 17.13.0; the newest PyPI release is 17.14.2. The CER measurement was made with 17.13.0. |
| Tesseract | GitHub releases and tessdoc: **5.5.4 = 2026-10-28**; 5.5.3 = 2026-07-24. Wikipedia infobox still 5.5.3 (stale). | Resolves the 25 Nov doubt in favour of 5.5.4. |
| PaddleOCR / PaddleOCR-VL | PaddleOCR 3.7.0 = 2026-06-11 (PyPI and GitHub); PaddleOCR-VL-1.6 = 2026-05-28 (model card, GitHub 3.6.0 title). Docs give counts only (PP-OCRv6: 46 Latin-script languages; VL: 109 languages); Romanian not named. | Unchanged. |
| Paperless-ngx | The GitHub releases page, as read today, shows **v3.3.4 "Latest", "22 Oct"** (year not shown), with 3.3.3 19 Oct, 3.3.0 06 Oct. The docs changelog is stale (top entry 2.7.2). | **Conflict, unresolved**: this file and COMPARISON.md say v3.4.2 = 2026-11-03 (read 4 Nov). Today's read is older, not newer; possibly a cached page. Keep 3.4.2 as the last confirmed value, today's page is not evidence of a rollback. |
| ABBYY FineReader PDF | pdf.abbyy.com/pricing shows "$" and USD in checkout links: Standard $99/yr, Corporate $165/yr, Mac $69/yr; 3-year $267 / $446 / $186; monthly Standard $16, Corporate $24 (Mac monthly not available). Asterisked promo prices of half (e.g. $49.50/yr) "valid until 12/02/2026". Product still "FineReader PDF 16"; build number not shown. Spec page: 198 languages, "Romanian" with dictionary mark, "Romanian (Moldova)" also listed. VAT not stated. | The $16/month Capterra figure is explained: it is the monthly plan, so it does not conflict with $99/yr. **Currency differs**: the 5 Nov row says EUR 99 (EU/Romania page); today's page read is USD. Both may be regional views; not reconciled. |
| Adobe Acrobat | adobe.com/acrobat/pricing (US page, annual billed monthly): Standard US$14.99, Pro US$19.99, Studio US$24.99 per month. Web OCR language page ("Last updated on Apr 30, 2026"): same 15 entries, no Romanian. Desktop OCR language list not found. | Prices not comparable with the 5 Nov Romanian figures (EUR 24.19 Pro / 18.30 Standard incl. VAT); different region. Language list unchanged. |

New projects: no new chain-in-one-program project beyond those already listed was found by two web searches (one extended) on 2026-12-01. ScanTailor Spectre (macOS) was not re-read.

Still unconfirmed (do not read as "no"): Romanian OCR in ScanTailor OCR, EVB Viewer, FanMode and Spectre; newest commit dates of FanMode, ScanTailor OCR and EVB Viewer; the existence of ScanTailor OCR 1.0.11; Paperless-ngx 3.4.x today; Adobe desktop OCR languages; ABBYY build number and VAT-inclusive prices; Mistral, Chandra, olmOCR and Surya (not in this run's scope).
