//! OpenDocument text (`.odt`, ISO/IEC 26300, ODF 1.3) from the recognised blocks: headings,
//! paragraphs, tables, columns read one after the other, a page break where each scanned page
//! began. Written from the public standard; opens in LibreOffice, OnlyOffice, Word and Google
//! Docs. `lang` (BCP 47, "ro") becomes the language of the text, so the spelling checker of the
//! office program uses the right dictionary. Pictures cut for the Word export are not embedded.
use crate::docx::Block;
use crate::epub::esc;
use crate::zipmini;

const NS: &str = "xmlns:office=\"urn:oasis:names:tc:opendocument:xmlns:office:1.0\" \
xmlns:style=\"urn:oasis:names:tc:opendocument:xmlns:style:1.0\" \
xmlns:text=\"urn:oasis:names:tc:opendocument:xmlns:text:1.0\" \
xmlns:table=\"urn:oasis:names:tc:opendocument:xmlns:table:1.0\" \
xmlns:fo=\"urn:oasis:names:tc:opendocument:xmlns:xsl-fo-compatible:1.0\" \
xmlns:dc=\"http://purl.org/dc/elements/1.1/\" \
xmlns:meta=\"urn:oasis:names:tc:opendocument:xmlns:meta:1.0\"";

/// Text of one cell or paragraph on a single line (line breaks of the scan are not kept).
fn one_line(s: &str) -> String {
    esc(&s.split_whitespace().collect::<Vec<_>>().join(" "))
}

/// The country the office program pairs with the language for its dictionary.
fn country(lang: &str) -> Option<&'static str> {
    Some(match lang {
        "ro" => "RO",
        "en" => "GB",
        "fr" => "FR",
        "de" => "DE",
        "it" => "IT",
        "es" => "ES",
        "pt" => "PT",
        "hu" => "HU",
        _ => return None,
    })
}

/// `first` = the first block of a page after the first one: it carries the page break.
fn blocks_odt(blocks: &[Block], out: &mut String, first: &mut bool, tables: &mut usize) {
    for b in blocks {
        let brk = std::mem::take(first);
        match b {
            Block::Para(t) => {
                let t = one_line(t);
                if t.is_empty() {
                    *first = brk;
                    continue;
                }
                let style = if brk { "PageStart" } else { "Standard" };
                out.push_str(&format!(
                    "<text:p text:style-name=\"{style}\">{t}</text:p>\n"
                ));
            }
            Block::Head(t) => {
                let t = one_line(t);
                if t.is_empty() {
                    *first = brk;
                    continue;
                }
                let style = if brk { "HeadingStart" } else { "Heading_20_2" };
                out.push_str(&format!(
                    "<text:h text:style-name=\"{style}\" text:outline-level=\"2\">{t}</text:h>\n"
                ));
            }
            Block::Table(rows) => {
                let w = rows.iter().map(|r| r.len()).max().unwrap_or(0);
                if w == 0 {
                    *first = brk;
                    continue;
                }
                if brk {
                    // a table cannot carry the page break of this simple layout: an empty
                    // paragraph that starts the page does
                    out.push_str("<text:p text:style-name=\"PageStart\"/>\n");
                }
                *tables += 1;
                out.push_str(&format!(
                    "<table:table table:name=\"Tabel{n}\" table:style-name=\"Tabel\">\
                     <table:table-column table:number-columns-repeated=\"{w}\"/>\n",
                    n = *tables
                ));
                for r in rows {
                    out.push_str("<table:table-row>");
                    for c in 0..w {
                        let t = r.get(c).map(|s| one_line(s)).unwrap_or_default();
                        out.push_str(&format!(
                            "<table:table-cell table:style-name=\"Celula\" office:value-type=\"string\">\
                             <text:p text:style-name=\"Table_20_Contents\">{t}</text:p></table:table-cell>"
                        ));
                    }
                    out.push_str("</table:table-row>\n");
                }
                out.push_str("</table:table>\n");
            }
            Block::Columns(cols) => {
                *first = brk;
                for c in cols {
                    blocks_odt(c, out, first, tables);
                }
            }
            // pictures cut for the Word export are not embedded here
            Block::Image(_) => *first = brk,
        }
    }
}

