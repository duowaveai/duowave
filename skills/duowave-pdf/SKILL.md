---
name: duowave-pdf
description: Papers to print, sign or send as a PDF
metadata:
  answer: pdf
  when: the result is a paper to print, sign, hand over or send outside, such as a letter, a contract, an invoice or a handout
  quick: "a PDF: to print or sign"
---

# A paper as a PDF

A PDF looks the same everywhere and is not edited: for the printer, a signature, a letter to somebody.

**Not a PDF:** what the person reads here and asks to change is a page (`duowave-pages`). What they will edit in Word is a
`.docx`. Ask for no format by yourself: take the one the task needs.

## How to make it

Write it as HTML with print styles and turn that into a PDF by the first of these the machine has:

1. Chromium or Chrome: `chromium --headless --no-pdf-header-footer --print-to-pdf=out.pdf page.html` (as root also
   `--no-sandbox`);
2. WeasyPrint: `weasyprint page.html out.pdf` (`pip install weasyprint` in a venv of your own);
3. LibreOffice: `soffice --headless --convert-to pdf`.

Keep the HTML and the pictures in a folder for your own drafts: only the PDF goes to the task's folder. Keep them there
until the task ends, a change begins from them.

## How it looks

- **The sheet:** `@page { size: A4; margin: 20mm 18mm; }`, Letter for the USA and Canada. Text 10.5–11.5 pt, a line height
  of 1.45, black on white. It is ink on paper: no dark ground, no screen effects.
- **The type** is one the machine has with every letter of the language (Noto, DejaVu, Liberation).
- **Breaks:** `break-after: avoid` for headings, `break-inside: avoid` for a row, a figure and the place of a signature. The
  head of a long table comes again on each sheet (`thead { display: table-header-group; }`).
- **From two sheets on, numbers of the pages** (WeasyPrint: `@bottom-center { content: counter(page) " / " counter(pages); }`;
  newer Chromium knows it too).
- **What the kind of paper needs:** a letter has its date, who it is to and from; an invoice its number, dates, rows, total
  and how to pay; a contract its parties, numbered clauses and places to sign.

Never make up a requisite, a number of a contract, a law or a signature. What you do not know stays as an empty line to be
filled in by hand, and you name these in the answer. A contract or a claim is a draft for a lawyer to read: say so once.

## Before you give it

Turn its sheets into pictures (`pdftoppm -r 60 -png out.pdf sheet`) and look at them if you can: how many sheets, nothing cut
or left alone on the last one, every letter drawn. With no way to look, count the sheets and read its text back
(`pdftotext`).

Then `show_card` with its `file`, and one to three sentences: what it is, how many sheets, what is left to fill in. You make
it, the person sends and signs it. Asked to change it, write the same file again.
