use super::*;
use crate::Session;

fn text_of(name: &str, pages: &[(&str, &str)]) -> DocumentText {
    let pages = pages.iter().map(|(title, text)| PageRead { text: one_line(text), title: (*title).to_string() }).collect();
    DocumentText { name: name.into(), pages }
}

const TENDER: &str = "The contractor shall complete the parking building in Riyadh within 18 months. \
    Weather was pleasant on the day of the site visit last week. \
    The parking building has 1,200 spaces and the contractor shall maintain the parking building. \
    The closing date for submission is 12 January 2027. \
    Tea and coffee were served to everyone who came along. \
    The contract price of the parking building is SAR 45,000,000.";

const TENDER_AR: &str = "يلتزم المقاول بإنجاز مبنى المواقف في مدينة الرياض خلال ١٨ شهرا. \
    كان الجو لطيفا في يوم زيارة الموقع الأسبوع الماضي. \
    آخر موعد لتقديم العروض هو ١٥ يناير ٢٠٢٧ في مقر الشركة. \
    قيمة عقد مبنى المواقف هي ٤٥٬٠٠٠٬٠٠٠ ريال شاملة الضريبة.";

fn section<'a>(summary: &'a Summary, title: &str) -> &'a [Line] {
    summary.sections.iter().find(|s| s.title == title).map_or(&[][..], |s| s.lines.as_slice())
}

#[test]
fn the_most_used_words_pick_the_sentences_in_the_text_s_order() {
    let picked = pick(TENDER, 3);
    assert_eq!(picked.len(), 3);
    assert!(picked.iter().all(|s| s.contains("parking building")), "{picked:?}");
    assert!(TENDER.find(&picked[0]) < TENDER.find(&picked[1]) && TENDER.find(&picked[1]) < TENDER.find(&picked[2]), "{picked:?}");
    assert_eq!(pick(TENDER, 20).len(), 6, "a short text is kept whole");
    assert!(pick("Too short.", 5).is_empty());
}

#[test]
fn an_english_document_gives_an_english_summary() {
    let text = text_of("tender.pdf", &[("Parking building", TENDER), ("Parking building", "Short page"), ("", "")]);
    let options = Options { length: Length::Short, facts: true, headings: true, keywords: true, pages: true };
    let s = summarize(&text, options);
    assert!(!s.arabic);
    assert_eq!(section(&s, "Overview")[0], Line::Pair("File".into(), "tender.pdf".into()));
    assert_eq!(section(&s, "Overview")[1], Line::Pair("Pages".into(), "3".into()));
    assert_eq!(section(&s, "Summary").len(), 5);
    assert_eq!(section(&s, "Deadlines"), [Line::Bullet("The closing date for submission is 12 January 2027.".into())]);
    assert!(section(&s, "Key facts").contains(&Line::Pair("Amounts".into(), "SAR 45,000,000".into())), "{s:?}");
    assert_eq!(section(&s, "Main headings"), [Line::Pair("Page 1".into(), "Parking building".into())], "a running header is one heading");
    assert!(matches!(&section(&s, "Keywords")[0], Line::Text(words) if words.starts_with("parking") || words.starts_with("building")));
    assert_eq!(section(&s, "Page by page")[1], Line::Pair("Page 2".into(), "Short page".into()));
    assert_eq!(section(&s, "Page by page").len(), 2, "an empty page has no line");
    assert!(s.plain_text().starts_with("Overview\nFile: tender.pdf\nPages: 3\n"), "{}", s.plain_text());
    let short = summarize(&text, Options { facts: false, headings: false, ..Options::default() });
    assert_eq!(short.sections.iter().map(|s| s.title).collect::<Vec<_>>(), ["Overview", "Summary"], "only what was asked for");
}

#[test]
fn an_arabic_document_gives_an_arabic_summary() {
    let s = summarize(&text_of("منافسة.pdf", &[("مبنى المواقف", TENDER_AR)]), Options::default());
    assert!(s.arabic);
    assert_eq!(section(&s, "الملخص").len(), 4);
    assert_eq!(section(&s, "المواعيد النهائية").len(), 1);
    assert!(section(&s, "معلومات رئيسية").contains(&Line::Pair("المبالغ".into(), "45,000,000 ريال".into())), "{s:?}");
    assert_eq!(section(&s, "العناوين الرئيسية"), [Line::Pair("صفحة 1".into(), "مبنى المواقف".into())]);
}

#[test]
fn a_document_without_text_says_so() {
    let text = text_of("scan.pdf", &[("", ""), ("", "")]);
    assert!(text.is_empty());
    assert_eq!(text.pages_without_text(), 2);
    assert_eq!(section(&summarize(&text, Options::default()), "Summary"), [Line::Text("There is not enough text to summarize.".into())]);
}

/// A document made from text, summarized, written as a PDF and read back.
#[test]
fn the_summary_reads_a_pdf_and_becomes_one() {
    let mut session = Session::new();
    let bytes = session.create_from_text("Tender", &format!("{TENDER}\u{c}{TENDER}")).unwrap();
    let id = session.open("tender.pdf", None, bytes, None).unwrap();
    let mut read_pages = Vec::new();
    let text = read("tender.pdf", session.get(id).unwrap().export_source(), |n| {
        read_pages.push(n);
        true
    })
    .unwrap();
    assert_eq!(read_pages, [0, 1]);
    assert_eq!(text.pages.len(), 2);
    assert!(read("tender.pdf", session.get(id).unwrap().export_source(), |_| false).is_err(), "it can be cancelled");
    let options = Options { length: Length::Long, facts: true, headings: true, keywords: true, pages: true };
    let summary = summarize(&text, options);
    let pdf = session.create_summary(&summary).unwrap();
    let made = session.open("summary.pdf", None, pdf, None).unwrap();
    let source = session.get(made).unwrap().export_source();
    let back = read("summary.pdf", source, |_| true).unwrap();
    let all = back.pages.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" ");
    for words in ["Document summary", "tender.pdf", "Key facts", "SAR 45,000,000", "12 January 2027", "Page by page"] {
        assert!(all.contains(words), "{words:?} is on the paper: {all}");
    }
}

#[test]
fn an_arabic_summary_becomes_a_pdf() {
    if pdfwaraq_fonts::document_arabic_font().is_none() {
        return;
    }
    let mut session = Session::new();
    let summary = summarize(&text_of("منافسة 🙂.pdf", &[("مبنى المواقف", TENDER_AR)]), Options::default());
    let pdf = session.create_summary(&summary).unwrap();
    let made = session.open("summary.pdf", None, pdf, None).unwrap();
    let back = read("summary.pdf", session.get(made).unwrap().export_source(), |_| true).unwrap();
    let all = back.pages.iter().map(|p| p.text.as_str()).collect::<Vec<_>>().join(" ");
    for words in ["ملخص المستند", "المبالغ", "45,000,000"] {
        assert!(all.contains(words), "{words:?} is on the paper: {all}");
    }
}

#[test]
fn letters_no_font_draws_are_refused_not_replaced() {
    let session = Session::new();
    let summary = summarize(&text_of("ዜና.pdf", &[("", TENDER)]), Options::default());
    assert!(session.create_summary(&summary).is_err());
}

#[test]
fn an_ended_licence_makes_no_summary_file() {
    let mut session = Session::new();
    session.set_licence_ended(true);
    let summary = summarize(&text_of("tender.pdf", &[("", TENDER)]), Options::default());
    assert!(session.create_summary(&summary).is_err());
}
