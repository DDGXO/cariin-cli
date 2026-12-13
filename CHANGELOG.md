# Changelog

All notable changes to cariin-cli are documented here.
Format follows Keep a Changelog.

## [0.5.4] - 2026-12-13

### Changed
- The agent cursor flag is tri-state: without `--cursor`,
  `--no-cursor`, or `CARIIN_AGENT_CURSOR`, the GUI Settings
  Agent Cursor toggle decides. Default stays off.

## [0.5.3] - 2026-12-13

### Fixed
- GUI `click` sends a real native mouse event by default
  (trusted, `event.isTrusted === true`), so strict players
  accept clicks such as ad Skip. `--no-trusted` forces the
  plain DOM click; click output reports `trusted` and `via`.

## [0.5.2] - 2026-12-13

### Changed
- Agent cursor is off by default: GUI clicks fire immediately
  with no glide delay. `--cursor` (global or `click --cursor
  @pN`) or `CARIIN_AGENT_CURSOR=1` shows it; `--no-cursor`
  forces it off.

## [0.5.1] - 2026-12-13

### Changed
- GUI `open` always opens in the agent tab. Agent commands never
  touch, navigate, or sit beside a user tab; `--agent` is kept
  only for compatibility.

## [0.5.0] - 2026-12-13

### Added
- `record [--seconds N] [--interval secs] [--out path]` captures GUI
  frames and combines them into a video or gif with ffmpeg when
  present, otherwise leaves the frame folder and says so.
- `read` handles PDF and local files, via pdftotext when present,
  else a plain fallback extractor with its limits stated.
- `vault set|list|fill|remove` keeps logins in ~/.dgxo/cariin and
  fills login forms without printing the password.
- `monitor <url>` checks a page periodically and reports changes
  with a brief added/removed diff.
- `--compact` on read/page/text dedupes lines and drops
  boilerplate to save tokens.
- `open --agent <url>` opens the page in the separate Agent tab.
- `download` prints the sha256 and size, and scans with clamav
  when present, saying plainly when it is not installed.

## [0.4.1] - 2026-12-13

### Fixed
- `watch` takes title and duration from the target page after it
  loads and the video is ready, not from the previous page.
- `watch` keeps at least a second between frame snapshots, retries
  a failed snapshot once, and errors plainly if the GUI dies or no
  frame could be captured.

## [0.4.0] - 2026-12-13

### Added
- `watch [url] [--frames N] [--interval secs] [--out folder]` plays a
  video in the GUI window, saves PNG frames at the interval, and
  writes the caption track as a timestamped transcript. Falls back to
  yt-dlp/ffmpeg audio and local whisper.cpp when available, and
  reports plainly when no transcript is available. Headless works for
  direct media URLs with ffmpeg.

## [0.3.1] - 2026-12-13

### Fixed
- Release workflow accepts the static-pie wording when verifying the
  musl binary is static.

## [0.3.0] - 2026-12-13

### Added
- `eval <js>` runs JavaScript in the active GUI page and prints the
  JSON result. Headless mode fails with an explicit error, since it has
  no JavaScript engine.
- `screenshot [path]` saves a PNG of the visible GUI page and prints
  path, width, height, and bytes. Headless mode fails explicitly, since
  it has no rendered page.

### Changed
- Release binary is a static musl build, so older machines no longer
  hit glibc version warnings.

## [0.2.5] - 2026-12-13

### Fixed
- GUI click waits for the destination page to load before returning
  its URL and title, so `page` right after a click shows the
  destination instead of an empty or origin page. Clicks that do not
  navigate return after a short grace period.

## [0.2.4] - 2026-12-13

### Fixed
- GUI open and click wait for the page to load before returning.
- GUI read commands read the live window page, never a stale headless session.
- links and images keep the same @p numbering as page and snapshot, in text and JSON output.

## [0.2.3] - 2026-12-13

### Fixed
- Release workflow runs once per push to main, with queued runs
  serialized so releases cannot collide.

## [0.2.2] - 2026-12-13

### Changed
- Neutral wording in help text.

## [0.2.1] - 2026-12-13

### Added
- GitHub Actions release workflow: every push to main publishes a
  GitHub Release with the `cariin-cli-linux-x86_64` binary.

## [0.2.0] - 2026-12-13

### Added
- Filtered snapshots: `snapshot -i` (interactive only) and
  `snapshot -c` (compact), keeping original refs
- `get text|value|count <ref>` and `get attr <name> <ref>`
- Agent reading: `read [url]` with markdown negotiation, `markdown`,
  `readable`, and `outline`
- `feed` discovery and `sitemap <domain|url>`
- Isolated `--session <name>` state and cookies, plus
  `state save|load <file>`
- Global `--header`, `--proxy`, `--retry`, `--allowed-domains`, and
  `--max-output` flags
- `timing <url>`, `doctor`, and `skills get core`
- `batch`, `assert text|url|title`, and `wait --text|--url`
- `table --csv` and `table --json`

## [0.1.1] - 2026-12-13

### Fixed
- Headless pages now include HTML injected by page scripts, so
  script-rendered paragraphs and links appear as items
- Text item labels are shown in full instead of being truncated

## [0.1.0] - 2026-12-13

### Added
- Headless reading: `text`, `links`, `images`, `meta`, `find`, `table`, `stats`
- Session navigation: `back`, `forward`, `reload`, `history`
- `kill` (aliases `stop`, `close`) ends the headless session and clears its state
- `search` with results as clickable refs
- `fill` and `submit` for simple GET and POST forms
- `save`, `save-text`, `download`, `headers`
- Persistent cookie jar with `cookies list|clear`
- Local `bookmark add|list|open`
- Global `--json` output and `--ua` user agent flags
- `version` and full `help`

### Fixed
- Pages without headings or links, such as the current example.com,
  now show paragraph text items instead of an empty page

## [0.0.1] - 2026-12-13

### Added
- GUI socket mode and headless mode with `ping`, `open`, `snapshot`,
  `page`, `click`, `tabs`
