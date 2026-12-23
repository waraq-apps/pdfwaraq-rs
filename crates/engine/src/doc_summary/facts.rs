//! The dates, amounts, percentages, durations, contacts and deadlines a text names.

use std::sync::LazyLock;

use regex::Regex;

use super::{most_frequent, sentences};

const MAX_DEADLINES: usize = 5;

#[derive(Debug, Default, PartialEq, Eq)]
pub(super) struct Facts {
    pub dates: Vec<String>,
    pub amounts: Vec<String>,
    pub percentages: Vec<String>,
    pub durations: Vec<String>,
    pub contacts: Vec<String>,
    /// Whole sentences.
    pub deadlines: Vec<String>,
}

const MONTH: &str = r"(?:Jan|Feb|Mar|Apr|May|Jun|Jul|Aug|Sep|Oct|Nov|Dec)[a-z]*\.?";
const MONTH_AR: &str = "(?:يناير|فبراير|مارس|أبريل|إبريل|ابريل|مايو|يونيو|يونيه|يوليو|يوليه|أغسطس|اغسطس|سبتمبر|أكتوبر|اكتوبر|نوفمبر|ديسمبر)";
const NUMBER: &str = r"[0-9][0-9,]*(?:\.[0-9]+)?";
const SCALE: &str = "(?:million|billion|مليون|مليار)";

/// Patterns over text whose digits are 0 to 9 ([`western`]). A list's earlier pattern wins where two
/// match the same text.
#[derive(Default)]
struct Patterns {
    dates: Vec<Regex>,
    amounts: Vec<Regex>,
    percentages: Vec<Regex>,
    durations: Vec<Regex>,
    contacts: Vec<Regex>,
    deadline: Option<Regex>,
}

static PATTERNS: LazyLock<Patterns> = LazyLock::new(|| patterns().unwrap_or_default());

fn patterns() -> Result<Patterns, regex::Error> {
    let all = |list: &[String]| list.iter().map(|p| Regex::new(p)).collect::<Result<Vec<_>, _>>();
    Ok(Patterns {
        dates: all(&[
            r"\b[0-9]{4}[/-][0-9]{1,2}[/-][0-9]{1,2}\b".into(),
            r"\b[0-9]{1,2}(?:[/-][0-9]{1,2}[/-](?:[0-9]{4}|[0-9]{2})|\.[0-9]{1,2}\.[0-9]{4})\b".into(),
            format!(r"(?i)\b[0-9]{{1,2}}(?:st|nd|rd|th)?\s{MONTH},?\s[0-9]{{4}}\b"),
            format!(r"(?i)\b{MONTH}\s[0-9]{{1,2}},?\s[0-9]{{4}}\b"),
            format!(r"\b[0-9]{{1,2}}\s{MONTH_AR}\s[0-9]{{4}}\b"),
            r"\b1[34][0-9]{2}\s?هـ".into(),
        ])?,
        amounts: all(&[
            format!(r"(?i)(?:\b(?:SAR|SR|USD|AED|EUR)\b|\$|ريال|ر\.س)\s?{NUMBER}(?:\s?{SCALE}\b)?"),
            format!(r"(?i)\b{NUMBER}(?:\s?{SCALE})?\s?(?:(?:SAR|SR|USD|AED|EUR)\b|ريالا?ً?|ر\.س)"),
        ])?,
        percentages: all(&[r"\b[0-9]+(?:\.[0-9]+)?\s?%".into()])?,
        durations: all(&[
            r"(?i)\b[0-9]+\s?(?:(?:calendar|working|business)\s)?(?:days?|weeks?|months?|years?)\b".into(),
            r"\b[0-9]+\s?(?:يوما?ً?|أيام|أسبوعا?ً?|أسابيع|شهرا?ً?|أشهر|شهور|سنوات|سنة|عاما?ً?|أعوام)\b".into(),
        ])?,
        contacts: all(&[
            r"\b[A-Za-z0-9_.+-]+@[A-Za-z0-9-]+(?:\.[A-Za-z0-9-]+)+".into(),
            // Numbers written as phone numbers are: with a country code, a leading 0 or Saudi Arabia's 9200 and 800.
            r"\+[0-9](?:[ -]?[0-9]){8,13}\b".into(),
            r"\b0(?:[ -]?[0-9]){8,13}\b".into(),
            r"\b(?:9200[0-9]{5}|800[0-9]{7})\b".into(),
        ])?,
        deadline: Some(Regex::new(
            "(?i)deadline|submission|due date|no later than|closing date|bid bond|validity|آخر موعد|الموعد النهائي|تاريخ التقديم|تقديم العروض|صلاحية العرض|الضمان الابتدائي",
        )?),
    })
}

