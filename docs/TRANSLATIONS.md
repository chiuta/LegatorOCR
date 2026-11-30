# Translations of the documentation (27 languages)

The README, the PDF guide, the hardware tutorial, the video subtitles (`.vtt`) and the texts of the presentation page
(<https://legatorocr.chiuta.ro>) exist in 27 languages.

| | Languages | Status |
|---|---|---|
| Original and first translations | ro, en, fr, it, es, pt, de, hu | Written/checked by the author; the program window itself is available in these 8 languages |
| Added in pre.77–pre.81 | bg, crh (Crimean Tatar), cs, el, eo, hr, hy, la, mk, pl, rmy (Romani), ru, rue (Rusyn), sk, sq, sr (Cyrillic), tr, uk, yi (Yiddish, right-to-left) | **Machine translations from the English text, not yet reviewed by native speakers.** Lowest confidence: la, rmy, rue, crh, yi |

What is translated: `README.<code>.md`, `docs/Ghid-LegatorOCR.<code>.pdf`, `docs/Tutorial-hardware-LegatorOCR.<code>.pdf`,
the subtitles in `docs/video/**/*.<code>.vtt`, and the presentation page. The program's own interface and its `--help`
stay in the 8 languages above (and English `--help`). The `.mp4` clips carry soft subtitles for the first 8 languages;
the other languages are `.vtt` files that the presentation page loads next to the video.

Technical terms (deskew, dewarp, keystone, despeckle, gutter, binarisation …) have no settled translation in several of
these languages; the translators kept the English term in brackets or in Latin letters where a native term would be
invented. Corrections from native speakers are welcome as pull requests against the files named above; keep option names,
commands, numbers and links unchanged and run `python3 scripts/check-readme-options.py` before sending.
