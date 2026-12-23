//! The summary as a PDF: A4 pages with a coloured header, the sections as lists and tables, and page
//! numbers. An Arabic summary is laid out right to left.

use pdfwaraq_cos::{Dict, Document, Object, PdfString, Stream};
use pdfwaraq_edit::added::{AddedText, Align, Content, add_content, first_undrawable, text_rect};

use super::{Labels, Line, Summary};
use crate::EditError;

const PAGE: [f64; 2] = [595.28, 841.89];
const MARGIN: f64 = 48.0;
const HEADER: f64 = 44.0;
/// Where the text of a page starts and ends, from its top.
const TOP: f64 = HEADER + 26.0;
const BOTTOM: f64 = PAGE[1] - 56.0;
/// The width of a table's name column.
const NAMES: f64 = 118.0;
const INDENT: f64 = 14.0;
const MAX_NAME: usize = 90;

const NAVY: [f64; 3] = [0.0, 0.157, 0.22];
const INK: [f64; 3] = [0.106, 0.165, 0.2];
const MUTED: [f64; 3] = [0.373, 0.42, 0.451];
const RULE: [f64; 3] = [0.835, 0.855, 0.867];
const SOFT: [f64; 3] = [0.933, 0.945, 0.953];
const WHITE: [f64; 3] = [1.0; 3];

const MONTHS: [&str; 12] =
    ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_AR: [&str; 12] = ["يناير", "فبراير", "مارس", "أبريل", "مايو", "يونيو", "يوليو", "أغسطس", "سبتمبر", "أكتوبر", "نوفمبر", "ديسمبر"];

#[derive(Clone, Copy)]
struct Style {
    size: f64,
    bold: bool,
    color: [f64; 3],
}

const fn style(size: f64, bold: bool, color: [f64; 3]) -> Style {
    Style { size, bold, color }
}

const BODY: Style = style(10.5, false, INK);
const NAME: Style = style(9.5, true, NAVY);

/// One page's rectangles (painted first) and texts.
#[derive(Default)]
struct Sheet {
    fills: Vec<u8>,
    texts: Vec<AddedText>,
}

struct Paper {
    sheets: Vec<Sheet>,
    /// The next free line, from the top of the last page.
    y: f64,
    rtl: bool,
    name: String,
}

/// What can be drawn of `text`: a symbol no face has is left out, a letter none has is an error.
fn drawable(text: &str) -> Result<String, EditError> {
    let mut item = AddedText { text: text.to_string(), ..AddedText::default() };
    while let Some(c) = first_undrawable(&item) {
        if c.is_alphanumeric() {
            return Err(EditError::Invalid(format!("the summary can't be written as a PDF: no font here draws \"{c}\"")));
        }
        item.text.retain(|other| other != c);
    }
    Ok(item.text)
}

impl Paper {
    fn new(name: String, rtl: bool) -> Self {
        let mut paper = Paper { sheets: Vec::new(), y: TOP, rtl, name };
        paper.new_page();
        paper
    }

    fn new_page(&mut self) {
        self.sheets.push(Sheet::default());
        self.y = TOP;
        self.fill(0.0, 0.0, PAGE[0], HEADER, NAVY);
        let (product, name) = (if self.rtl { "وثائق ورق" } else { "PDFWaraq" }, self.name.clone());
        let half = PAGE[0] / 2.0;
        self.text(product, MARGIN, 15.0, half - MARGIN - 60.0, style(11.0, true, WHITE), false);
        self.text(&name, half - 60.0, 16.0, half + 60.0 - MARGIN, style(9.0, false, WHITE), true);
    }

    /// `x` of a box `width` wide that starts `x` from the reading side.
    fn side(&self, x: f64, width: f64) -> f64 {
        if self.rtl { PAGE[0] - x - width } else { x }
    }

    /// Paint a box `x` from the reading side and `top` from the top of the page.
    fn fill(&mut self, x: f64, top: f64, width: f64, height: f64, [r, g, b]: [f64; 3]) {
        let left = self.side(x, width);
        let ops = format!("{r:.3} {g:.3} {b:.3} rg {left:.2} {:.2} {width:.2} {height:.2} re f\n", PAGE[1] - top - height);
        if let Some(sheet) = self.sheets.last_mut() {
            sheet.fills.extend(ops.bytes());
        }
    }

    fn item(&self, text: &str, x: f64, top: f64, width: f64, style: Style, far: bool) -> AddedText {
        let left = self.side(x, width);
        let mut item = AddedText {
            rect: [left, PAGE[1] - top - style.size, left + width, PAGE[1] - top],
            text: text.to_string(),
            bold: style.bold,
            size: style.size,
            color: style.color,
            align: if self.rtl == far { Align::Left } else { Align::Right },
            ..AddedText::default()
        };
        item.rect = text_rect(&item);
        item
    }

    /// The height `text` takes in `width`.
    fn height(&self, text: &str, width: f64, style: Style) -> f64 {
        let [_, bottom, _, top] = self.item(text, 0.0, 0.0, width, style, false).rect;
        top - bottom
    }

    /// Write `text` in a box `x` from the reading side, along that side or, with `far`, the other.
    fn text(&mut self, text: &str, x: f64, top: f64, width: f64, style: Style, far: bool) {
        let item = self.item(text, x, top, width, style, far);
        if let Some(sheet) = self.sheets.last_mut() {
            sheet.texts.push(item);
        }
    }