/// `pages[i]` holds the blocks of scanned page *i*. `lang` is a BCP 47 tag; `title` names the
/// document.
pub fn from_blocks(pages: &[Vec<Block>], title: &str, lang: &str) -> Vec<u8> {
    let mut body = String::new();
    let mut tables = 0usize;
    for (i, p) in pages.iter().enumerate() {
        let mut first = i > 0 && !body.is_empty();
        blocks_odt(p, &mut body, &mut first, &mut tables);
    }
    if body.is_empty() {
        body.push_str("<text:p text:style-name=\"Standard\"/>\n");
    }
    let content = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <office:document-content {NS} office:version=\"1.3\">\
         <office:automatic-styles>\
         <style:style style:name=\"Tabel\" style:family=\"table\">\
         <style:table-properties style:width=\"17cm\" table:align=\"margins\"/></style:style>\
         <style:style style:name=\"Celula\" style:family=\"table-cell\">\
         <style:table-cell-properties fo:padding=\"0.1cm\" fo:border=\"0.5pt solid #767676\"/></style:style>\
         </office:automatic-styles>\
         <office:body><office:text>\n{body}</office:text></office:body></office:document-content>\n"
    );
    let country_attr = country(lang)
        .map(|c| format!(" fo:country=\"{c}\""))
        .unwrap_or_default();
    let lang_attr = if lang.is_empty() {
        String::new()
    } else {
        format!(" fo:language=\"{}\"{country_attr}", esc(lang))
    };
    let styles = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <office:document-styles {NS} office:version=\"1.3\">\
         <office:styles>\
         <style:default-style style:family=\"paragraph\">\
         <style:paragraph-properties fo:orphans=\"2\" fo:widows=\"2\"/>\
         <style:text-properties fo:font-size=\"12pt\"{lang_attr}/></style:default-style>\
         <style:style style:name=\"Standard\" style:family=\"paragraph\" style:class=\"text\">\
         <style:paragraph-properties fo:margin-top=\"0cm\" fo:margin-bottom=\"0.25cm\" fo:line-height=\"115%\"/></style:style>\
         <style:style style:name=\"Heading_20_2\" style:display-name=\"Heading 2\" style:family=\"paragraph\" \
         style:parent-style-name=\"Standard\" style:next-style-name=\"Standard\" style:default-outline-level=\"2\" style:class=\"text\">\
         <style:paragraph-properties fo:margin-top=\"0.4cm\" fo:margin-bottom=\"0.25cm\" fo:keep-with-next=\"always\"/>\
         <style:text-properties fo:font-size=\"16pt\" fo:font-weight=\"bold\"/></style:style>\
         <style:style style:name=\"Table_20_Contents\" style:display-name=\"Table Contents\" style:family=\"paragraph\" \
         style:parent-style-name=\"Standard\" style:class=\"extra\">\
         <style:paragraph-properties fo:margin-bottom=\"0cm\"/></style:style>\
         <style:style style:name=\"PageStart\" style:family=\"paragraph\" style:parent-style-name=\"Standard\">\
         <style:paragraph-properties fo:break-before=\"page\"/></style:style>\
         <style:style style:name=\"HeadingStart\" style:family=\"paragraph\" style:parent-style-name=\"Heading_20_2\" \
         style:default-outline-level=\"2\"><style:paragraph-properties fo:break-before=\"page\"/></style:style>\
         </office:styles>\
         <office:automatic-styles>\
         <style:page-layout style:name=\"pm1\"><style:page-layout-properties fo:page-width=\"21cm\" fo:page-height=\"29.7cm\" \
         fo:margin-top=\"2cm\" fo:margin-bottom=\"2cm\" fo:margin-left=\"2cm\" fo:margin-right=\"2cm\"/></style:page-layout>\
         </office:automatic-styles>\
         <office:master-styles><style:master-page style:name=\"Standard\" style:page-layout-name=\"pm1\"/></office:master-styles>\
         </office:document-styles>\n"
    );
    let meta = format!(
        "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
         <office:document-meta {NS} office:version=\"1.3\"><office:meta>\
         <meta:generator>LegatorOCR</meta:generator><dc:title>{t}</dc:title><dc:language>{l}</dc:language>\
         </office:meta></office:document-meta>\n",
        t = esc(title),
        l = esc(lang)
    );
    let manifest = "<?xml version=\"1.0\" encoding=\"UTF-8\"?>\n\
        <manifest:manifest xmlns:manifest=\"urn:oasis:names:tc:opendocument:xmlns:manifest:1.0\" manifest:version=\"1.3\">\
        <manifest:file-entry manifest:full-path=\"/\" manifest:version=\"1.3\" manifest:media-type=\"application/vnd.oasis.opendocument.text\"/>\
        <manifest:file-entry manifest:full-path=\"content.xml\" manifest:media-type=\"text/xml\"/>\
        <manifest:file-entry manifest:full-path=\"styles.xml\" manifest:media-type=\"text/xml\"/>\
        <manifest:file-entry manifest:full-path=\"meta.xml\" manifest:media-type=\"text/xml\"/>\
        </manifest:manifest>\n";
    zipmini::write(&[
        // the first entry, not compressed: how a program tells the file type without opening it
        ("mimetype", b"application/vnd.oasis.opendocument.text"),
        ("META-INF/manifest.xml", manifest.as_bytes()),
        ("content.xml", content.as_bytes()),
        ("styles.xml", styles.as_bytes()),
        ("meta.xml", meta.as_bytes()),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(zip: &[u8], name: &str) -> String {
        let list = zipmini::list(zip).expect("a zip");
        let e = list.iter().find(|e| e.name == name).expect(name);
        String::from_utf8(zipmini::read(zip, e).expect("readable")).unwrap()
    }

    fn doc() -> Vec<Vec<Block>> {
        vec![
            vec![
                Block::Head("Titlu <1>".into()),
                Block::Para("un rând\ncontinuat & gata".into()),
                Block::Table(vec![vec!["a".into(), "b".into()], vec!["1".into()]]),
            ],
            vec![Block::Para("pagina doi".into())],
        ]
    }

    #[test]
    fn mimetype_comes_first_and_is_stored() {
        let z = from_blocks(&doc(), "Test", "ro");
        let list = zipmini::list(&z).unwrap();
        assert_eq!(list[0].name, "mimetype");
        // stored: the type text is readable in the raw bytes right after the first header
        assert!(z
            .windows(39)
            .any(|w| w == b"application/vnd.oasis.opendocument.text"));
    }

    #[test]
    fn every_part_is_well_formed_xml() {
        let z = from_blocks(&doc(), "Test & \"co\"", "ro");
        for part in [
            "content.xml",
            "styles.xml",
            "meta.xml",
            "META-INF/manifest.xml",
        ] {
            let x = entry(&z, part);
            crate::xmlmini::parse(&x).unwrap_or_else(|e| panic!("{part}: {e:?}"));
        }
    }

    #[test]
    fn text_structure_and_language_survive() {
        let z = from_blocks(&doc(), "Test", "ro");
        let c = entry(&z, "content.xml");
        assert!(c.contains("<text:h text:style-name=\"Heading_20_2\" text:outline-level=\"2\">Titlu &lt;1&gt;</text:h>"));
        assert!(c.contains(">un rând continuat &amp; gata</text:p>"));
        // ragged row padded to the widest one
        assert!(c.contains("table:number-columns-repeated=\"2\""));
        assert_eq!(c.matches("<table:table-cell").count(), 4);
        // the second page begins with a page break
        assert!(c.contains("<text:p text:style-name=\"PageStart\">pagina doi</text:p>"));
        let s = entry(&z, "styles.xml");
        assert!(s.contains("fo:language=\"ro\" fo:country=\"RO\""));
        assert!(entry(&z, "meta.xml").contains("<dc:language>ro</dc:language>"));
    }

    #[test]
    fn an_empty_document_is_still_a_valid_file() {
        let z = from_blocks(&[vec![], vec![]], "", "");
        let c = entry(&z, "content.xml");
        crate::xmlmini::parse(&c).unwrap();
        assert!(c.contains("<text:p text:style-name=\"Standard\"/>"));
    }

    #[test]
    fn hostile_text_cannot_break_the_xml() {
        let z = from_blocks(
            &[vec![Block::Para("a\u{0}b\u{c}c <script>&\"'".into())]],
            "t\u{1}",
            "ro",
        );
        crate::xmlmini::parse(&entry(&z, "content.xml")).unwrap();
        crate::xmlmini::parse(&entry(&z, "meta.xml")).unwrap();
    }
}
