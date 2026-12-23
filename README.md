<p align="center"><img src="docs/images/hero.svg" width="100%" alt="Wayfarer. A calm, private web browser for Windows, written in Rust. The browser window changes between its styles over an evening landscape."></p>

<p align="center">
<a href="../../releases/latest/download/wayfarer-windows.zip"><img src="docs/images/get-windows.svg" width="270" alt="Download for Windows"></a>
&nbsp;
<a href="https://discord.gg/QBcNkQenZs"><img src="docs/images/discord.svg" width="270" alt="Join the Discord"></a>
</p>

<p align="center">
<a href="CHANGELOG.md">What's new</a> &nbsp;·&nbsp;
<a href="https://github.com/gdnarrator-sketch/simple-shell">Simple Shell</a> &nbsp;·&nbsp;
<a href="https://discord.gg/QBcNkQenZs">Discord</a> &nbsp;·&nbsp;
<a href="../../issues/new/choose">Report a problem</a>
</p>



https://github.com/user-attachments/assets/fd32fc20-b0b2-4dd5-b1b6-9705ea47375a



A browser that keeps out of the way: an address field, your tabs, and the page.
Its interface follows the quiet manner of Safari, with its own road over the hills instead of a compass.

<p align="center">
<img src="docs/images/card-trackers.svg" width="49%" alt="Trackers stay behind. Stopped before they're even asked. The report shows who tried, and where.">
<img src="docs/images/card-tabs.svg" width="49%" alt="Every tab at a glance. See them all at once, reorder, mute, and bring back what you closed.">
<img src="docs/images/card-style.svg" width="49%" alt="Dressed like your desktop. Five styles, light and dark. It matches Simple Shell by itself.">
<img src="docs/images/card-light.svg" width="49%" alt="Light on its feet. One file under 6 MB. Its own part takes 7 to 16 MB, and idle tabs rest.">
</p>

| | |
|:---:|:---:|
| ![The privacy report over a page](docs/images/report.jpg)<br>**Privacy report** | ![All tabs side by side](docs/images/overview.jpg)<br>**Tab overview** |
| ![Suggestions under the address field](docs/images/suggestions.jpg)<br>**Suggestions, made on your computer** | ![A private window](docs/images/private.jpg)<br>**Private windows** |

## Get it

1. Download `wayfarer-windows.zip` from [Releases](../../releases/latest) and extract it.
2. Run `wayfarer.exe`. Windows may warn that it doesn't know the publisher: **More info > Run anyway**.

There is nothing to install. Pages are drawn by [WebView2](https://developer.microsoft.com/microsoft-edge/webview2/), which Windows 11 includes. On Windows 10, Wayfarer tells you if it's missing.

## Privacy

On from the start, each with a switch in **Settings**:

- Ads and known trackers are stopped before their request leaves, and counted in the report
- The encrypted version of a page is tried first
- Links lose the tails that follow you around, such as `utm_source` and `fbclid`
- Websites are asked not to sell or share your data (Global Privacy Control)
- Notification requests are turned down, and pages open new windows only when you click
- Your home network address stays out of video calls
- Suggestions come from your own tabs, bookmarks and history. Nothing is sent as you type

Off until you choose them, because they're drastic: **Forget everything when closing** and **Block all JavaScript**.

Wayfarer has no account, no ads and no tracking of its own. It fetches two things by itself: the list of ads from easylist.to every four days, and new versions from GitHub. Both have a switch.

**The part we don't control:** WebView2 is Microsoft's engine, based on Chromium. It checks addresses with SmartScreen (you can turn that off) and may send Microsoft diagnostic data according to your Windows settings. The Firefox edition, now being tested in the experimental builds, does without that dependency. It is the one to pick if privacy comes first.

## Shortcuts

| | | | |
|---|---|---|---|
| New tab | Ctrl+T | Address field | Ctrl+L |
| Close tab | Ctrl+W | Find on page | Ctrl+F |
| Reopen closed tab | Ctrl+Shift+T | Bookmark this page | Ctrl+D |
| Next, previous tab | Ctrl+Tab, Ctrl+Shift+Tab | Sidebar | Ctrl+B |
| Tab 1 to 8, last tab | Ctrl+1 to 8, Ctrl+9 | History | Ctrl+H |
| All tabs | Ctrl+Shift+A | Downloads | Ctrl+J |
| New window | Ctrl+N | Settings | Ctrl+, |
| Private window | Ctrl+Shift+N | Full screen | F11 |

## Good to know

- Your things live in `%LOCALAPPDATA%\Wayfarer`. Delete that folder to start over.
- Chrome extensions can be added from an unpacked folder. Ones that need their own toolbar pop-up can't show it yet.

## Build it

You need [Rust](https://rustup.rs) and Windows.

```
cargo build --release
```

`cargo run --release --bin preview -- out 2 start tabs report` draws the interface to pictures, on any system.

| | |
|---|---|
| `src/view.rs` | Everything around the page, on any system |
| `src/win.rs` | Windows, and the WebView2 pages inside them |
| `src/model.rs` | Settings, history, addresses, suggestions, trackers |
| `src/gfx.rs`, `src/record.rs` | Drawing: text, glass, and repainting only what changed |
| `src/art.rs` | The icon and landscapes, drawn in code |

## Licence

[MIT](LICENSE). Fonts, icons and libraries keep [their own](THIRD-PARTY.md).
Wayfarer isn't connected to Apple, Microsoft or Google. Safari is a trademark of Apple Inc.
