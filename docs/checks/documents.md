# Document previews

## Renderer

Run `cargo test -p murmur-documents` and `cargo test --test document_worker`.
The second test exercises the shipped executable, including process startup and error recovery, without starting GPUI or contacting a server. Regenerate the synthetic files with `uv run documents/tests/fixtures.py`. The tests cover the first and last pages of a ten-page PDF, a two-sheet workbook, a slide deck, a Word document with a table and multilingual text, XML, quoted CSV, TSV, Unicode across page boundaries, damaged inputs and invalid worker output.

The desktop gives each document page a fresh process. Only the format, page number and bytes go over standard input. The worker starts with a cleared environment (Windows retains SystemRoot). It never needs a login, server address, clipboard or temporary copy of the input. Limits apply before parsing starts. Linux uses resource limits and disables core dumps. Windows uses a Job Object. This contains ordinary parser crashes and excessive resource use. It provides no OS sandbox against malicious code execution.

- The source limit is 24 MiB. One worker has an 18-second deadline and a 1 GiB memory ceiling. Canceling kills and reaps it.
- A page can contain up to four million pixels. Long text is split into parts of up to 256 KiB. Tables stop at 10,000 cells or 256 KiB with up to 64 columns and 2,048 bytes per cell. A limit indicator accompanies partial output.
- PDF pages are raster previews. Word previews use extracted text and tables. Slide fonts and unsupported elements can differ. The worksheet shows extracted values. Legacy Office and macro-enabled variants depend on the parser's format support. No macros or hyperlinks are executed. Password-protected files that require a password need an external reader.
- UTF-8 and BOM-marked UTF-16 are supported. HTTP links, XML, SVG and HTML remain inert text.

## Crates

The pinned versions are in Cargo.lock. Hayro 0.10 (MIT or Apache-2.0) renders PDF. Undoc 0.31 (MIT) reads Office files and renders slides. csv 1.4 (MIT or Unlicense) parses delimited data. encoding_rs 0.8 (MIT or Apache-2.0, plus BSD-3-Clause) handles BOMs and Unicode. image 0.25 checks raster dimensions. rustix 1.1 and job-limits 0.1 apply native resource limits. wait-timeout 0.2 polls the worker. These last four crates offer MIT or Apache-2.0 terms.

## Desktop viewer

Use **Preview** on a document in the timeline, file results or channel bookmarks. Left and Right, Page Up and Page Down, Home and End move between pages, slides, sections or sheets. Use **Text** or T to inspect slide text. Ctrl+C copies the visible page image, selected text, current text part or sheet values as tab-separated text. Use + and − to zoom, Ctrl+0 to reset, F11 for fullscreen and Ctrl+S to save the original or locate a previously saved copy. Escape returns to the previous view. F5 retries a failed request.

On Linux, run `xvfb-run -a -s "-screen 0 1280x900x24" scripts/isolated-test scripts/check-documents` with the Preview server described in CI. The authenticated loopback observer denies the first request and holds the retry until a different file opens. Other requests reach the real local server. The check verifies the workbook values, text, XML, slide change, PDF navigation, clipboard pixels, reuse of the active original and return to chat after a remote deletion. The gallery and bookmark scripts check existing workflows separately. Windows interaction and full save-dialog round trips are still outstanding.

[PDF](document-pdf.png) · [Worksheet](document-xlsx.png) · [Word](document-docx.png) · [Presentation](document-pptx.png) · [Source](document-xml.png)

### Detached threads

The viewer opens in the initiating native window. `scripts/check-detach` uploads a text attachment in the thread, copies the preview from the detached window and dismisses it with Escape. The test checks that the original reply is still selected in the same composer before proceeding through two-account switches, window restoration and access revocation.