    /// Start a page unless `height` more fits on this one.
    fn need(&mut self, height: f64) {
        if self.y + height > BOTTOM {
            self.new_page();
        }
    }

    /// A paragraph over the page's width, and `after` below it.
    fn paragraph(&mut self, text: &str, style: Style, after: f64) {
        let width = PAGE[0] - 2.0 * MARGIN;
        let height = self.height(text, width, style);
        self.need(height);
        self.text(text, MARGIN, self.y, width, style, false);
        self.y += height + after;
    }

    fn bullet(&mut self, text: &str) {
        let width = PAGE[0] - 2.0 * MARGIN - INDENT;
        let height = self.height(text, width, BODY);
        self.need(height);
        self.fill(MARGIN + 2.0, self.y + 6.0, 3.5, 3.5, NAVY);
        self.text(text, MARGIN + INDENT, self.y, width, BODY, false);
        self.y += height + 6.0;
    }

    /// A table row: `name` on a tint, then `value`, with a rule under both.
    fn pair(&mut self, name: &str, value: &str) {
        let width = PAGE[0] - 2.0 * MARGIN;
        let values = width - NAMES - 16.0;
        let height = self.height(name, NAMES - 16.0, NAME).max(self.height(value, values, BODY)) + 11.0;
        self.need(height);
        self.fill(MARGIN, self.y, NAMES, height, SOFT);
        self.fill(MARGIN, self.y + height - 0.6, width, 0.6, RULE);
        self.text(name, MARGIN + 8.0, self.y + 6.0, NAMES - 16.0, NAME, false);
        self.text(value, MARGIN + NAMES + 8.0, self.y + 5.0, values, BODY, false);
        self.y += height;
    }

    fn section(&mut self, title: &str, lines: &[Line]) -> Result<(), EditError> {
        // The title stays with its first line.
        self.need(70.0);
        self.y += 14.0;
        self.paragraph(title, style(13.0, true, NAVY), 4.0);
        self.fill(MARGIN, self.y, PAGE[0] - 2.0 * MARGIN, 0.8, RULE);
        self.y += 9.0;
        for line in lines {
            match line {
                Line::Text(text) => self.paragraph(&drawable(text)?, BODY, 4.0),
                Line::Bullet(text) => self.bullet(&drawable(text)?),
                Line::Pair(name, value) => self.pair(&drawable(name)?, &drawable(value)?),
            }
        }
        Ok(())
    }

    fn footers(&mut self) {
        let count = self.sheets.len();
        let style = style(8.5, false, MUTED);
        for page in 0..count {
            let mut item = self.item(&format!("{} / {count}", page.saturating_add(1)), MARGIN, PAGE[1] - 38.0, PAGE[0] - 2.0 * MARGIN, style, false);
            item.align = Align::Center;
            if let Some(sheet) = self.sheets.get_mut(page) {
                sheet.texts.push(item);
            }
        }
    }
}

/// `summary` on paper, dated `today` (year, month, day).
pub(crate) fn document(summary: &Summary, today: (i64, u32, u32)) -> Result<Document, EditError> {
    let l: &Labels = summary.labels();
    let name = drawable(&super::cut(&summary.name, MAX_NAME))?;
    let mut paper = Paper::new(name.clone(), summary.arabic);
    paper.paragraph(l.document, style(20.0, true, NAVY), 6.0);
    let (year, month, day) = today;
    let months = if summary.arabic { MONTHS_AR } else { MONTHS };
    let month = usize::try_from(month).ok().and_then(|m| months.get(m.checked_sub(1)?)).copied().unwrap_or_default();
    paper.paragraph(&format!("{day} {month} {year}"), style(9.5, false, MUTED), 0.0);
    for section in &summary.sections {
        paper.section(section.title, &section.lines)?;
    }
    paper.footers();
    write(paper, &format!("{} - {name}", l.document), if summary.arabic { "ar" } else { "en" })
}

fn write(paper: Paper, title: &str, language: &str) -> Result<Document, EditError> {
    let mut doc = pdfwaraq_create::blank(PAGE[0], PAGE[1], paper.sheets.len())?;
    let pages: Vec<_> = pdfwaraq_model::pages(&doc).into_iter().map(|p| p.obj).collect();
    for (index, (page, sheet)) in pages.into_iter().zip(paper.sheets).enumerate() {
        let mut ops = b"q\n".to_vec();
        ops.extend(sheet.fills);
        ops.extend_from_slice(b"Q\n");
        let fills = doc.add(Object::Stream(Stream::flate(Dict::new(), &ops)));
        doc.update_dict(page, |d| d.set(b"Contents".to_vec(), Object::Ref(fills))).map_err(|e| EditError::Invalid(e.to_string()))?;
        for text in sheet.texts {
            add_content(&mut doc, index, &Content::Text(text))?;
        }
    }
    if let Some(root) = doc.root() {
        doc.update_dict(root, |d| d.set(b"Lang".to_vec(), PdfString::text(language))).map_err(|e| EditError::Invalid(e.to_string()))?;
    }
    let mut info = Dict::new();
    info.set(b"Title".to_vec(), PdfString::text(title));
    info.set(b"Producer".to_vec(), PdfString::text("PDFWaraq"));
    let info = doc.add(info);
    doc.trailer_mut().set(b"Info".to_vec(), Object::Ref(info));
    Ok(doc)
}
