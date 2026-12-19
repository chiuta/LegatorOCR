# Modul Simplu

Fereastra care se deschide prima este pentru cei care folosesc LegatorOCR din când în când. Pune
două întrebări și face restul. Tot ce oferă fereastra completă rămâne la un clic distanță.

[English](SIMPLE-MODE.md) · accesibilitate: [ACCESSIBILITY.md](../ACCESSIBILITY.md)

## Cele trei ecrane

1. **Fișiere.** Trageți un PDF, scanări sau fotografii în fereastră sau apăsați *Alege fișiere…*.
   Merge și un dosar.
2. **Două întrebări.** *Ce fel de document este?* (document tipărit, carte, ziar sau revistă,
   formular sau tabel, document vechi sau uzat, fotografie făcută cu telefonul): răspunsul alege
   curățarea, tăierea paginilor și așezarea potrivite. *Ce formate vreți?* Bifați unul sau mai
   multe: Word, PDF cu text căutabil, text simplu, OpenDocument, Excel, carte electronică; *Mai
   multe formate* adaugă HTML și Markdown. Butonul *Convertește* rămâne vizibil jos și spune ce va
   face.
3. **Rezultat.** Paginile sunt citite pe calculatorul dumneavoastră (nu se trimite nimic nicăieri).
   Documentele se scriu lângă paginile date sau în dosarul ales; un fișier existent nu este
   niciodată înlocuit (cel nou primește `(2)` în nume).

Limba se recunoaște pagină cu pagină între română, engleză și franceză, deci un lot amestecat nu
cere nicio setare. *Mai multe opțiuni* permite alegerea limbii (și două deodată, de exemplu română
și engleză).

## Rezultatul și corecturile

* **Corectează.** Imaginea paginii în stânga (cu cadru în jurul cuvintelor nesigure) și textul ei
  în dreapta. Corectați ca în orice editor; după o pauză de circa o secundă și jumătate fișierele
  se rescriu singure, nu există buton *Salvează*. *Următorul cuvânt nesigur* sare la următorul
  cuvânt marcat.
* **Previzualizare.** Cum arată fiecare format ales (pagina pentru PDF, textul pentru TXT și
  Markdown, titluri, paragrafe și tabele pentru Word, OpenDocument, carte electronică și HTML,
  tabelele pentru Excel). Aspectul din programul real (Word, LibreOffice) poate diferi în detalii.
* **Fișiere.** Fiecare fișier, cu *Deschide* și *Arată în folder*.

Un PDF nu poate fi rescris la fiecare tastă, fiindcă asta înseamnă recitirea paginilor. După
corecturi, fila *Fișiere* spune că PDF-ul e mai vechi decât textul și oferă *Actualizează PDF-ul*.
Dacă părăsiți fereastra cu un PDF depășit, vă avertizează o dată.

## Mai multe opțiuni, treptat

*Mai multe opțiuni* deschide limba, citirea atentă (fiecare rând citit de trei ori; mai lentă,
doar cu motorul propriu), ortografia românească actuală (sînt → sunt) și PDF/A. La capăt, *Toate
opțiunile, în modul avansat…* deschide fereastra completă cu răspunsurile dumneavoastră (tipul
documentului și limba). Butonul *Mod avansat* din bara de sus deschide aceeași fereastră fără să
schimbe setările ei. În fereastra completă, intrarea *Mod simplu* din meniu readuce aici. Alegerea
se ține minte între sesiuni.

## Precizie

* Cu Tesseract instalat (cu datele limbii), el citește paginile; fără el, citește motorul propriu,
  mai slab pe scanări reale. Fereastra spune în ce situație este.
* Limba unei pagini o stabilesc cuvintele citite (cuvintele mici, frecvente, ale fiecărei limbi),
  deci nu depinde de motorul care a citit pagina.
* Cuvintele de care motorul nu a fost sigur sunt marcate în editor și pe imaginea paginii.
* PDF-ul se face din imaginea paginii cu textul recunoscut dedesubt, ca în fereastra completă. O
  pagină al cărei text corectat este șters complet își păstrează în PDF cuvintele recunoscute.

## Pentru dezvoltatori

Vezi secțiunea *For developers* din [versiunea în engleză](SIMPLE-MODE.md): teste unitare
(`cargo test -p legatorocr-gui -- simple`), proba ferestrei reale sub ecran virtual
(`scripts/gui-simple-probe.sh`) și variabila `LEGATOROCR_GUI_SIMPLE=0|1`.
