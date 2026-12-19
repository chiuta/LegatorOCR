//! The words of the simple mode, in the eight languages of the window (ro, en, fr, it, es, pt, de,
//! hu). The table is separate from the full window's so that a change here cannot break its tests,
//! and a key missing here falls back to that table, then to the key itself.
//!
//! Texts avoid plural forms (`Pages: 3`, not `3 pages`) because Romanian, Hungarian and German
//! count differently from English and one template cannot serve them all. `{name}` marks a value
//! put in at run time; every language must have the same markers (a test checks).

use crate::i18n::Lang;

/// The text for `key` in `lang`.
pub fn s(lang: Lang, key: &'static str) -> &'static str {
    let i = lang.index();
    TABLE
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, v)| v[i])
        .unwrap_or_else(|| crate::i18n::t(lang, key))
}

// Order of the columns: ro, en, fr, it, es, pt, de, hu.
#[rustfmt::skip]
const TABLE: &[(&str, [&str; 8])] = &[
    // ---- the bar at the top and the one at the bottom
    ("simple.app.advanced", ["Mod avansat", "Advanced mode", "Mode avancé", "Modalità avanzata", "Modo avanzado", "Modo avançado", "Erweiterter Modus", "Haladó mód"]),
    ("simple.app.simple", ["Mod simplu", "Simple mode", "Mode simple", "Modalità semplice", "Modo simple", "Modo simples", "Einfacher Modus", "Egyszerű mód"]),
    ("simple.app.contrast", ["Contrast mare", "High contrast", "Contraste élevé", "Contrasto alto", "Contraste alto", "Contraste alto", "Hoher Kontrast", "Magas kontraszt"]),
    ("simple.app.lang", ["Limba interfeței", "Interface language", "Langue de l'interface", "Lingua dell'interfaccia", "Idioma de la interfaz", "Idioma da interface", "Sprache der Oberfläche", "A felület nyelve"]),
    ("simple.app.text_larger", ["Text mai mare", "Larger text", "Texte plus grand", "Testo più grande", "Texto más grande", "Texto maior", "Größerer Text", "Nagyobb szöveg"]),
    ("simple.app.text_smaller", ["Text mai mic", "Smaller text", "Texte plus petit", "Testo più piccolo", "Texto más pequeño", "Texto menor", "Kleinerer Text", "Kisebb szöveg"]),
    ("simple.step.files", ["Fișiere", "Files", "Fichiers", "File", "Archivos", "Ficheiros", "Dateien", "Fájlok"]),
    ("simple.step.options", ["Opțiuni", "Options", "Options", "Opzioni", "Opciones", "Opções", "Optionen", "Beállítások"]),
    ("simple.step.result", ["Rezultat", "Result", "Résultat", "Risultato", "Resultado", "Resultado", "Ergebnis", "Eredmény"]),
    ("simple.step.of", ["Pasul {n} din 3: {name}", "Step {n} of 3: {name}", "Étape {n} sur 3 : {name}", "Passo {n} di 3: {name}", "Paso {n} de 3: {name}", "Passo {n} de 3: {name}", "Schritt {n} von 3: {name}", "{n}. lépés a 3-ból: {name}"]),
    ("simple.footer", [
        "LegatorOCR {version} · Apache-2.0 · Conversia se face pe calculatorul tău, nu pe internet",
        "LegatorOCR {version} · Apache-2.0 · The conversion happens on your computer, not on the internet",
        "LegatorOCR {version} · Apache-2.0 · La conversion se fait sur votre ordinateur, pas sur Internet",
        "LegatorOCR {version} · Apache-2.0 · La conversione avviene sul tuo computer, non su Internet",
        "LegatorOCR {version} · Apache-2.0 · La conversión se hace en tu ordenador, no en Internet",
        "LegatorOCR {version} · Apache-2.0 · A conversão é feita no seu computador, não na internet",
        "LegatorOCR {version} · Apache-2.0 · Die Umwandlung läuft auf Ihrem Computer, nicht im Internet",
        "LegatorOCR {version} · Apache-2.0 · Az átalakítás a saját számítógépeden történik, nem az interneten"]),

    // ---- 1: choose the files
    ("simple.start.title", ["Din scan, document editabil", "From a scan to an editable document", "D'un scan à un document modifiable", "Da una scansione a un documento modificabile", "De un escaneo a un documento editable", "De uma digitalização a um documento editável", "Vom Scan zum bearbeitbaren Dokument", "Szkennelt oldalból szerkeszthető dokumentum"]),
    ("simple.start.lead", [
        "Alege un PDF sau fotografii ale paginilor. LegatorOCR citește textul (română, engleză sau franceză) și îți dă documente pe care le poți modifica.",
        "Choose a PDF or photos of the pages. LegatorOCR reads the text (Romanian, English or French) and gives you documents you can edit.",
        "Choisissez un PDF ou des photos des pages. LegatorOCR lit le texte (roumain, anglais ou français) et vous donne des documents modifiables.",
        "Scegli un PDF o le foto delle pagine. LegatorOCR legge il testo (rumeno, inglese o francese) e ti dà documenti che puoi modificare.",
        "Elige un PDF o fotos de las páginas. LegatorOCR lee el texto (rumano, inglés o francés) y te da documentos que puedes editar.",
        "Escolha um PDF ou fotografias das páginas. O LegatorOCR lê o texto (romeno, inglês ou francês) e dá-lhe documentos que pode editar.",
        "Wählen Sie ein PDF oder Fotos der Seiten. LegatorOCR liest den Text (Rumänisch, Englisch oder Französisch) und liefert Dokumente, die Sie bearbeiten können.",
        "Válassz egy PDF-et vagy fényképeket az oldalakról. A LegatorOCR beolvassa a szöveget (román, angol vagy francia), és szerkeszthető dokumentumokat ad."]),
    ("simple.start.drop", ["Trage aici fișierele tale", "Drop your files here", "Déposez vos fichiers ici", "Trascina qui i tuoi file", "Arrastra aquí tus archivos", "Arraste os seus ficheiros para aqui", "Ziehen Sie Ihre Dateien hierher", "Húzd ide a fájljaidat"]),
    ("simple.start.pick", ["Alege fișiere…", "Choose files…", "Choisir des fichiers…", "Scegli i file…", "Elegir archivos…", "Escolher ficheiros…", "Dateien auswählen…", "Fájlok kiválasztása…"]),
    ("simple.start.formats", [
        "Se acceptă PDF, JPG, PNG, TIFF, BMP și arhive (ZIP, 7z, RAR…).",
        "PDF, JPG, PNG, TIFF, BMP and archives (ZIP, 7z, RAR…) are accepted.",
        "PDF, JPG, PNG, TIFF, BMP et archives (ZIP, 7z, RAR…) acceptés.",
        "Sono accettati PDF, JPG, PNG, TIFF, BMP e archivi (ZIP, 7z, RAR…).",
        "Se aceptan PDF, JPG, PNG, TIFF, BMP y archivos comprimidos (ZIP, 7z, RAR…).",
        "São aceites PDF, JPG, PNG, TIFF, BMP e arquivos comprimidos (ZIP, 7z, RAR…).",
        "PDF, JPG, PNG, TIFF, BMP und Archive (ZIP, 7z, RAR…) werden unterstützt.",
        "PDF, JPG, PNG, TIFF, BMP és archívumok (ZIP, 7z, RAR…) használhatók."]),
    ("simple.start.private", [
        "Fișierele rămân pe calculatorul tău: nimic nu este încărcat pe internet.",
        "Your files stay on your computer: nothing is uploaded to the internet.",
        "Vos fichiers restent sur votre ordinateur : rien n'est envoyé sur Internet.",
        "I tuoi file restano sul tuo computer: nulla viene caricato su Internet.",
        "Tus archivos se quedan en tu ordenador: no se sube nada a Internet.",
        "Os seus ficheiros ficam no seu computador: nada é enviado para a internet.",
        "Ihre Dateien bleiben auf Ihrem Computer: Es wird nichts ins Internet hochgeladen.",
        "A fájljaid a számítógépeden maradnak: semmi sem kerül fel az internetre."]),
    ("simple.start.how", ["Cum merge", "How it works", "Comment ça marche", "Come funziona", "Cómo funciona", "Como funciona", "So funktioniert es", "Hogyan működik"]),
    ("simple.start.how1", ["1. Alegi fișierele.", "1. You choose the files.", "1. Vous choisissez les fichiers.", "1. Scegli i file.", "1. Eliges los archivos.", "1. Escolhe os ficheiros.", "1. Sie wählen die Dateien.", "1. Kiválasztod a fájlokat."]),
    ("simple.start.how2", [
        "2. Spui ce fel de document este și în ce formate îl vrei.",
        "2. You say what kind of document it is and which formats you want.",
        "2. Vous indiquez le type de document et les formats voulus.",
        "2. Indichi che tipo di documento è e in quali formati lo vuoi.",
        "2. Indicas qué tipo de documento es y en qué formatos lo quieres.",
        "2. Indica o tipo de documento e os formatos que quer.",
        "2. Sie geben die Art des Dokuments und die gewünschten Formate an.",
        "2. Megadod, milyen típusú a dokumentum, és milyen formátumokat kérsz."]),
    ("simple.start.how3", [
        "3. Verifici textul, corectezi dacă e nevoie și ai gata fișierele.",
        "3. You check the text, correct it if needed, and the files are ready.",
        "3. Vous vérifiez le texte, le corrigez si besoin, et les fichiers sont prêts.",
        "3. Controlli il testo, lo correggi se serve e i file sono pronti.",
        "3. Revisas el texto, lo corriges si hace falta y los archivos están listos.",
        "3. Verifica o texto, corrige se for preciso e os ficheiros ficam prontos.",
        "3. Sie prüfen den Text, korrigieren ihn bei Bedarf, und die Dateien sind fertig.",
        "3. Átnézed a szöveget, ha kell, javítod, és kész a fájl."]),

    // ---- 2: the two questions
    ("simple.setup.title", ["Încă două întrebări", "Two quick questions", "Deux questions rapides", "Due domande veloci", "Dos preguntas rápidas", "Duas perguntas rápidas", "Zwei kurze Fragen", "Két rövid kérdés"]),
    ("simple.files.one", ["Fișier: „{name}” · Pagini: {pages}", "File: “{name}” · Pages: {pages}", "Fichier : « {name} » · Pages : {pages}", "File: «{name}» · Pagine: {pages}", "Archivo: «{name}» · Páginas: {pages}", "Ficheiro: «{name}» · Páginas: {pages}", "Datei: „{name}“ · Seiten: {pages}", "Fájl: „{name}” · Oldalak: {pages}"]),
    ("simple.files.many", ["Fișiere: {files} · Pagini: {pages}", "Files: {files} · Pages: {pages}", "Fichiers : {files} · Pages : {pages}", "File: {files} · Pagine: {pages}", "Archivos: {files} · Páginas: {pages}", "Ficheiros: {files} · Páginas: {pages}", "Dateien: {files} · Seiten: {pages}", "Fájlok: {files} · Oldalak: {pages}"]),
    ("simple.files.change", ["Schimbă fișierele…", "Change files…", "Changer de fichiers…", "Cambia i file…", "Cambiar archivos…", "Mudar de ficheiros…", "Dateien ändern…", "Fájlok cseréje…"]),
    ("simple.files.add", ["Adaugă fișiere…", "Add files…", "Ajouter des fichiers…", "Aggiungi file…", "Añadir archivos…", "Adicionar ficheiros…", "Dateien hinzufügen…", "Fájlok hozzáadása…"]),
    ("simple.engine.title", ["Precizie", "Accuracy", "Précision", "Precisione", "Precisión", "Precisão", "Genauigkeit", "Pontosság"]),
    ("simple.engine.none", [
        "Tesseract nu este instalat, așa că folosesc motorul propriu: merge, dar e mai slab pe scanări reale. Cu Tesseract instalat, citirea este mai precisă.",
        "Tesseract is not installed, so the built-in engine is used: it works, but is weaker on real scans. With Tesseract installed, reading is more accurate.",
        "Tesseract n'est pas installé : le moteur intégré est utilisé. Il fonctionne, mais lit moins bien les vrais scans. Avec Tesseract, la lecture est plus précise.",
        "Tesseract non è installato, quindi uso il motore integrato: funziona, ma è più debole sulle scansioni reali. Con Tesseract installato la lettura è più precisa.",
        "Tesseract no está instalado, así que se usa el motor propio: funciona, pero es más débil con escaneos reales. Con Tesseract instalado, la lectura es más precisa.",
        "O Tesseract não está instalado, por isso é usado o motor integrado: funciona, mas é mais fraco em digitalizações reais. Com o Tesseract instalado, a leitura é mais precisa.",
        "Tesseract ist nicht installiert, daher wird die eingebaute Engine verwendet: Sie funktioniert, liest echte Scans aber schwächer. Mit Tesseract ist das Lesen genauer.",
        "A Tesseract nincs telepítve, ezért a beépített motor dolgozik: működik, de valódi szkenneléseken gyengébb. Telepített Tesseract mellett pontosabb az olvasás."]),
    ("simple.engine.partial", [
        "Tesseract nu are datele pentru: {langs}. Pentru aceste limbi folosesc motorul propriu, mai slab pe scanări reale.",
        "Tesseract lacks the language data for: {langs}. For these the built-in engine is used, which is weaker on real scans.",
        "Tesseract n'a pas les données pour : {langs}. Pour ces langues, le moteur intégré est utilisé, moins bon sur les vrais scans.",
        "Tesseract non ha i dati per: {langs}. Per queste lingue uso il motore integrato, più debole sulle scansioni reali.",
        "Tesseract no tiene los datos de: {langs}. Para esos idiomas se usa el motor propio, más débil con escaneos reales.",
        "O Tesseract não tem os dados de: {langs}. Para esses idiomas é usado o motor integrado, mais fraco em digitalizações reais.",
        "Tesseract fehlen die Sprachdaten für: {langs}. Dafür wird die eingebaute Engine verwendet, die bei echten Scans schwächer ist.",
        "A Tesseractból hiányoznak a következő nyelvek adatai: {langs}. Ezekhez a beépített motor dolgozik, ami valódi szkenneléseken gyengébb."]),
    ("simple.q1", ["1. Ce fel de document este?", "1. What kind of document is it?", "1. De quel type de document s'agit-il ?", "1. Che tipo di documento è?", "1. ¿Qué tipo de documento es?", "1. Que tipo de documento é?", "1. Um was für ein Dokument handelt es sich?", "1. Milyen típusú dokumentum ez?"]),
    ("simple.q2", ["2. În ce formate vrei rezultatul?", "2. Which formats do you want?", "2. Dans quels formats le voulez-vous ?", "2. In quali formati lo vuoi?", "2. ¿En qué formatos lo quieres?", "2. Em que formatos o quer?", "2. In welchen Formaten möchten Sie das Ergebnis?", "2. Milyen formátumokban kéred az eredményt?"]),
    ("simple.q2.help", ["Poți bifa mai multe.", "You can tick more than one.", "Vous pouvez en cocher plusieurs.", "Puoi sceglierne più di uno.", "Puedes marcar varios.", "Pode assinalar vários.", "Sie können mehrere ankreuzen.", "Többet is bejelölhetsz."]),

    ("simple.type.printed", ["Document tipărit", "Printed document", "Document imprimé", "Documento stampato", "Documento impreso", "Documento impresso", "Gedrucktes Dokument", "Nyomtatott dokumentum"]),
    ("simple.type.printed_hint", ["Scrisori, rapoarte, contracte, pagini A4 scanate.", "Letters, reports, contracts, scanned A4 pages.", "Lettres, rapports, contrats, pages A4 numérisées.", "Lettere, relazioni, contratti, pagine A4 scansionate.", "Cartas, informes, contratos, páginas A4 escaneadas.", "Cartas, relatórios, contratos, páginas A4 digitalizadas.", "Briefe, Berichte, Verträge, gescannte A4-Seiten.", "Levelek, jelentések, szerződések, beszkennelt A4-es oldalak."]),
    ("simple.type.book", ["Carte", "Book", "Livre", "Libro", "Libro", "Livro", "Buch", "Könyv"]),
    ("simple.type.book_hint", ["Pagini curbate la cotor, două pagini pe o scanare, umbră la îndoitură.", "Pages bent at the spine, two pages per scan, shadow near the fold.", "Pages courbées à la reliure, deux pages par scan, ombre au pli.", "Pagine curve al dorso, due pagine per scansione, ombra vicino alla piega.", "Páginas curvadas junto al lomo, dos páginas por escaneo, sombra en el pliegue.", "Páginas curvas junto à lombada, duas páginas por digitalização, sombra na dobra.", "Gewölbte Seiten am Buchrücken, zwei Seiten pro Scan, Schatten am Falz.", "A gerincnél hajló oldalak, két oldal egy beolvasáson, árnyék a hajtásnál."]),
    ("simple.type.newspaper", ["Ziar sau revistă", "Newspaper or magazine", "Journal ou magazine", "Giornale o rivista", "Periódico o revista", "Jornal ou revista", "Zeitung oder Zeitschrift", "Újság vagy magazin"]),
    ("simple.type.newspaper_hint", ["Coloane înguste și text dens, hârtie de calitate slabă.", "Narrow columns and dense text, poor-quality paper.", "Colonnes étroites et texte dense, papier de qualité modeste.", "Colonne strette e testo fitto, carta di qualità scadente.", "Columnas estrechas y texto denso, papel de poca calidad.", "Colunas estreitas e texto denso, papel de fraca qualidade.", "Schmale Spalten und dichter Text, einfaches Papier.", "Keskeny hasábok és sűrű szöveg, gyenge minőségű papír."]),
    ("simple.type.form", ["Formular sau tabel", "Form or table", "Formulaire ou tableau", "Modulo o tabella", "Formulario o tabla", "Formulário ou tabela", "Formular oder Tabelle", "Űrlap vagy táblázat"]),
    ("simple.type.form_hint", ["Câmpuri, linii și tabele; structura se păstrează.", "Fields, lines and tables; the structure is kept.", "Champs, lignes et tableaux ; la structure est conservée.", "Campi, righe e tabelle; la struttura viene mantenuta.", "Campos, líneas y tablas; se conserva la estructura.", "Campos, linhas e tabelas; a estrutura é mantida.", "Felder, Linien und Tabellen; die Struktur bleibt erhalten.", "Mezők, vonalak és táblázatok; a szerkezet megmarad."]),
    ("simple.type.old", ["Document vechi sau uzat", "Old or worn document", "Document ancien ou abîmé", "Documento vecchio o consumato", "Documento antiguo o deteriorado", "Documento antigo ou desgastado", "Altes oder abgenutztes Dokument", "Régi vagy kopott dokumentum"]),
    ("simple.type.old_hint", ["Hârtie îngălbenită, cerneală pală, pete, text care se vede prin foaie.", "Yellowed paper, faded ink, stains, text showing through the page.", "Papier jauni, encre pâle, taches, texte qui transparaît.", "Carta ingiallita, inchiostro sbiadito, macchie, testo che traspare.", "Papel amarillento, tinta pálida, manchas, texto que se transparenta.", "Papel amarelecido, tinta desbotada, manchas, texto que se vê por transparência.", "Vergilbtes Papier, blasse Tinte, Flecken, durchscheinender Text.", "Megsárgult papír, halvány tinta, foltok, átütő szöveg."]),
    ("simple.type.photo", ["Fotografie făcută cu telefonul", "Photo taken with a phone", "Photo prise avec un téléphone", "Foto scattata con il telefono", "Foto hecha con el móvil", "Fotografia tirada com o telemóvel", "Mit dem Handy fotografiert", "Telefonnal készült fénykép"]),
    ("simple.type.photo_hint", ["Pagină fotografiată: perspectivă, umbre, degete pe margine.", "A photographed page: perspective, shadows, fingers at the edge.", "Page photographiée : perspective, ombres, doigts sur le bord.", "Pagina fotografata: prospettiva, ombre, dita sul bordo.", "Página fotografiada: perspectiva, sombras, dedos en el borde.", "Página fotografada: perspetiva, sombras, dedos na margem.", "Fotografierte Seite: Perspektive, Schatten, Finger am Rand.", "Lefényképezett oldal: perspektíva, árnyékok, ujjak a szélén."]),

    ("simple.fmt.docx", ["Word (.docx)", "Word (.docx)", "Word (.docx)", "Word (.docx)", "Word (.docx)", "Word (.docx)", "Word (.docx)", "Word (.docx)"]),
    ("simple.fmt.docx_hint", ["Se deschide în Word, LibreOffice și Google Docs.", "Opens in Word, LibreOffice and Google Docs.", "S'ouvre dans Word, LibreOffice et Google Docs.", "Si apre in Word, LibreOffice e Google Docs.", "Se abre en Word, LibreOffice y Google Docs.", "Abre no Word, no LibreOffice e no Google Docs.", "Öffnet sich in Word, LibreOffice und Google Docs.", "Megnyitható Wordben, LibreOffice-ban és a Google Dokumentumokban."]),
    ("simple.fmt.pdf", ["PDF cu text căutabil", "PDF with searchable text", "PDF avec texte recherchable", "PDF con testo ricercabile", "PDF con texto buscable", "PDF com texto pesquisável", "PDF mit durchsuchbarem Text", "PDF kereshető szöveggel"]),
    ("simple.fmt.pdf_hint", ["Aceeași pagină, dar poți căuta și copia textul.", "The same page, but you can search and copy the text.", "La même page, mais le texte est cherchable et copiable.", "La stessa pagina, ma puoi cercare e copiare il testo.", "La misma página, pero puedes buscar y copiar el texto.", "A mesma página, mas pode pesquisar e copiar o texto.", "Dieselbe Seite, aber der Text ist durchsuchbar und kopierbar.", "Ugyanaz az oldal, de a szöveg kereshető és másolható."]),
    ("simple.fmt.txt", ["Text simplu (.txt)", "Plain text (.txt)", "Texte brut (.txt)", "Testo semplice (.txt)", "Texto sin formato (.txt)", "Texto simples (.txt)", "Reiner Text (.txt)", "Egyszerű szöveg (.txt)"]),
    ("simple.fmt.txt_hint", ["Doar textul, fără formatare.", "Just the text, no formatting.", "Seulement le texte, sans mise en forme.", "Solo il testo, senza formattazione.", "Solo el texto, sin formato.", "Apenas o texto, sem formatação.", "Nur der Text, ohne Formatierung.", "Csak a szöveg, formázás nélkül."]),
    ("simple.fmt.odt", ["OpenDocument (.odt)", "OpenDocument (.odt)", "OpenDocument (.odt)", "OpenDocument (.odt)", "OpenDocument (.odt)", "OpenDocument (.odt)", "OpenDocument (.odt)", "OpenDocument (.odt)"]),
    ("simple.fmt.odt_hint", ["Pentru LibreOffice și alte programe libere.", "For LibreOffice and other free software.", "Pour LibreOffice et d'autres logiciels libres.", "Per LibreOffice e altri programmi liberi.", "Para LibreOffice y otros programas libres.", "Para o LibreOffice e outros programas livres.", "Für LibreOffice und andere freie Programme.", "LibreOffice-hoz és más szabad programokhoz."]),
    ("simple.fmt.xlsx", ["Excel (.xlsx)", "Excel (.xlsx)", "Excel (.xlsx)", "Excel (.xlsx)", "Excel (.xlsx)", "Excel (.xlsx)", "Excel (.xlsx)", "Excel (.xlsx)"]),
    ("simple.fmt.xlsx_hint", ["Tabelele găsite în pagini.", "The tables found in the pages.", "Les tableaux trouvés dans les pages.", "Le tabelle trovate nelle pagine.", "Las tablas encontradas en las páginas.", "As tabelas encontradas nas páginas.", "Die in den Seiten gefundenen Tabellen.", "Az oldalakon talált táblázatok."]),
    ("simple.fmt.epub", ["Carte electronică (.epub)", "E-book (.epub)", "Livre numérique (.epub)", "E-book (.epub)", "Libro electrónico (.epub)", "Livro eletrónico (.epub)", "E-Book (.epub)", "E-könyv (.epub)"]),
    ("simple.fmt.epub_hint", ["Pentru cititoare de cărți electronice și telefoane.", "For e-readers and phones.", "Pour liseuses et téléphones.", "Per e-reader e telefoni.", "Para lectores de libros electrónicos y móviles.", "Para leitores de livros eletrónicos e telemóveis.", "Für E-Reader und Handys.", "E-könyv-olvasókhoz és telefonokhoz."]),
    ("simple.fmt.html", ["Pagină web (.html)", "Web page (.html)", "Page web (.html)", "Pagina web (.html)", "Página web (.html)", "Página web (.html)", "Webseite (.html)", "Weboldal (.html)"]),
    ("simple.fmt.html_hint", ["Se deschide în orice browser.", "Opens in any browser.", "S'ouvre dans n'importe quel navigateur.", "Si apre in qualsiasi browser.", "Se abre en cualquier navegador.", "Abre em qualquer navegador.", "Öffnet sich in jedem Browser.", "Bármely böngészőben megnyitható."]),
    ("simple.fmt.md", ["Markdown (.md)", "Markdown (.md)", "Markdown (.md)", "Markdown (.md)", "Markdown (.md)", "Markdown (.md)", "Markdown (.md)", "Markdown (.md)"]),
    ("simple.fmt.md_hint", ["Text cu marcaje simple, pentru notițe și site-uri.", "Text with simple markup, for notes and websites.", "Texte à balisage simple, pour notes et sites web.", "Testo con marcatura semplice, per appunti e siti.", "Texto con marcas simples, para notas y sitios web.", "Texto com marcação simples, para notas e sítios web.", "Text mit einfacher Auszeichnung, für Notizen und Websites.", "Egyszerű jelölésű szöveg jegyzetekhez és weboldalakhoz."]),
    ("simple.more_formats", ["Mai multe formate", "More formats", "Plus de formats", "Altri formati", "Más formatos", "Mais formatos", "Weitere Formate", "További formátumok"]),
    ("simple.out.where", ["Se salvează în: {dir}", "Saved in: {dir}", "Enregistré dans : {dir}", "Salvato in: {dir}", "Se guarda en: {dir}", "Guardado em: {dir}", "Gespeichert in: {dir}", "Mentés ide: {dir}"]),
    ("simple.out.change", ["Schimbă folderul…", "Change folder…", "Changer de dossier…", "Cambia cartella…", "Cambiar carpeta…", "Mudar de pasta…", "Ordner ändern…", "Mappa módosítása…"]),

    // ---- more options
    ("simple.more", ["Mai multe opțiuni", "More options", "Plus d'options", "Altre opzioni", "Más opciones", "Mais opções", "Weitere Optionen", "További beállítások"]),
    ("simple.opt.lang", ["Limba textului", "Language of the text", "Langue du texte", "Lingua del testo", "Idioma del texto", "Idioma do texto", "Sprache des Textes", "A szöveg nyelve"]),
    ("simple.opt.lang_help", [
        "„Automat” alege limba fiecărei pagini dintre română, engleză și franceză.",
        "“Automatic” picks the language of each page among Romanian, English and French.",
        "« Automatique » choisit la langue de chaque page parmi le roumain, l'anglais et le français.",
        "«Automatico» sceglie la lingua di ogni pagina tra rumeno, inglese e francese.",
        "«Automático» elige el idioma de cada página entre rumano, inglés y francés.",
        "«Automático» escolhe o idioma de cada página entre romeno, inglês e francês.",
        "„Automatisch“ wählt die Sprache jeder Seite unter Rumänisch, Englisch und Französisch.",
        "Az „Automatikus” oldalanként választ a román, az angol és a francia közül."]),
    ("simple.opt.careful", ["Citire atentă (mai lentă)", "Careful reading (slower)", "Lecture attentive (plus lente)", "Lettura attenta (più lenta)", "Lectura atenta (más lenta)", "Leitura atenta (mais lenta)", "Sorgfältiges Lesen (langsamer)", "Gondos olvasás (lassabb)"]),
    ("simple.opt.careful_help", [
        "Citește fiecare rând de trei ori și o alege pe cea mai sigură. Doar cu motorul propriu.",
        "Reads each line three times and keeps the safest reading. Built-in engine only.",
        "Lit chaque ligne trois fois et garde la lecture la plus sûre. Moteur intégré uniquement.",
        "Legge ogni riga tre volte e tiene la lettura più sicura. Solo con il motore integrato.",
        "Lee cada línea tres veces y se queda con la lectura más segura. Solo con el motor propio.",
        "Lê cada linha três vezes e fica com a leitura mais segura. Apenas com o motor integrado.",
        "Liest jede Zeile dreimal und behält die sicherste Lesung. Nur mit der eingebauten Engine.",
        "Minden sort háromszor olvas be, és a legbiztosabb olvasatot tartja meg. Csak a beépített motorral."]),
    ("simple.opt.modern", [
        "Ortografie românească actuală (de exemplu „sînt” devine „sunt”)",
        "Today's Romanian spelling (for example “sînt” becomes “sunt”)",
        "Orthographe roumaine actuelle (par exemple « sînt » devient « sunt »)",
        "Ortografia rumena attuale (ad esempio «sînt» diventa «sunt»)",
        "Ortografía rumana actual (por ejemplo «sînt» pasa a «sunt»)",
        "Ortografia romena atual (por exemplo, «sînt» passa a «sunt»)",
        "Heutige rumänische Rechtschreibung (zum Beispiel wird „sînt“ zu „sunt“)",
        "Mai román helyesírás (például a „sînt” „sunt” lesz)"]),
    ("simple.opt.pdfa", ["PDF/A pentru arhivare de lungă durată", "PDF/A for long-term archiving", "PDF/A pour l'archivage à long terme", "PDF/A per l'archiviazione a lungo termine", "PDF/A para archivo a largo plazo", "PDF/A para arquivo de longa duração", "PDF/A zur Langzeitarchivierung", "PDF/A hosszú távú archiváláshoz"]),
    ("simple.opt.advanced", ["Toate opțiunile, în modul avansat…", "All options, in advanced mode…", "Toutes les options, en mode avancé…", "Tutte le opzioni, in modalità avanzata…", "Todas las opciones, en modo avanzado…", "Todas as opções, no modo avançado…", "Alle Optionen im erweiterten Modus…", "Összes beállítás, haladó módban…"]),
    ("simple.opt.advanced_help", [
        "Alegerile de mai sus (tipul documentului, limba) se aplică și acolo.",
        "Your choices here (kind of document, language) carry over.",
        "Vos choix ici (type de document, langue) sont repris là-bas.",
        "Le tue scelte qui (tipo di documento, lingua) vengono riprese lì.",
        "Tus elecciones aquí (tipo de documento, idioma) se aplican allí también.",
        "As suas escolhas aqui (tipo de documento, idioma) passam para lá.",
        "Ihre Auswahl hier (Dokumentart, Sprache) wird dort übernommen.",
        "Az itteni választásaid (dokumentumtípus, nyelv) átkerülnek oda is."]),
    ("simple.lang.auto", ["Automat (română, engleză, franceză)", "Automatic (Romanian, English, French)", "Automatique (roumain, anglais, français)", "Automatico (rumeno, inglese, francese)", "Automático (rumano, inglés, francés)", "Automático (romeno, inglês, francês)", "Automatisch (Rumänisch, Englisch, Französisch)", "Automatikus (román, angol, francia)"]),
    ("simple.lang.ro", ["Română", "Romanian", "Roumain", "Rumeno", "Rumano", "Romeno", "Rumänisch", "Román"]),
    ("simple.lang.en", ["Engleză", "English", "Anglais", "Inglese", "Inglés", "Inglês", "Englisch", "Angol"]),
    ("simple.lang.fr", ["Franceză", "French", "Français", "Francese", "Francés", "Francês", "Französisch", "Francia"]),
    ("simple.lang.ro_en", ["Română și engleză", "Romanian and English", "Roumain et anglais", "Rumeno e inglese", "Rumano e inglés", "Romeno e inglês", "Rumänisch und Englisch", "Román és angol"]),
    ("simple.lang.ro_fr", ["Română și franceză", "Romanian and French", "Roumain et français", "Rumeno e francese", "Rumano y francés", "Romeno e francês", "Rumänisch und Französisch", "Román és francia"]),
    ("simple.lang.en_fr", ["Engleză și franceză", "English and French", "Anglais et français", "Inglese e francese", "Inglés y francés", "Inglês e francês", "Englisch und Französisch", "Angol és francia"]),
    ("simple.go", ["Convertește", "Convert", "Convertir", "Converti", "Convertir", "Converter", "Umwandeln", "Átalakítás"]),
    ("simple.go.none", ["Bifează cel puțin un format ca să continui.", "Tick at least one format to continue.", "Cochez au moins un format pour continuer.", "Seleziona almeno un formato per continuare.", "Marca al menos un formato para continuar.", "Assinale pelo menos um formato para continuar.", "Kreuzen Sie mindestens ein Format an, um fortzufahren.", "Jelölj be legalább egy formátumot a folytatáshoz."]),

    // ---- reading
    ("simple.work.title", ["Se citesc paginile…", "Reading the pages…", "Lecture des pages…", "Lettura delle pagine…", "Leyendo las páginas…", "A ler as páginas…", "Seiten werden gelesen…", "Az oldalak olvasása…"]),
    ("simple.work.progress", ["Pagini citite: {done} din {total}", "Pages read: {done} of {total}", "Pages lues : {done} sur {total}", "Pagine lette: {done} di {total}", "Páginas leídas: {done} de {total}", "Páginas lidas: {done} de {total}", "Gelesene Seiten: {done} von {total}", "Beolvasott oldalak: {done} / {total}"]),
    ("simple.work.elapsed", ["Timp scurs: {secs} s", "Elapsed: {secs} s", "Temps écoulé : {secs} s", "Tempo trascorso: {secs} s", "Tiempo transcurrido: {secs} s", "Tempo decorrido: {secs} s", "Vergangene Zeit: {secs} s", "Eltelt idő: {secs} s"]),
    ("simple.work.left", ["Timp rămas, aproximativ: {secs} s", "About {secs} s left", "Environ {secs} s restantes", "Circa {secs} s rimanenti", "Quedan unos {secs} s", "Faltam cerca de {secs} s", "Etwa {secs} s verbleibend", "Körülbelül {secs} s van hátra"]),
    ("simple.work.hint", [
        "Poți lăsa fereastra deschisă; când e gata, apar rezultatele.",
        "You can leave the window open; the results appear when it is done.",
        "Vous pouvez laisser la fenêtre ouverte ; les résultats s'affichent à la fin.",
        "Puoi lasciare la finestra aperta; i risultati appaiono alla fine.",
        "Puedes dejar la ventana abierta; los resultados aparecen al terminar.",
        "Pode deixar a janela aberta; os resultados aparecem no fim.",
        "Sie können das Fenster geöffnet lassen; die Ergebnisse erscheinen am Ende.",
        "Hagyhatod nyitva az ablakot; a végén megjelennek az eredmények."]),
    ("simple.work.cancel", ["Anulează", "Cancel", "Annuler", "Annulla", "Cancelar", "Cancelar", "Abbrechen", "Mégse"]),
    ("simple.work.cancelling", ["Se oprește…", "Stopping…", "Arrêt en cours…", "Interruzione…", "Deteniendo…", "A parar…", "Wird beendet…", "Leállítás…"]),
    ("simple.work.stopped", [
        "Conversia a fost oprită. Nu s-a scris niciun fișier.",
        "The conversion was stopped. No file was written.",
        "La conversion a été arrêtée. Aucun fichier n'a été écrit.",
        "La conversione è stata interrotta. Nessun file è stato scritto.",
        "La conversión se detuvo. No se escribió ningún archivo.",
        "A conversão foi interrompida. Nenhum ficheiro foi escrito.",
        "Die Umwandlung wurde abgebrochen. Es wurde keine Datei geschrieben.",
        "Az átalakítást leállítottad. Nem készült fájl."]),
    ("simple.err.title", ["Nu am putut termina conversia", "The conversion could not be finished", "La conversion n'a pas pu aboutir", "Non sono riuscito a completare la conversione", "No se pudo completar la conversión", "Não foi possível concluir a conversão", "Die Umwandlung konnte nicht abgeschlossen werden", "Az átalakítást nem sikerült befejezni"]),
    ("simple.err.detail", ["Detalii tehnice: {msg}", "Technical details: {msg}", "Détails techniques : {msg}", "Dettagli tecnici: {msg}", "Detalles técnicos: {msg}", "Detalhes técnicos: {msg}", "Technische Details: {msg}", "Műszaki részletek: {msg}"]),
    ("simple.err.again", ["Încearcă din nou", "Try again", "Réessayer", "Riprova", "Intentar de nuevo", "Tentar novamente", "Erneut versuchen", "Próbáld újra"]),
    ("simple.err.change", ["Alege alte fișiere", "Choose other files", "Choisir d'autres fichiers", "Scegli altri file", "Elegir otros archivos", "Escolher outros ficheiros", "Andere Dateien wählen", "Más fájlok választása"]),

    // ---- the result
    ("simple.done.title", ["Gata: documentele sunt făcute", "Done: your documents are ready", "Terminé : vos documents sont prêts", "Fatto: i documenti sono pronti", "Listo: tus documentos están hechos", "Pronto: os seus documentos estão feitos", "Fertig: Ihre Dokumente sind erstellt", "Kész: elkészültek a dokumentumok"]),
    ("simple.done.title_notes", ["Gata, cu câteva observații", "Done, with a few notes", "Terminé, avec quelques remarques", "Fatto, con alcune note", "Listo, con algunas observaciones", "Pronto, com algumas observações", "Fertig, mit einigen Hinweisen", "Kész, néhány megjegyzéssel"]),
    ("simple.done.summary", ["Pagini: {pages} · Cuvinte: {words} · Limba: {lang} · Timp: {secs} s", "Pages: {pages} · Words: {words} · Language: {lang} · Time: {secs} s", "Pages : {pages} · Mots : {words} · Langue : {lang} · Durée : {secs} s", "Pagine: {pages} · Parole: {words} · Lingua: {lang} · Tempo: {secs} s", "Páginas: {pages} · Palabras: {words} · Idioma: {lang} · Tiempo: {secs} s", "Páginas: {pages} · Palavras: {words} · Idioma: {lang} · Tempo: {secs} s", "Seiten: {pages} · Wörter: {words} · Sprache: {lang} · Zeit: {secs} s", "Oldalak: {pages} · Szavak: {words} · Nyelv: {lang} · Idő: {secs} s"]),
    ("simple.done.blank", [" · Pagini goale sărite: {n}", " · Blank pages skipped: {n}", " · Pages vides ignorées : {n}", " · Pagine vuote saltate: {n}", " · Páginas en blanco omitidas: {n}", " · Páginas em branco ignoradas: {n}", " · Leere Seiten übersprungen: {n}", " · Kihagyott üres oldalak: {n}"]),
    ("simple.done.pagelangs", ["Limba citită pe pagini: {langs}", "Language read per page: {langs}", "Langue lue par page : {langs}", "Lingua letta per pagina: {langs}", "Idioma leído por página: {langs}", "Idioma lido por página: {langs}", "Gelesene Sprache je Seite: {langs}", "Oldalankénti nyelv: {langs}"]),
    ("simple.done.engine", ["Motor de citire: {engine}", "Reading engine: {engine}", "Moteur de lecture : {engine}", "Motore di lettura: {engine}", "Motor de lectura: {engine}", "Motor de leitura: {engine}", "OCR-Engine: {engine}", "Felismerő motor: {engine}"]),
    ("simple.done.again", ["Convertește alte fișiere", "Convert other files", "Convertir d'autres fichiers", "Converti altri file", "Convertir otros archivos", "Converter outros ficheiros", "Andere Dateien umwandeln", "Más fájlok átalakítása"]),
    ("simple.done.folder", ["Deschide folderul", "Open the folder", "Ouvrir le dossier", "Apri la cartella", "Abrir la carpeta", "Abrir a pasta", "Ordner öffnen", "Mappa megnyitása"]),
    ("simple.done.failed", ["Unele pagini nu au putut fi citite", "Some pages could not be read", "Certaines pages n'ont pas pu être lues", "Alcune pagine non si sono potute leggere", "Algunas páginas no se pudieron leer", "Algumas páginas não puderam ser lidas", "Einige Seiten konnten nicht gelesen werden", "Néhány oldalt nem sikerült beolvasni"]),
    ("simple.done.unmade", ["Unele formate nu s-au putut face", "Some formats could not be made", "Certains formats n'ont pas pu être créés", "Alcuni formati non si sono potuti creare", "Algunos formatos no se pudieron crear", "Alguns formatos não puderam ser criados", "Einige Formate konnten nicht erstellt werden", "Néhány formátum nem készülhetett el"]),
    ("simple.done.leave_warn", [
        "PDF-ul nu are încă corecturile tale. Apasă din nou ca să continui fără ele, sau actualizează întâi PDF-ul (fila Fișiere).",
        "The PDF does not have your corrections yet. Press again to continue without them, or update the PDF first (Files tab).",
        "Le PDF n'a pas encore vos corrections. Appuyez à nouveau pour continuer sans elles, ou mettez d'abord le PDF à jour (onglet Fichiers).",
        "Il PDF non ha ancora le tue correzioni. Premi di nuovo per continuare senza, oppure aggiorna prima il PDF (scheda File).",
        "El PDF aún no tiene tus correcciones. Pulsa de nuevo para continuar sin ellas, o actualiza antes el PDF (pestaña Archivos).",
        "O PDF ainda não tem as suas correções. Prima de novo para continuar sem elas, ou atualize primeiro o PDF (separador Ficheiros).",
        "Das PDF enthält Ihre Korrekturen noch nicht. Klicken Sie erneut, um ohne sie fortzufahren, oder aktualisieren Sie zuerst das PDF (Reiter Dateien).",
        "A PDF még nem tartalmazza a javításaidat. Nyomd meg újra a folytatáshoz nélkülük, vagy előbb frissítsd a PDF-et (Fájlok fül)."]),
    ("simple.done.newfiles", ["Ai adăugat fișiere noi în fereastră.", "You added new files to the window.", "Vous avez ajouté de nouveaux fichiers à la fenêtre.", "Hai aggiunto nuovi file alla finestra.", "Has añadido archivos nuevos a la ventana.", "Adicionou novos ficheiros à janela.", "Sie haben neue Dateien zum Fenster hinzugefügt.", "Új fájlokat adtál az ablakhoz."]),
    ("simple.done.newfiles_go", ["Începe cu fișierele noi", "Start with the new files", "Commencer avec les nouveaux fichiers", "Inizia con i nuovi file", "Empezar con los archivos nuevos", "Começar com os novos ficheiros", "Mit den neuen Dateien beginnen", "Kezdés az új fájlokkal"]),
    ("simple.unmade.table", ["nu s-a găsit niciun tabel", "no table was found", "aucun tableau trouvé", "nessuna tabella trovata", "no se encontró ninguna tabla", "nenhuma tabela encontrada", "keine Tabelle gefunden", "nem találtunk táblázatot"]),
    ("simple.unmade.text", ["nu s-a citit niciun text", "no text was read", "aucun texte lu", "nessun testo letto", "no se leyó ningún texto", "nenhum texto lido", "kein Text gelesen", "nem olvastunk be szöveget"]),

    ("simple.tab.edit", ["Corectează", "Correct", "Corriger", "Correggi", "Corregir", "Corrigir", "Korrigieren", "Javítás"]),
    ("simple.tab.preview", ["Previzualizare", "Preview", "Aperçu", "Anteprima", "Vista previa", "Pré-visualização", "Vorschau", "Előnézet"]),
    ("simple.tab.files", ["Fișiere", "Files", "Fichiers", "File", "Archivos", "Ficheiros", "Dateien", "Fájlok"]),

    // ---- correcting
    ("simple.edit.page", ["Pagina {n} din {total}", "Page {n} of {total}", "Page {n} sur {total}", "Pagina {n} di {total}", "Página {n} de {total}", "Página {n} de {total}", "Seite {n} von {total}", "{n}. oldal / {total}"]),
    ("simple.edit.prev", ["< Pagina anterioară", "< Previous page", "< Page précédente", "< Pagina precedente", "< Página anterior", "< Página anterior", "< Vorherige Seite", "< Előző oldal"]),
    ("simple.edit.next", ["Pagina următoare >", "Next page >", "Page suivante >", "Pagina successiva >", "Página siguiente >", "Página seguinte >", "Nächste Seite >", "Következő oldal >"]),
    ("simple.edit.unsure_next", ["Următorul cuvânt nesigur", "Next doubtful word", "Prochain mot douteux", "Prossima parola dubbia", "Siguiente palabra dudosa", "Próxima palavra duvidosa", "Nächstes unsicheres Wort", "Következő bizonytalan szó"]),
    ("simple.edit.unsure_count", [
        "Cuvinte nesigure: {here} pe această pagină, {total} în total",
        "Doubtful words: {here} on this page, {total} in all",
        "Mots douteux : {here} sur cette page, {total} au total",
        "Parole dubbie: {here} in questa pagina, {total} in tutto",
        "Palabras dudosas: {here} en esta página, {total} en total",
        "Palavras duvidosas: {here} nesta página, {total} no total",
        "Unsichere Wörter: {here} auf dieser Seite, {total} insgesamt",
        "Bizonytalan szavak: {here} ezen az oldalon, összesen {total}"]),
    ("simple.edit.img_smaller", ["Imagine mai mică", "Smaller image", "Image plus petite", "Immagine più piccola", "Imagen más pequeña", "Imagem menor", "Kleineres Bild", "Kisebb kép"]),
    ("simple.edit.img_larger", ["Imagine mai mare", "Larger image", "Image plus grande", "Immagine più grande", "Imagen más grande", "Imagem maior", "Größeres Bild", "Nagyobb kép"]),
    ("simple.edit.image", ["Pagina scanată", "The scanned page", "La page numérisée", "La pagina scansionata", "La página escaneada", "A página digitalizada", "Die gescannte Seite", "A beolvasott oldal"]),
    ("simple.edit.image_alt", [
        "Pagina {n} din {total}, așa cum a fost scanată; cuvintele nesigure au chenar",
        "Page {n} of {total} as scanned; doubtful words have a frame",
        "Page {n} sur {total} telle que numérisée ; les mots douteux sont encadrés",
        "Pagina {n} di {total} come scansionata; le parole dubbie hanno un riquadro",
        "Página {n} de {total} tal como se escaneó; las palabras dudosas tienen un marco",
        "Página {n} de {total} tal como foi digitalizada; as palavras duvidosas têm moldura",
        "Seite {n} von {total} wie gescannt; unsichere Wörter sind umrahmt",
        "{n}. oldal / {total}, ahogy beolvastuk; a bizonytalan szavak keretet kaptak"]),
    ("simple.edit.noimage", ["Imaginea paginii nu este disponibilă.", "The page image is not available.", "L'image de la page n'est pas disponible.", "L'immagine della pagina non è disponibile.", "La imagen de la página no está disponible.", "A imagem da página não está disponível.", "Das Seitenbild ist nicht verfügbar.", "Az oldal képe nem érhető el."]),
    ("simple.edit.editor", ["Textul paginii (poți să-l modifici)", "Text of the page (you can edit it)", "Texte de la page (modifiable)", "Testo della pagina (puoi modificarlo)", "Texto de la página (puedes editarlo)", "Texto da página (pode editá-lo)", "Text der Seite (bearbeitbar)", "Az oldal szövege (szerkeszthető)"]),
    ("simple.edit.hint", [
        "Corectează textul ca într-un editor obișnuit; fișierele se actualizează singure.",
        "Correct the text as in any editor; the files update by themselves.",
        "Corrigez le texte comme dans un éditeur ordinaire ; les fichiers se mettent à jour tout seuls.",
        "Correggi il testo come in un normale editor; i file si aggiornano da soli.",
        "Corrige el texto como en cualquier editor; los archivos se actualizan solos.",
        "Corrija o texto como num editor normal; os ficheiros atualizam-se sozinhos.",
        "Korrigieren Sie den Text wie in jedem Editor; die Dateien aktualisieren sich selbst.",
        "Javítsd a szöveget, mint bármely szerkesztőben; a fájlok maguktól frissülnek."]),
    ("simple.edit.changed", [
        "Cuvinte schimbate: {changed} · adăugate: {added} · șterse: {removed}",
        "Words changed: {changed} · added: {added} · removed: {removed}",
        "Mots modifiés : {changed} · ajoutés : {added} · supprimés : {removed}",
        "Parole cambiate: {changed} · aggiunte: {added} · eliminate: {removed}",
        "Palabras cambiadas: {changed} · añadidas: {added} · eliminadas: {removed}",
        "Palavras alteradas: {changed} · adicionadas: {added} · removidas: {removed}",
        "Geänderte Wörter: {changed} · hinzugefügt: {added} · entfernt: {removed}",
        "Módosított szavak: {changed} · hozzáadott: {added} · törölt: {removed}"]),
    ("simple.save.saved", ["Salvat automat.", "Saved automatically.", "Enregistré automatiquement.", "Salvato automaticamente.", "Guardado automáticamente.", "Guardado automaticamente.", "Automatisch gespeichert.", "Automatikusan mentve."]),
    ("simple.save.saving", ["Se salvează…", "Saving…", "Enregistrement…", "Salvataggio…", "Guardando…", "A guardar…", "Speichern…", "Mentés…"]),
    ("simple.save.pending", [
        "Modificări încă nesalvate; se salvează singure în câteva clipe.",
        "Changes not saved yet; they will be saved by themselves in a moment.",
        "Modifications pas encore enregistrées ; elles le seront toutes seules dans un instant.",
        "Modifiche non ancora salvate; si salveranno da sole tra un attimo.",
        "Cambios aún sin guardar; se guardarán solos en un momento.",
        "Alterações ainda não guardadas; serão guardadas sozinhas dentro de instantes.",
        "Änderungen noch nicht gespeichert; sie werden gleich automatisch gespeichert.",
        "A módosítások még nincsenek mentve; hamarosan maguktól mentődnek."]),
    ("simple.save.failed", ["Nu s-a putut salva: {msg}", "Could not save: {msg}", "Enregistrement impossible : {msg}", "Impossibile salvare: {msg}", "No se pudo guardar: {msg}", "Não foi possível guardar: {msg}", "Speichern nicht möglich: {msg}", "A mentés nem sikerült: {msg}"]),
    ("simple.save.moved", [
        "Fișierul „{old}” fusese modificat de altcineva; corecturile sunt în „{new}”.",
        "The file “{old}” was changed by someone else; your corrections are in “{new}”.",
        "Le fichier « {old} » a été modifié par quelqu'un d'autre ; vos corrections sont dans « {new} ».",
        "Il file «{old}» era stato modificato da qualcun altro; le tue correzioni sono in «{new}».",
        "El archivo «{old}» fue modificado por otra persona; tus correcciones están en «{new}».",
        "O ficheiro «{old}» foi alterado por outra pessoa; as suas correções estão em «{new}».",
        "Die Datei „{old}“ wurde von jemand anderem geändert; Ihre Korrekturen stehen in „{new}“.",
        "A(z) „{old}” fájlt valaki más módosította; a javításaid ebben vannak: „{new}”."]),

    // ---- preview
    ("simple.prev.as", ["Previzualizare pentru:", "Preview of:", "Aperçu de :", "Anteprima di:", "Vista previa de:", "Pré-visualização de:", "Vorschau für:", "Előnézet ehhez:"]),
    ("simple.prev.doc_note", [
        "Pagina {n}, așa cum o păstrează fișierul (titluri, paragrafe și tabele, dacă pagina are). Aspectul exact depinde de programul care deschide fișierul.",
        "Page {n} as the file holds it (headings, paragraphs and tables, if the page has any). The exact look depends on the program that opens the file.",
        "Page {n} telle que le fichier la conserve (titres, paragraphes et tableaux, s'il y en a). L'aspect exact dépend du programme qui ouvre le fichier.",
        "Pagina {n} come la conserva il file (titoli, paragrafi e tabelle, se presenti). L'aspetto esatto dipende dal programma che apre il file.",
        "Página {n} tal como la guarda el archivo (títulos, párrafos y tablas, si los hay). El aspecto exacto depende del programa que abra el archivo.",
        "Página {n} tal como o ficheiro a guarda (títulos, parágrafos e tabelas, se existirem). O aspeto exato depende do programa que abrir o ficheiro.",
        "Seite {n}, wie die Datei sie enthält (Überschriften, Absätze und Tabellen, falls vorhanden). Das genaue Aussehen hängt vom Programm ab, das die Datei öffnet.",
        "A(z) {n}. oldal úgy, ahogy a fájl tartalmazza (címsorok, bekezdések és táblázatok, ha vannak). A pontos megjelenés a fájlt megnyitó programtól függ."]),
    ("simple.prev.text_note", [
        "Conținutul fișierului, așa cum va fi scris pe disc (pagina curentă).",
        "The file's content as it will be written (current page).",
        "Le contenu du fichier tel qu'il sera écrit (page courante).",
        "Il contenuto del file così come verrà scritto (pagina corrente).",
        "El contenido del archivo tal como se escribirá (página actual).",
        "O conteúdo do ficheiro tal como será escrito (página atual).",
        "Der Inhalt der Datei, wie er geschrieben wird (aktuelle Seite).",
        "A fájl tartalma, ahogy ki lesz írva (az aktuális oldal)."]),
    ("simple.prev.pdf_note", [
        "PDF-ul păstrează imaginea paginii; textul citit stă ascuns sub ea, pentru căutare și copiere.",
        "The PDF keeps the page picture; the recognised text sits hidden under it for searching and copying.",
        "Le PDF garde l'image de la page ; le texte reconnu est caché dessous pour la recherche et la copie.",
        "Il PDF conserva l'immagine della pagina; il testo riconosciuto resta nascosto sotto per ricerca e copia.",
        "El PDF conserva la imagen de la página; el texto reconocido queda oculto debajo para buscar y copiar.",
        "O PDF mantém a imagem da página; o texto reconhecido fica escondido por baixo, para pesquisa e cópia.",
        "Das PDF behält das Seitenbild; der erkannte Text liegt unsichtbar darunter, für Suche und Kopieren.",
        "A PDF megtartja az oldal képét; a felismert szöveg rejtve van alatta, kereséshez és másoláshoz."]),
    ("simple.prev.xlsx_note", [
        "Tabelele găsite pe pagina {n}, așa cum vor fi în foile Excel.",
        "Tables found on page {n}, as they will be in the Excel sheets.",
        "Tableaux trouvés sur la page {n}, tels qu'ils seront dans les feuilles Excel.",
        "Tabelle trovate nella pagina {n}, come saranno nei fogli Excel.",
        "Tablas encontradas en la página {n}, como estarán en las hojas de Excel.",
        "Tabelas encontradas na página {n}, como estarão nas folhas do Excel.",
        "Auf Seite {n} gefundene Tabellen, so wie sie in den Excel-Blättern stehen.",
        "A(z) {n}. oldalon talált táblázatok, ahogy az Excel-lapokon lesznek."]),
    ("simple.prev.no_table", ["Pe această pagină nu s-a găsit niciun tabel.", "No table was found on this page.", "Aucun tableau n'a été trouvé sur cette page.", "Nessuna tabella trovata in questa pagina.", "No se encontró ninguna tabla en esta página.", "Não foi encontrada nenhuma tabela nesta página.", "Auf dieser Seite wurde keine Tabelle gefunden.", "Ezen az oldalon nem találtunk táblázatot."]),
    ("simple.prev.no_text", ["Pe această pagină nu s-a citit niciun text.", "No text was read on this page.", "Aucun texte n'a été lu sur cette page.", "Nessun testo letto in questa pagina.", "No se leyó ningún texto en esta página.", "Não foi lido nenhum texto nesta página.", "Auf dieser Seite wurde kein Text gelesen.", "Ezen az oldalon nem olvastunk be szöveget."]),
    ("simple.prev.picture", ["[imagine]", "[picture]", "[image]", "[immagine]", "[imagen]", "[imagem]", "[Bild]", "[kép]"]),

    // ---- files
    ("simple.files.open", ["Deschide", "Open", "Ouvrir", "Apri", "Abrir", "Abrir", "Öffnen", "Megnyitás"]),
    ("simple.files.show", ["Arată în folder", "Show in folder", "Afficher dans le dossier", "Mostra nella cartella", "Mostrar en la carpeta", "Mostrar na pasta", "Im Ordner anzeigen", "Megjelenítés a mappában"]),
    ("simple.pdf.stale", ["PDF-ul nu are încă corecturile tale.", "The PDF does not have your corrections yet.", "Le PDF n'a pas encore vos corrections.", "Il PDF non ha ancora le tue correzioni.", "El PDF aún no tiene tus correcciones.", "O PDF ainda não tem as suas correções.", "Das PDF enthält Ihre Korrekturen noch nicht.", "A PDF még nem tartalmazza a javításaidat."]),
    ("simple.pdf.limit", [
        "Dacă ștergi tot textul unei pagini, PDF-ul păstrează totuși textul citit inițial pe ea.",
        "If you delete all the text of a page, the PDF still keeps the text first read on it.",
        "Si vous supprimez tout le texte d'une page, le PDF garde quand même le texte lu au départ.",
        "Se cancelli tutto il testo di una pagina, il PDF conserva comunque il testo letto all'inizio.",
        "Si borras todo el texto de una página, el PDF conserva igualmente el texto leído al principio.",
        "Se apagar todo o texto de uma página, o PDF mantém mesmo assim o texto lido inicialmente.",
        "Wenn Sie den gesamten Text einer Seite löschen, behält das PDF trotzdem den zuerst gelesenen Text.",
        "Ha egy oldal teljes szövegét törlöd, a PDF mégis megtartja az eredetileg beolvasott szöveget."]),
    ("simple.pdf.update", ["Actualizează PDF-ul", "Update the PDF", "Mettre le PDF à jour", "Aggiorna il PDF", "Actualizar el PDF", "Atualizar o PDF", "PDF aktualisieren", "PDF frissítése"]),
    ("simple.pdf.updating", ["Se actualizează PDF-ul: {done} din {total}", "Updating the PDF: {done} of {total}", "Mise à jour du PDF : {done} sur {total}", "Aggiornamento del PDF: {done} di {total}", "Actualizando el PDF: {done} de {total}", "A atualizar o PDF: {done} de {total}", "PDF wird aktualisiert: {done} von {total}", "A PDF frissítése: {done} / {total}"]),
    ("simple.pdf.updated", ["PDF-ul a fost actualizat cu corecturile tale.", "The PDF was updated with your corrections.", "Le PDF a été mis à jour avec vos corrections.", "Il PDF è stato aggiornato con le tue correzioni.", "El PDF se actualizó con tus correcciones.", "O PDF foi atualizado com as suas correções.", "Das PDF wurde mit Ihren Korrekturen aktualisiert.", "A PDF frissült a javításaiddal."]),
    ("simple.pdf.failed", ["PDF-ul nu a putut fi actualizat: {msg}", "The PDF could not be updated: {msg}", "Le PDF n'a pas pu être mis à jour : {msg}", "Non è stato possibile aggiornare il PDF: {msg}", "No se pudo actualizar el PDF: {msg}", "Não foi possível atualizar o PDF: {msg}", "Das PDF konnte nicht aktualisiert werden: {msg}", "A PDF frissítése nem sikerült: {msg}"]),
];

