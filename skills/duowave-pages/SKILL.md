---
name: duowave-pages
description: Long answers as a page to read (plans, comparisons)
metadata:
  answer: page
  when: the answer is to be read and is longer than two or three questions with their answers, such as a plan, a comparison, a study, a guide or a report
  quick: "a page: longer than a few lines to read"
---

# A long answer as a page

A long answer in a chat is hard to read and is lost under the next words. Make it a page: one HTML file the person opens
large in DuoWave, comes back to and asks to change. The chat gets only the total.

**Not a page:** one fact, a yes or no, a short list, a reply in a talk, words to be said aloud. Answer these in words.
Rows to sort and count are a table (`duowave-tables`), a paper to print or send is a PDF (`duowave-pdf`).

## What it says

1. **The answer first.** Under the title, in two or three sentences: what you found or advise, the total, the dates. A
   person who reads only this has the answer.
2. **Then what it rests on,** in the order the person needs it. A heading says what its part says («Поезд дешевле на
   40 €»), not what it is about («Транспорт»).
3. **What is not certain,** said plainly: what you did not find, what may change, what to check before paying.
4. **Sources at the end,** each a link with its name and the day you read it. A price, a date and a number stand beside
   their source.

Write as a person explains it to a friend: short sentences, no introduction, no repeating of the question, nothing for the
sake of length. Every word on it is in the language of the answer, the buttons and the captions of pictures too.

## How it looks

The look starts from the subject. A trip, a contract and a recipe do not look alike. Some things hold for all:

- **Read like a good article.** One column of text at most 68 characters wide, 17 px, a line height of 1.6, more room above
  a heading than under it. Wide things (a table, a map, a chart) may take more room than the text.
- **One family of type,** two at most, from what every computer has (`system-ui`, `Georgia`, `ui-monospace`): nothing comes
  from the network. Size and weight make the order, not colour.
- **Neutrals and one accent,** taken from the subject. The accent marks what matters: the choice, today, a link. Text on
  its ground has a contrast of 4.5:1 or more.
- **Light and dark** by `prefers-color-scheme`, both looked at.
- **The form follows the content.** Things compared by the same features are a table with the best cell marked. Days are a
  line of time. Steps are a numbered list. Shares and changes are a chart drawn as inline SVG, with its numbers written
  on it. What is a sentence stays a sentence.
- **A picture earns its place:** a map, a photo of the thing chosen, a drawing of how it works. Name its source.

Leave out what makes a page look made by a machine: gradients on text, rows of equal cards with an icon each, emoji in
place of icons, a coloured stripe at the left of every block, small capitals over each heading, a first screen with a
slogan, everything centred.

## A beginning

Take it as it is and change it for the subject.

```html
<!doctype html>
<html lang="ru">
<meta charset="utf-8">
<meta name="viewport" content="width=device-width, initial-scale=1">
<title>Лиссабон на четыре дня</title>
<style>
  :root { color-scheme: light dark; --bg: #fbfaf7; --text: #23211d; --sub: #67625a; --line: #e2ddd3; --accent: #0f6b5c; }
  @media (prefers-color-scheme: dark) { :root { --bg: #191816; --text: #ece8e0; --sub: #a9a398; --line: #35322d; --accent: #6fcdb9; } }
  * { box-sizing: border-box; }
  body { margin: 0; background: var(--bg); color: var(--text); font: 17px/1.6 system-ui, sans-serif; }
  main { max-width: 68ch; margin: 0 auto; padding: clamp(24px, 6vw, 64px) 20px 80px; }
  h1 { margin: 0 0 12px; font-size: clamp(28px, 5vw, 40px); line-height: 1.15; letter-spacing: -0.02em; text-wrap: balance; }
  h2 { margin: 48px 0 10px; font-size: 22px; line-height: 1.3; }
  p, li { margin: 0 0 12px; }
  .lead { font-size: 19px; }
  a { color: var(--accent); text-underline-offset: 3px; }
  .wide { overflow-x: auto; }
  table { width: 100%; border-collapse: collapse; font-size: 15px; }
  th, td { padding: 10px 12px 10px 0; border-bottom: 1px solid var(--line); text-align: left; vertical-align: top; }
  td.n { font-variant-numeric: tabular-nums; white-space: nowrap; }
  small, .sub { color: var(--sub); font-size: 14px; }
  img, svg { max-width: 100%; height: auto; }
</style>
<main>
  <h1>Лиссабон на четыре дня</h1>
  <p class="lead">…</p>
</main>
</html>
```

## What the page may do

It opens in a closed frame (the skill `duowave-cards`, «A page you made»): no network, nothing remembered between openings,
its own scripts run. Everything it needs is in the file or in its own folder beside `index.html`, by relative paths:
download the pictures first. A link out works: the person is asked and it opens in their browser. A script only for what a
person will use: a filter, a calculation, a switch of days. The page must be whole without it.

## Before you give it

- Look at it if you have a browser: 380 and 1200 pixels wide, light and dark. Nothing scrolls sideways but a wide table in
  its own box, no picture is missing, nothing is cut.
- With no browser, read the file once more: every file it names is there, every tag is closed.
- Read the first three sentences as the person: is this the answer?

**You have no computer but DuoWave's `page_save`:** give it the title and the whole HTML, everything in the one text:
styles, scripts, drawings as inline SVG, no pictures by an address. DuoWave keeps the file and shows it, so no `show_card`.
To change it: `page_open` for its source, then `page_save` with `edits`. With a computer of your own: write the file, then
`show_card` with its `file`.

Then a final answer of one to three sentences: the total and what the person has to
decide. Do not tell the page over in the chat. Asked to change it, change the same file: the person sees the next version
and can go back.
