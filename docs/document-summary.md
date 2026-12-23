# Document summary

File ▸ Summarize document shows the most important sentences of the current document, including
unsaved edits. It reads the text in the background, one page at a time, and closing the dialog
cancels it. Changing an option picks again without reading the document again.

The sentences are the document's own. Each is scored by how often the document uses its words;
common words of Arabic and English don't count. The chosen ones are shown in the document's order.
Nothing is reworded and nothing leaves the computer.

Options:

- **Summary length:** 5, 10 or 20 sentences.
- **Key facts:** sentences with a deadline, then dates, amounts, percentages, durations and contacts.
- **Main headings:** the largest line near the top of each page; a repeated one is listed once.
- **Keywords:** the ten most used words.
- **Page by page:** one line for each page.

The summary is worded in Arabic when the document has more Arabic letters than Latin ones, and in
English otherwise. It can be copied, saved as text or made into a new PDF. A letter that no font on
the computer draws stops the PDF with an explanation. Scanned pages need OCR first; the dialog says
when pages have no text. A document that forbids copying can't be summarized. After the licence has
ended the summary can still be read and copied, but not written to a file.

The engine entry points are `pdfwaraq_engine::doc_summary::{read, summarize}` and
`Session::create_summary`.
