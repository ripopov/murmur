# Offline spelling in the message editor

Right-click an underlined word to [choose a suggestion](spelling-menu.png), ignore it for this account session or save it to the account’s encrypted personal dictionary. Ctrl+Z reverses a replacement. Right-click a learned word to remove it.

Press F7 to [review the current draft](spelling.png). Up, Down, Shift+F7 and F7 move between issues. Left and Right select a replacement. Enter applies it without sending the message. Escape closes the review. Ctrl+F7 opens [languages and personal words](spelling-options.png). Automatic uses the system language and the English (US) and Russian dictionaries when present. Select specific languages to check a multilingual draft against any of those dictionaries.

Murmur checks text locally. Markdown code, link destinations, mentions, channel names, emoji codes and URLs are excluded. Channel drafts, thread replies and detached panes have independent selections, suggestions and pending checks. Changing the account's spelling preferences rechecks all its editors. Opening a saved draft rechecks its text without publishing a typing event.

## Dictionaries

- Linux uses Spellbook 0.4.2 (MPL-2.0) with installed Hunspell dictionaries such as `hunspell-en-us`. Install matching `.aff` and `.dic` files in the Hunspell or MySpell data directories. Murmur also checks absolute directories in `MYSPELL_DICT_DIR` and `DICPATH`. Restart after installing languages.
- Windows uses installed spelling languages through Spellkit 0.5 (MIT or Apache-2.0). Explicit dictionary directories can supply Hunspell languages on either platform.
- No dictionary is bundled. One worker manages a cache of six dictionaries. Checking waits for a pause in typing. Suggestions are generated for the current word and a few upcoming words, then requested as needed. Saved words and session ignores stay separate from the shared dictionaries.

## Verification

Run `scripts/check-spelling` under Xvfb with `scripts/isolated-test` and the [local server](../parity/README.md). The fixture creates a temporary dictionary, checks pixels under the editor, inspects text through the desktop clipboard, restarts the process and verifies submitted text separately via REST. It exercises mouse and keyboard corrections, Undo, adding and removing a word, session-only ignore, restored drafts and chat syntax.

The core tests cover Unicode offsets, contractions, hyphens, Markdown, mixed languages, malformed dictionaries, legacy encodings, settings persistence and an installed English dictionary when present. Interactive Windows language packs and Windows UI behavior still need verification.
