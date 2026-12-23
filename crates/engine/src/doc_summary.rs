//! Document summary: the most important sentences of the document, with the dates, amounts and
//! deadlines found in it, its main headings, keywords and a line for each page. Every line is the
//! document's own text, picked by word frequency on this computer: nothing is sent anywhere.
//!
//! [`read`] takes the text a page at a time (slow, off the frame thread); [`summarize`] picks from
//! it (fast, again for each choice of options); [`Summary::sections`] is what the dialog, the copied
//! text and the PDF all show, in the document's own language.

mod facts;
pub(crate) mod paper;
#[cfg(test)]
mod tests;

use std::collections::{HashMap, HashSet};

use pdfwaraq_render::{PageRenderer, PageText, text::TextFilter};

use crate::export::ExportSource;
use crate::word_count::Counts;

/// Words read in a minute.
const READING_SPEED: usize = 220;
const MAX_HEADINGS: usize = 40;
const MAX_KEYWORDS: usize = 10;
const MAX_TITLE_CHARS: usize = 70;
/// The most characters of a page's own line.
const MAX_PAGE_LINE: usize = 300;
/// How far down a page its heading is looked for.
const HEADING_LINES: usize = 14;

const STOP_EN: &str = "the and for with that this are was were be by as at from not but have has had which their they them you your our can will would should could into than then there these those also such more most other some any all each been being over under about between during after before while shall must may";
const STOP_AR: &str = "في من على إلى عن مع هذا هذه ذلك التي الذي هو هي هم كما أن إن أو لا ما قد كان كانت تم يتم بعد قبل بين حتى كل أي وفي ومن وعلى والتي والذي";

/// How many sentences the summary has.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Length {
    Short,
    #[default]
    Medium,
    Long,
}

impl Length {
    pub const ALL: [Self; 3] = [Self::Short, Self::Medium, Self::Long];