/// `text` with Arabic digits and number signs as Western ones.
fn western(text: &str) -> String {
    text.chars()
        .map(|c| match c {
            '\u{660}'..='\u{669}' => char::from_digit(u32::from(c) - 0x660, 10).unwrap_or(c),
            '\u{6F0}'..='\u{6F9}' => char::from_digit(u32::from(c) - 0x6F0, 10).unwrap_or(c),
            '٫' => '.',
            '٬' => ',',
            '٪' => '%',
            _ => c,
        })
        .collect()
}

/// What `patterns` match in `text`, in the text's order.
fn matches(text: &str, patterns: &[Regex]) -> Vec<String> {
    let mut found: Vec<std::ops::Range<usize>> = Vec::new();
    for pattern in patterns {
        let new: Vec<_> = pattern.find_iter(text).map(|m| m.range()).filter(|r| !found.iter().any(|f| f.start < r.end && r.start < f.end)).collect();
        found.extend(new);
    }
    found.sort_by_key(|r| r.start);
    found.into_iter().filter_map(|r| text.get(r)).map(|s| s.trim().trim_end_matches(',').to_string()).collect()
}

/// The facts in `text`, whose white space is single spaces.
pub(super) fn find(text: &str) -> Facts {
    let digits = western(text);
    let p = &*PATTERNS;
    let deadlines = p.deadline.as_ref().map(|deadline| {
        sentences(text, 20, 350).into_iter().filter(|s| deadline.is_match(s)).take(MAX_DEADLINES).map(str::to_string).collect()
    });
    Facts {
        dates: most_frequent(matches(&digits, &p.dates), 8),
        amounts: most_frequent(matches(&digits, &p.amounts), 8),
        percentages: most_frequent(matches(&digits, &p.percentages), 10),
        durations: most_frequent(matches(&digits, &p.durations), 8),
        contacts: most_frequent(matches(&digits, &p.contacts), 6),
        deadlines: deadlines.unwrap_or_default(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pattern_compiles() {
        assert!(patterns().is_ok(), "{:?}", patterns().err());
    }

    #[test]
    fn facts_in_english() {
        let f = find(
            "The closing date is 12 January 2027 at noon. The fee is SAR 1,250,000.50 or USD 300,000 for 90 calendar days. \
             Retention is 10% and VAT is 15 %. Write to bids@example.com or +966 11 234 5678. The years 2026 2027 2028 are in clause 3.2.11.",
        );
        assert_eq!(f.dates, ["12 January 2027"], "a clause number is no date");
        assert_eq!(f.amounts, ["SAR 1,250,000.50", "USD 300,000"], "each amount once, with its own currency");
        assert_eq!(f.percentages, ["10%", "15 %"]);
        assert_eq!(f.durations, ["90 calendar days"]);
        assert_eq!(f.contacts, ["bids@example.com", "+966 11 234 5678"], "a list of years is no phone number");
        assert_eq!(f.deadlines, ["The closing date is 12 January 2027 at noon."]);
    }

    #[test]
    fn facts_in_arabic() {
        let f = find("آخر موعد لتقديم العروض هو ١٥ يناير ٢٠٢٧ في الرياض. قيمة العقد ٢٬٥٠٠٬٠٠٠ ريال ومدته ٩٠ يوما بنسبة ١٠٪ ضمان. للتواصل 0112345678.");
        assert_eq!(f.dates, ["15 يناير 2027"]);
        assert_eq!(f.amounts, ["2,500,000 ريال"]);
        assert_eq!(f.durations, ["90 يوما"]);
        assert_eq!(f.percentages, ["10%"]);
        assert_eq!(f.contacts, ["0112345678"]);
        assert_eq!(f.deadlines.len(), 1);
    }
}
