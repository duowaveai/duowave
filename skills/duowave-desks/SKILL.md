---
name: duowave-desks
description: DuoWave desks: place, move and remove widgets
---

# Desks and widgets

A desk is a free canvas of widgets on the hub's screen. Each person has their own desk on the hub (`gateway:<person>`)
and on each Turbo (`helper:<person>`); each project has one shared desk (`project:<id>`).

- `desks_list` gives every desk with the widgets on it and their places.
- `widget_place {"desk", "widget", "x"?, "y"?, "w"?}` puts a widget on a desk. Without `x` and `y` the desk finds it a
  free place.
- `widget_move {"desk", "widget", "x", "y", "w"?, "h"?}` moves it or changes its size. Points count from the desk's
  middle column.
- `widget_remove {"desk", "widget"}` takes it off. It can be put back.
- `desk_show {"desk"}` opens the desk on the computer's screen.

A widget's key:
- an app's card: `package.<app>.card.<card>` (the app's id from `apps_list`);
- an app's window: `package.<app>.window`;
- the panel's own: `core.<name>`. The panel's starting widgets are on a fresh desk without being listed.

To show a result of a task as a card in the chat, use `show_card` (skill `duowave-cards`). A person can pin it to a
desk; then `card_update` changes it there.

Example: «put the weather on the garden project's desk and show it»
1. `projects_list` → the project's id.
2. `apps_list` → the weather app and its card.
3. `widget_place {"desk": "project:t-…", "widget": "package.p-….card.today"}`.
4. `desk_show {"desk": "project:t-…"}`.