    pub fn sentences(self) -> usize {
        match self {
            Self::Short => 5,
            Self::Medium => 10,
            Self::Long => 20,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Options {
    pub length: Length,
    /// Deadlines, dates, amounts, percentages, durations and contacts.
    pub facts: bool,
    pub headings: bool,
    pub keywords: bool,
    /// One line for each page.
    pub pages: bool,
}

impl Default for Options {
    fn default() -> Self {
        Self { length: Length::default(), facts: true, headings: true, keywords: false, pages: false }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct PageRead {
    text: String,
    /// The largest line near the top of the page.
    title: String,
}

/// A document's text, read once.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DocumentText {
    name: String,
    pages: Vec<PageRead>,
}

impl DocumentText {
    /// Whether no page has any text: a scan that needs OCR first.
    pub fn is_empty(&self) -> bool {
        self.pages.iter().all(|p| p.text.is_empty())
    }

    pub fn pages_without_text(&self) -> usize {
        self.pages.iter().filter(|p| p.text.is_empty()).count()
    }
}

/// Read the text of the document snapshot `source`, named `name`. `progress` gets the pages read and
/// can cancel between pages. A page that fails is an error, never a silent gap.
pub fn read(name: &str, source: ExportSource, progress: impl FnMut(usize) -> bool) -> Result<DocumentText, String> {
    crate::guard(|| read_inner(name, source, progress))?
}

fn read_inner(name: &str, source: ExportSource, mut progress: impl FnMut(usize) -> bool) -> Result<DocumentText, String> {
    let count = source.pages;
    let mut renderer = PageRenderer::new(source.bytes, source.config);
    let mut pages = Vec::new();
    for page in 0..count {
        if !progress(page) {
            return Err("the summary was cancelled".into());
        }
        let text = renderer.filtered_text(page, TextFilter::default()).map_err(|e| format!("page {}: {e}", page.saturating_add(1)))?;
        pages.push(PageRead { text: one_line(&text.plain_text()), title: page_title(&text) });
    }
    Ok(DocumentText { name: name.to_string(), pages })
}

/// `text` with every run of white space as one space.
fn one_line(text: &str) -> String {
    text.split_whitespace().collect::<Vec<_>>().join(" ")
}

/// At most `max` characters of `text`, cut at a word where there is one, with an ellipsis.
fn cut(text: &str, max: usize) -> String {
    let Some((end, _)) = text.char_indices().nth(max) else { return text.to_string() };
    let head = text.get(..end).unwrap_or(text);
    let head = head.rsplit_once(' ').map_or(head, |(before, _)| before);
    format!("{}…", head.trim_end())
}

/// The largest line among the first of the page; the first one of a size wins.
fn page_title(text: &PageText) -> String {
    let mut best: Option<(f32, String)> = None;
    let (mut start, mut seen) = (0, 0);
    while start < text.glyphs.len() && seen < HEADING_LINES {
        let line = text.line_of.get(start);
        let end = (start..text.glyphs.len()).find(|&i| text.line_of.get(i) != line).unwrap_or(text.glyphs.len());
        let words = one_line(&text.text_of(start..end));
        let height = text.glyphs.iter().take(end).skip(start).map(|g| (g.rect[3] - g.rect[1]).abs()).fold(0.0, f32::max);
        if words.chars().filter(|c| c.is_alphabetic()).count() >= 3 && best.as_ref().is_none_or(|(h, _)| height > h * 1.15) {
            best = Some((height, words));
        }
        seen += 1;
        start = end;
    }
    best.map(|(_, words)| cut(&words, MAX_TITLE_CHARS)).unwrap_or_default()
}

/// The distinct sentences of `text` with more than `min` and fewer than `max` characters.
fn sentences(text: &str, min: usize, max: usize) -> Vec<&str> {
    let mut ends = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((at, c)) = chars.next() {
        if matches!(c, '.' | '!' | '?' | '؟') && chars.peek().is_some_and(|(_, next)| next.is_whitespace()) {
            ends.push(at + c.len_utf8());
        }
    }
    ends.push(text.len());
    let mut seen = HashSet::new();
    let mut start = 0;
    ends.into_iter()
        .filter_map(|end| text.get(std::mem::replace(&mut start, end)..end))
        .map(str::trim)
        .filter(|s| (min + 1..max).contains(&s.chars().count()) && seen.insert(*s))
        .collect()
}

/// The words of `text` with at least `min` letters, lower case and without vowel marks, leaving out
/// the ones every text has.
fn words(text: &str, min: usize) -> Vec<String> {
    let plain: String = text.chars().filter(|c| !matches!(c, '\u{64B}'..='\u{652}' | '\u{640}' | '\u{670}')).collect();
    plain
        .split(|c: char| !c.is_alphabetic())
        .filter(|w| w.chars().count() >= min)
        .map(str::to_lowercase)
        .filter(|w| !STOP_EN.split(' ').chain(STOP_AR.split(' ')).any(|stop| stop == w))
        .collect()
}

/// The `n` sentences whose words the text uses most, in the text's order.
fn pick(text: &str, n: usize) -> Vec<String> {
    let all = sentences(text, 30, 400);
    if all.len() <= n {
        return all.into_iter().map(str::to_string).collect();
    }
    let split: Vec<Vec<String>> = all.iter().map(|s| words(s, 3)).collect();
    let mut uses: HashMap<&str, usize> = HashMap::new();
    for word in split.iter().flatten() {
        *uses.entry(word).or_default() += 1;
    }
    let mut scored: Vec<(usize, f64)> = split
        .iter()
        .enumerate()
        .map(|(i, words)| {
            let sum: usize = words.iter().filter_map(|w| uses.get(w.as_str())).sum();
            (i, sum as f64 / (words.len().max(1) as f64).sqrt())
        })
        .collect();
    scored.sort_by(|a, b| b.1.total_cmp(&a.1));
    scored.truncate(n);
    scored.sort_by_key(|(i, _)| *i);
    scored.into_iter().filter_map(|(i, _)| all.get(i).map(|s| (*s).to_string())).collect()
}

/// `items` without repeats, the most frequent first and at most `n`; equals keep their order.
fn most_frequent(items: impl IntoIterator<Item = String>, n: usize) -> Vec<String> {
    let mut at: HashMap<String, usize> = HashMap::new();
    let mut counted: Vec<(String, usize)> = Vec::new();
    for item in items {
        match at.get(&item).and_then(|i| counted.get_mut(*i)) {
            Some((_, uses)) => *uses += 1,
            None => {
                at.insert(item.clone(), counted.len());
                counted.push((item, 1));
            }
        }
    }
    counted.sort_by_key(|(_, uses)| std::cmp::Reverse(*uses));
    counted.into_iter().take(n).map(|(item, _)| item).collect()
}

/// `n` with a comma between thousands.
fn grouped(n: usize) -> String {
    let digits = n.to_string();
    let mut out = String::new();
    for (i, digit) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            out.push(',');
        }
        out.push(digit);
    }
    out
}

/// The summary's own words, in the document's language.
struct Labels {
    document: &'static str,
    overview: &'static str,
    file: &'static str,
    pages: &'static str,
    words: &'static str,
    minutes: &'static str,
    summary: &'static str,
    too_short: &'static str,
    deadlines: &'static str,
    facts: &'static str,
    dates: &'static str,
    amounts: &'static str,
    percentages: &'static str,
    durations: &'static str,
    contacts: &'static str,
    headings: &'static str,
    keywords: &'static str,
    page_by_page: &'static str,
    page: &'static str,
}

const EN: Labels = Labels {
    document: "Document summary",
    overview: "Overview",
    file: "File",
    pages: "Pages",
    words: "Words",
    minutes: "Reading time (minutes)",
    summary: "Summary",
    too_short: "There is not enough text to summarize.",
    deadlines: "Deadlines",
    facts: "Key facts",
    dates: "Dates",
    amounts: "Amounts",
    percentages: "Percentages",
    durations: "Durations",
    contacts: "Contacts",
    headings: "Main headings",
    keywords: "Keywords",
    page_by_page: "Page by page",
    page: "Page",
};

const AR: Labels = Labels {
    document: "ملخص المستند",
    overview: "نظرة عامة",
    file: "الملف",
    pages: "الصفحات",
    words: "الكلمات",
    minutes: "وقت القراءة (بالدقائق)",
    summary: "الملخص",
    too_short: "لا يوجد نص كافٍ للتلخيص.",
    deadlines: "المواعيد النهائية",
    facts: "معلومات رئيسية",
    dates: "التواريخ",
    amounts: "المبالغ",
    percentages: "النسب",
    durations: "المدد",
    contacts: "جهات الاتصال",
    headings: "العناوين الرئيسية",
    keywords: "الكلمات المفتاحية",
    page_by_page: "صفحة بصفحة",
    page: "صفحة",
};

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Line {
    /// A line of its own.
    Text(String),
    /// One of a list.
    Bullet(String),
    /// A named value.
    Pair(String, String),
}

impl std::fmt::Display for Line {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text(text) => write!(f, "{text}"),
            Self::Bullet(text) => write!(f, "• {text}"),
            Self::Pair(name, value) => write!(f, "{name}: {value}"),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Section {
    pub title: &'static str,
    pub lines: Vec<Line>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Summary {
    /// The document's file name.
    pub name: String,
    /// The document is mostly Arabic: the summary is worded in Arabic and runs right to left.
    pub arabic: bool,
    /// Never empty; the first is the overview.
    pub sections: Vec<Section>,
}

impl Summary {
    fn labels(&self) -> &'static Labels {
        if self.arabic { &AR } else { &EN }
    }

    /// The summary as plain text, as Copy and Save as text give it.
    pub fn plain_text(&self) -> String {
        let section = |s: &Section| {
            let lines: String = s.lines.iter().map(|line| format!("\n{line}")).collect();
            format!("{}{lines}", s.title)
        };
        self.sections.iter().map(section).collect::<Vec<_>>().join("\n\n")
    }
}

/// Pick the summary of `text`.
pub fn summarize(text: &DocumentText, options: Options) -> Summary {
    let whole = text.pages.iter().map(|p| p.text.as_str()).filter(|t| !t.is_empty()).collect::<Vec<_>>().join(" ");
    let arabic = whole.chars().filter(|c| matches!(c, '\u{600}'..='\u{6FF}')).count() > whole.chars().filter(char::is_ascii_alphabetic).count();
    let l = if arabic { &AR } else { &EN };
    let count = Counts::of(&whole).words;
    let minutes = ((count + READING_SPEED / 2) / READING_SPEED).max(1);
    let pair = |name: &str, value: String| Line::Pair(name.to_string(), value);
    let mut sections = vec![Section {
        title: l.overview,
        lines: vec![
            pair(l.file, text.name.clone()),
            pair(l.pages, grouped(text.pages.len())),
            pair(l.words, grouped(count)),
            pair(l.minutes, grouped(minutes)),
        ],
    }];
    let picked = pick(&whole, options.length.sentences());
    let lines = if picked.is_empty() { vec![Line::Text(l.too_short.to_string())] } else { picked.into_iter().map(Line::Bullet).collect() };
    sections.push(Section { title: l.summary, lines });
    let mut add = |title: &'static str, lines: Vec<Line>| {
        if !lines.is_empty() {
            sections.push(Section { title, lines });
        }
    };
    if options.facts {
        let facts = facts::find(&whole);
        add(l.deadlines, facts.deadlines.into_iter().map(Line::Bullet).collect());
        let named = [
            (l.dates, facts.dates),
            (l.amounts, facts.amounts),
            (l.percentages, facts.percentages),
            (l.durations, facts.durations),
            (l.contacts, facts.contacts),
        ];
        add(l.facts, named.into_iter().filter(|(_, found)| !found.is_empty()).map(|(name, found)| pair(name, found.join(" · "))).collect());
    }
    let page_name = |page: usize| format!("{} {}", l.page, page.saturating_add(1));
    if options.headings {
        let mut seen = HashSet::new();
        let titles = text.pages.iter().enumerate().filter(|(_, p)| !p.title.is_empty() && seen.insert(p.title.as_str()));
        add(l.headings, titles.take(MAX_HEADINGS).map(|(i, p)| pair(&page_name(i), p.title.clone())).collect());
    }
    if options.keywords {
        let words = most_frequent(words(&whole, 4), MAX_KEYWORDS);
        add(l.keywords, if words.is_empty() { Vec::new() } else { vec![Line::Text(words.join(" · "))] });
    }
    if options.pages {
        let first = |p: &PageRead| pick(&p.text, 1).pop().unwrap_or_else(|| cut(&p.text, 140));
        let lines = text.pages.iter().enumerate().filter(|(_, p)| !p.text.is_empty());
        add(l.page_by_page, lines.map(|(i, p)| pair(&page_name(i), cut(&first(p), MAX_PAGE_LINE))).collect());
    }
    Summary { name: text.name.clone(), arabic, sections }
}
