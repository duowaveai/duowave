---
name: duowave-tables
description: Rows to count, sort and keep as a table file
metadata:
  answer: table
  when: the result is many rows of one kind that the person will count, sort, filter or add to, such as expenses, contacts, prices or a stock list
  quick: "a table file: many rows"
---

# Rows as a table file

A table is a file the person works in: Excel, Numbers or Google Sheets open it, and DuoWave shows it in place.

**Not a table file:** up to a dozen short rows to look at once are the table of a card (`show_card`, skill
`duowave-cards`). A comparison with reasons to read is a page (`duowave-pages`). Two numbers are a sentence.

## How to make it

- **`.xlsx`** by Python's `openpyxl`. Not there: `python3 -m venv` in a folder for your own drafts and `pip install
  openpyxl` in it. Only when it cannot be had, a `.csv` in UTF-8 with a BOM, so that Excel reads its letters.
- **One sheet is one kind of rows,** one row is one thing, one column is one feature. No merged cells, no empty rows inside,
  no title over the head: the file's name says what it is.
- **The first row is the head,** in the language of the answer, with the unit in it («Цена, €»). Freeze it
  (`sheet.freeze_panes = "A2"`) and turn on the filter (`sheet.auto_filter.ref = sheet.dimensions`).
- **Values are values.** A number is a number with a format (`#,##0.00`), a date is a date (`yyyy-mm-dd`), never text with a
  sign glued to it. What you do not know is an empty cell, not a dash and not a guess.
- **Widths** by the longest usual value, long text wrapped. Numbers stand at the right. One quiet colour for the head at
  most.
- **Totals** stand on a sheet of their own or under the rows. A formula keeps them right when the person adds rows, but
  `openpyxl` does not count it: DuoWave shows such a cell empty until a program has saved the file. Have LibreOffice
  recalculate it (`soffice --headless --convert-to xlsx`) when it is there, else write the counted value.
- **Where a row came from** is a column when the rows were found: a link, a file's name, a date.

## Before you give it

Open it again with `openpyxl` and read it: how many rows, the first and the last, the types of the columns, the totals
against a count of your own. Names twice, a date in the wrong century, a number that became text: mend them.

Then `show_card` with its `file`, and one to three sentences: how many rows, the total, what is missing or doubtful. Do not
write the rows over in the chat. Asked to change it, change the same file and keep what the person wrote in it: read it
first.
