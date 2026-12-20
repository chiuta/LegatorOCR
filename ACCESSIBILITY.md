# Accessibility

This page says what was done for accessibility in LegatorOCR's **simple mode** (the window that
opens first, see [docs/SIMPLE-MODE.md](docs/SIMPLE-MODE.md)), how it was checked, and what was
**not** checked. It is a statement of facts, not a claim of conformance or certification.

References used while building it: WCAG 2.2 level AA and EN 301 549 (clause 11, software).
Nobody outside the project has audited it against them.

## What is done, and how it is checked

| Area | What the simple mode does | Checked by |
|---|---|---|
| Keyboard | Everything that can be done with the mouse can be done with Tab, Shift+Tab, Enter and Space: choosing files, both questions, the options, convert, the tabs, the editor, the buttons of the result, the switch to the advanced mode. The *Convert* button is fixed at the bottom of the window, always in view. | Automated test `simple::ui::keys`: the window is run without a display, with key presses as the only input, and every action must be reached. |
| Names and roles | Every control has a role and a name in the accessibility tree (AccessKit, which feeds the platform's screen-reader interface: UI Automation on Windows, AT-SPI on Linux, NSAccessibility on macOS). Headings have levels. The progress of a conversion and the state of saving are announced as polite live regions. | Automated test over three screens in all eight languages: no button, check box, radio button, combo box, tab or link without a name; a negative control shows the check can fail. |
| Contrast | Three looks: light, dark, high contrast (also chosen by the system theme). Text against its background reaches at least 6.5:1 in all three, edges of fields and the focus ring at least 4:1 (WCAG asks 4.5:1 and 3:1). | Automated test over every colour pair in use. |
| Not by colour alone | A chosen card has a dot or a tick and a thicker edge, not only another colour. Doubtful words are underlined and shaded, and framed on the page picture. Notes have a heading that says what kind they are. | Looked at in the pictures of the probe below. |
| Size | Text 17 px, targets at least 44 px, a text size control (50 to 300 per cent) in the top bar, restored at the next start. | Test of the style; the probe pictures. |
| Reflow | The screens reflow in a window 520 px wide; nothing is cut off or needs scrolling in two directions. | The probe takes pictures at that width. |
| Motion | No animation; the progress bar is not animated. | Test of the style. |
| Drag and drop | Never the only way: the buttons *Choose files…* and *Add files…* do the same. | By construction. |
| Language | Every text is in Romanian, English, French, Italian, Spanish, Portuguese, German and Hungarian; the program follows the system language and the person can change it. | Automated test: every key has every language, with the same placeholders. |
| Nothing is lost | Corrections are saved by themselves; existing files are never replaced. | Automated tests and the probe. |

`scripts/gui-simple-probe.sh` runs the real window under a virtual display and takes pictures of
every screen in the light, dark and high-contrast looks and in a narrow window; they are for a
person to look at.

## What was not checked

* **No real screen reader was used.** NVDA, JAWS, Narrator, Orca, VoiceOver and TalkBack were not
  tried. The accessibility tree is correct as far as the tests can tell, but how each reader speaks
  it is unknown. Please report what you hear.
* The page picture is a picture; its text alternative is the text in the editor next to it.
* The **advanced mode** (the full window) was not reworked. It has what the toolkit gives (keyboard
  focus, AccessKit), without further checks, and its colours are not held to the figures above.
* Text sizes beyond 300 per cent, windows narrower than 500 px, and screen magnifiers were not tried.
* Contrast was computed, not tested with people who have low vision or colour blindness.
* The preview of Word, OpenDocument, e-book and web-page files shows their content, not the final
  look.
* The **files produced** are not certified either. The OpenDocument, e-book and web-page files
  declare the language of the text; the Word file does not (its writer is older than the simple
  mode), so Word may need its proofing language set. The searchable PDF is the page picture with a
  hidden text layer and is **not a tagged PDF**: the command line can write a tagged one
  (`--tagged-pdf`), the simple mode does not yet. The reading order of columns and the alternative
  text of pictures were not checked.

## Reporting a barrier

Open an issue at <https://github.com/chiuta/LegatorOCR/issues> and say what you were doing, which
system and which assistive technology you use. A barrier in the simple mode is treated as a bug.

## În română

Această pagină spune ce s-a făcut pentru accesibilitate în **modul Simplu** al LegatorOCR, cum s-a
verificat și ce **nu** s-a verificat. Nu este o declarație de conformitate. Tastatura acoperă tot
ce se poate face cu mouse-ul (Tab, Shift+Tab, Enter, Space); fiecare control are rol și nume pentru
cititoarele de ecran (verificat automat în cele opt limbi); contrastul textului este cel puțin 6,5:1
în cele trei aspecte (luminos, închis, contrast mare); ferestrele înguste se reașază. **Nu s-a
încercat niciun cititor de ecran real** (NVDA, JAWS, Orca, VoiceOver), iar modul avansat nu a fost
refăcut. Nici fișierele produse nu sunt certificate: PDF-ul cu text căutabil nu este un PDF etichetat
(linia de comandă poate scrie unul cu `--tagged-pdf`, modul Simplu încă nu), iar fișierul Word nu
declară limba textului. Dacă întâlniți o barieră, deschideți o problemă pe pagina proiectului.