#[cfg(test)]
mod tests {
    use super::*;

    /// The markers `{name}` of a text, sorted.
    fn markers(t: &str) -> Vec<String> {
        let mut v = Vec::new();
        let mut rest = t;
        while let Some(a) = rest.find('{') {
            let Some(b) = rest[a..].find('}') else { break };
            v.push(rest[a + 1..a + b].to_string());
            rest = &rest[a + b + 1..];
        }
        v.sort();
        v
    }

    #[test]
    fn every_key_is_unique_and_has_a_text_in_every_language() {
        let mut seen = std::collections::HashSet::new();
        for (k, v) in TABLE {
            assert!(seen.insert(*k), "{k} appears twice");
            for (i, t) in v.iter().enumerate() {
                assert!(!t.trim().is_empty(), "{k}: language {i} is empty");
            }
        }
    }

    #[test]
    fn every_language_has_the_same_markers_as_romanian() {
        for (k, v) in TABLE {
            let want = markers(v[0]);
            for (i, t) in v.iter().enumerate() {
                assert_eq!(markers(t), want, "{k}: language {i} has other markers");
            }
        }
    }

    /// Every `"simple.…"` text in the simple mode's sources is in the table, and every key of
    /// the table is used (a key nobody asks for is a text nobody translates again).
    #[test]
    fn the_table_and_the_sources_agree() {
        let sources = [
            include_str!("model.rs"),
            include_str!("ui.rs"),
            include_str!("result.rs"),
            include_str!("widgets.rs"),
            include_str!("review.rs"),
            include_str!("run.rs"),
            include_str!("autosave.rs"),
            include_str!("theme.rs"),
            include_str!("../app.rs"),
        ];
        let mut used = std::collections::BTreeSet::new();
        for src in sources {
            let mut rest = src;
            while let Some(a) = rest.find("\"simple.") {
                let tail = &rest[a + 1..];
                let end = tail.find('"').unwrap_or(tail.len());
                let key = &tail[..end];
                if key
                    .chars()
                    .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '.' || c == '_')
                {
                    used.insert(key.to_string());
                }
                rest = &rest[a + 1 + end..];
            }
        }
        let have: std::collections::BTreeSet<String> =
            TABLE.iter().map(|(k, _)| k.to_string()).collect();
        let missing: Vec<_> = used.difference(&have).collect();
        let unused: Vec<_> = have.difference(&used).collect();
        assert!(
            missing.is_empty(),
            "keys used but not in the table: {missing:?}"
        );
        assert!(
            unused.is_empty(),
            "keys in the table nobody uses: {unused:?}"
        );
    }

    #[test]
    fn an_unknown_key_comes_back_as_itself() {
        assert_eq!(s(Lang::De, "simple.nope.nothing"), "simple.nope.nothing");
        assert_eq!(s(Lang::Hu, "simple.go"), "Átalakítás");
        assert_eq!(s(Lang::Ro, "simple.go"), "Convertește");
    }
}
