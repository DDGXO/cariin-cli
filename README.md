# cariin-cli

Agent CLI for [Cariin](https://github.com/DDGXO/cariin-linux). One small
Rust binary, no browser engine, no display needed.

Two ways to run it:

- **With the GUI.** When Cariin is open, commands go to the running
  browser over a Unix socket, so an agent can drive the same window
  you are looking at.
- **Headless.** When no GUI is up, or with `--headless`, cariin-cli
  browses on its own: it fetches pages, lists headings, links, text,
  buttons, and inputs as numbered refs, and follows links by ref.
  Literally CLI only, no virtual display, no JavaScript engine.

## Commands

```sh
cariin-cli ping
cariin-cli open https://example.com
cariin-cli page
cariin-cli click @p1
cariin-cli snapshot
cariin-cli tabs
cariin-cli --headless open https://example.com
```

Headless reading and acting:

```sh
cariin-cli --headless text
cariin-cli --headless links
cariin-cli --headless images
cariin-cli --headless meta
cariin-cli --headless find example
cariin-cli --headless table
cariin-cli --headless stats
cariin-cli --headless search rust browser
cariin-cli --headless back
cariin-cli --headless forward
cariin-cli --headless reload
cariin-cli --headless history
cariin-cli --headless fill @p4 hello
cariin-cli --headless submit
cariin-cli --headless save page.html
cariin-cli --headless save-text page.txt
cariin-cli --headless download @p2
cariin-cli --headless headers https://example.com
cariin-cli --headless cookies list
cariin-cli --headless cookies clear
cariin-cli --headless bookmark add
cariin-cli --headless bookmark list
cariin-cli --headless bookmark open 1
cariin-cli --headless kill
cariin-cli --json --headless stats
cariin-cli --ua "MyAgent/1.0" --headless open https://example.com
cariin-cli eval "document.title"   # GUI window only
cariin-cli screenshot page.png      # GUI window only
cariin-cli watch <url> --frames 8 --interval 3 --out watch-frames
cariin-cli version
cariin-cli help
```

`eval <js>` runs JavaScript in the active GUI page and prints the JSON
result; `screenshot [path]` saves a PNG of the visible GUI page. Both
need the GUI window and fail with an explicit error in headless mode,
which has no JavaScript engine or rendered page.

`watch [url] [--frames N] [--interval secs] [--out folder]` plays a
video in the GUI window, saves PNG frames at the interval, and writes
the caption track as a timestamped `transcript.txt` in the out folder.
No URL watches the active page. The JSON reply lists frame paths, URL,
title, duration, and transcript status. Without captions it tries
`yt-dlp`/`ffmpeg` audio plus local whisper.cpp when available, and
says plainly when no transcript is available. Headless `watch` only
works for a direct media URL with `ffmpeg` installed.

`open` prints the page items with refs like `@p1`. `click @p1` follows
that link. `kill` (aliases `stop`, `close`) ends the headless session
and clears its state, so an agent can shut it down through the CLI
itself. The headless session is kept in
`~/.local/share/cariin-cli/session.json`, so commands chain across
invocations. Cookies persist in a jar next to it.

## Build

```sh
cargo build --release
```

Requires `curl` at runtime for HTTPS fetching in headless mode.

## License

MIT. See [LICENSE](LICENSE).

## More headless and agent commands

```sh
cariin-cli --headless snapshot -i
cariin-cli --headless snapshot -c
cariin-cli --headless get text @p1
cariin-cli --headless get value @p4
cariin-cli --headless get attr href @p2
cariin-cli --headless get count link
cariin-cli --headless read https://example.com
cariin-cli --headless read --outline
cariin-cli --headless markdown
cariin-cli --headless readable
cariin-cli --headless outline
cariin-cli --headless feed
cariin-cli --headless sitemap example.com
cariin-cli --headless table --csv
cariin-cli --headless table --json
cariin-cli --headless timing https://example.com
cariin-cli doctor
cariin-cli skills get core
cariin-cli --headless batch "open https://example.com" "snapshot -i" "assert text Example"
cariin-cli --headless assert url example.com
cariin-cli --headless wait --text Example --timeout 10
cariin-cli --headless state save state.json
cariin-cli --headless state load state.json
```

Global flags go before the command:

```sh
cariin-cli --session work --headless open https://example.com
cariin-cli --header "Accept-Language: en" --headless open https://example.com
cariin-cli --proxy socks5h://127.0.0.1:9050 --headless open https://example.com
cariin-cli --retry 3 --headless open https://example.com
cariin-cli --allowed-domains example.com --headless open https://example.com
cariin-cli --max-output 2000 --headless text
```

`--session <name>` keeps isolated state and cookies under
`~/.local/share/cariin-cli/sessions/<name>/`. `read` asks the site for
markdown first (`Accept: text/markdown`, then a `.md` URL, then
`llms.txt` for a site root) and falls back to readable text. `batch`
runs its commands in order and stops on the first error. Filtered
snapshots keep the original `@pN` refs.
