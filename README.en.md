<p align="center">
  <img src="src-tauri/icons/128x128@2x.png" width="128" alt="Online Eye">
</p>

<h1 align="center">Online Eye</h1>

<p align="center">
  <a href="README.md">Русский</a> · <b>English</b>
</p>

<p align="center">
  A lightweight Windows and Android app that shows when chosen people on Telegram and Discord<br>
  come online and go offline, and logs <b>every</b> such moment.
</p>

> The app's interface is in Russian for now.

---

## Features

- **Sign in with your Telegram account**: phone number → the code arrives inside Telegram → cloud password (2FA) if you have one.
- **Guest mode** — "Continue as guest", no number and no keys: find people by username and view their profile (name, photo, bio). Telegram only reveals "online" status to signed-in accounts, so the log starts once you sign in — your guest list carries over automatically. Discord works in guest mode too.
- **Find anyone**: by `@username`, `t.me/…` link, phone number, name (Telegram global search) or from your contacts — the person doesn't have to be in your contacts or chats. They get no notification.
- **A separate screen for each person**:
  - "Day": current status (with a live timer), a 24-hour activity strip and a log of every visit with durations and gaps; jump to **any date** since tracking began.
  - "History & charts": 7 / 30 / 90 days, all time or **a custom date range**; visits or time online per day (weeks/months for long ranges), by hour of day, and a weekday × hour heat map; totals — time online, visits, average and longest session, busiest hour; a day-by-day log for the period.
- **Updates without pauses**: the app picks by itself how often to ask Telegram — as often as Telegram allows without forcing a pause. Telegram pushes your contacts' visits instantly, and exit times come from Telegram itself, accurate to the second.
- **Hidden status**: if someone hides their last seen, you see a struck-out "last seen recently" and an explanation of why their visits can't be seen (see "Limitations").
- **Logs** — an archive of everyone you've ever watched (including people removed from the list): tracking start date, number of visits, total time, last recorded visit. Records are kept forever.
- **"Came online" notifications** with custom sounds: 5 built-in ones or **your own** from any audio file — if it's longer than 10 seconds you pick and preview the fragment you want. Master volume 0–150 %.
- **Per person** (the bell on their card): turn notifications on/off, pick a sound or a **special sound** just for them, their own volume.
- **Discord** — through **your own bot**: online / idle / do-not-disturb / offline for people on servers you share with the bot, with the same log, charts and notifications. The app has a step-by-step **illustrated guide** to create a bot in 3 minutes (see below).
- **Messenger switcher** — a button at the top of the list: Telegram and Discord, each with **its own theme**.
- **Full-screen mode** (button or F11).
- **Device linking** — the "Work as a server" checkbox: a phone or PC that is always on shares the log and the people list with your other devices over free Tailscale. No server rental needed.
- **24/7 logging** — with **Online Eye Server** on a VPS or Raspberry Pi the log keeps going even when your phone and PC are off; the apps pull what they missed (see below).
- **Themes**: Night, AMOLED, Light, Violet, Matrix, Crimson.
- **Windows**: starts with the system straight into the tray, no window; the tray icon "lights up" with green eyes when someone is online; closing the window hides it to the tray.
- **Android**: runs in the background (persistent notification) so the log never stops.
- Everything stays **on your device only**. No servers, no analytics, no ads.

Size: Windows installer ~3 MB, APK ~17 MB.

## Installation

Download from the **Releases** page:

| Platform | File |
|----------|------|
| Windows 10/11 | `Online Eye_x.y.z_x64-setup.exe` — installer (you can tick/untick "Create a desktop shortcut" at the end) |
| Windows (no install) | `OnlineEye-portable.exe` — just double-click it |
| Android 7+ | `OnlineEye-android.apk` — allow installing from unknown sources |

**Nothing else to install.** Java, Python, Visual Studio and the like are only needed by developers to build the app from source. The only thing the Windows version needs is the WebView2 system component: Windows 11 and up-to-date Windows 10 already have it, and if not, the installer downloads and installs it by itself.

## First launch

1. **API key** (once). Telegram requires third-party apps to use a developer key:
   open [my.telegram.org](https://my.telegram.org/apps) → sign in with your number → *API development tools* → create an app with any name → copy `api_id` and `api_hash` into Online Eye.
   *If the app is built with the `TG_API_ID`/`TG_API_HASH` secrets (see below), this step disappears.*
2. **Phone number** → the code arrives in Telegram, in the chat from the official "Telegram" account → enter it.
3. If two-step verification is on, enter your cloud password.
4. Press **+** and add people.

> You can't sign in "by username" — Telegram only lets an account in with its number and a confirmation code. Usernames are used to add people to watch.

## How it works and limitations

Online Eye connects to Telegram as a regular client (like Telegram Desktop) over MTProto and sees exactly what your account sees:

- **If someone hides their last seen** (*Privacy → Last Seen*), Telegram hides their "online" status too and only shows "last seen recently". Telegram doesn't tell anyone when such a person is online, except people they allowed, so there will be no visits in the log. This is not a bug and can't be bypassed; if the person makes their status visible again, records appear by themselves.
- **If you hid your own last seen**, Telegram hides other people's from you in return (the reciprocity rule). The app detects this case and tells you what to do: *Privacy → Last Seen* → "Everybody", or add the people you watch to the "Always share with" exceptions.
- Sessions that happened while the app was off are marked as "Was online" with the known exit time.
- If you ask too often, Telegram forces a pause. The app remembers what pace Telegram tolerates and stays just below the limit, so pauses practically never happen.
- In Telegram's "Active sessions" the app appears as **Online Eye · Windows / Android** — you can end it there.
- **Why no WhatsApp, Viber or TikTok.** Viber and TikTok don't give "online" status to third-party apps at all. WhatsApp only shows it to people signed in to their own account, and watching from your own number is only possible with an unofficial client — WhatsApp bans numbers for that. So they are not in the app.

Use it responsibly and respect other people's privacy.

## Discord: your own bot in 3 minutes

Discord only gives presence to bots, and only for members of servers the bot is in. So everyone creates a bot for themselves (free) — the app shows it step by step with pictures (*Discord → "Инструкция с картинками"*):

1. Open the [Discord Developer Portal](https://discord.com/developers/applications) → **New Application** → any name → **Create**.
2. On the left, **Bot** → **Privileged Gateway Intents** → enable **Presence Intent** and **Server Members Intent** → **Save Changes**.
3. Same page: **Reset Token** → **Copy** → paste the token into Online Eye (*Discord → "У меня есть токен"*). The token is stored only on your device.
4. In the app press **"Пригласить бота на сервер"** (invite the bot) → choose a server where the people are → **Authorize**. You need the "Manage Server" permission — your own server is the easiest.
5. In Discord: *Settings → Advanced → Developer Mode*. Right-click a person → **Copy User ID** → in Online Eye press **+** → paste the ID (a mention or a profile link works too).

Discord limitations: status is only visible for people who share a server with the bot; Discord doesn't report "last seen" — the app itself records when people come and go while the bot is connected. Someone set to "Invisible" looks "offline" to everyone.

## Device linking over Tailscale (free)

The easiest way to log around the clock without renting a server: one of your devices that is always on (an old phone on a charger, a home PC) works as a server, and the others pull everything they missed from it.

1. Install **[Tailscale](https://tailscale.com/download)** on both devices and sign in to both with the same account (Google, Microsoft or Apple). Tailscale's free personal plan covers up to 100 devices.
2. On the always-on device: Settings → **Связь устройств** (device linking) → tick **"Работать как сервер"** (work as a server).
3. Press **"Отправить в Избранное"** — a connection code like `http://100.x.x.x:8787#xxxx-xxxx-xxxx` is sent to your Telegram Saved Messages.
4. On the other device: copy the code from Saved Messages → Settings → device linking → the "Код подключения" (connection code) field → **"Подключить"** (connect).

After that the devices sync both logs and the people list: add someone on the phone and the PC starts watching them too; remove them on one and they're removed on the other. Traffic stays inside the encrypted Tailscale network, nothing is exposed to the internet. Without Tailscale this only works within one Wi-Fi network.

Tips: on Windows, allow access in the firewall prompt the first time and turn off sleep; on Android keep the phone charging and don't dismiss the "Online Eye наблюдает" notification.

## 24/7 logging: Online Eye Server

**Most people don't need it.** If you have a PC or phone that is always on, just turn on "Work as a server" on it (section above).

The server is for when none of your devices is always on. **Online Eye Server** is a small Linux program (2–3 MB, ~10 MB RAM) that runs on a VPS or Raspberry Pi with its own Telegram session, logs around the clock and serves the log to the apps. The apps merge the server log with their own: gaps are filled, duplicates collapse.

| Where to run it | Cost | Notes |
|---|---|---|
| VPS (Hetzner, DigitalOcean, …) | ~$3–5/month | simplest and most reliable |
| Oracle Cloud Always Free / Google Cloud e2-micro | free | a card is needed to sign up |
| Raspberry Pi, NAS, mini PC at home | electricity | needs 24/7 internet at home |

### Docker (Linux, VPS, Raspberry Pi)

```bash
git clone <your repository> online-eye && cd online-eye/server
docker compose run --rm online-eye login    # API key, phone, code from Telegram, cloud password
docker compose up -d                        # start; restarts by itself after reboots
docker compose logs -f                      # connection code and who comes online — right in the log
```

### Without Docker (ready-made file from Releases)

```bash
chmod +x online-eye-server-linux-x86_64     # or -linux-arm64 for Raspberry Pi / ARM
./online-eye-server-linux-x86_64            # asks you to sign in to Telegram on first launch
```

On start the server prints a **connection code** like `http://IP:8787#token` for every address of the machine (Tailscale, local network, internet). For autostart on Linux use `server/online-eye.service` (systemd, instructions inside the file).

### Connect the app

Settings → **Связь устройств** (device linking) → paste the connection code into "Код подключения" (or type the address and token by hand) → **"Подключить"**. The app sends its people list to the server and pulls new records every ~45 seconds (and each time it opens).

Server commands: `run` (default), `login`, `token`, `add @username`, `list`. Environment variables: `OE_DATA` (data folder, `./data` by default), `OE_PORT` (8787), `OE_INTERVAL_MS` (starting poll interval, then it adapts by itself), `OE_TOKEN`, `OE_LANG` (`ru` or `en`; the system language by default), `TG_API_ID`, `TG_API_HASH`.

### Cloudflare: what it can and can't do

- **You can't run the tracking on Cloudflare itself for free.** Workers only run on request and can't keep a permanent connection to Telegram. Cloudflare Containers exist, but need the paid Workers plan (from $5/month) plus runtime charges, and a container "sleeps" without requests — running it 24/7 costs more than a regular VPS.
- **Cloudflare Tunnel (free) is great for exposing the server, though.** Run Online Eye Server at home (Raspberry Pi, old laptop, NAS) and the tunnel gives it an HTTPS address like `https://oe.your-domain.com` — no public IP, no port forwarding, encrypted. Your phone connects to it from anywhere.

Setting up the tunnel:

1. Add your domain to Cloudflare (free account; a domain costs ~$1–10/year).
2. Zero Trust → Networks → Tunnels → **Create a tunnel** → type *Cloudflared*, copy the token.
3. In the tunnel add a *Public hostname*: `oe.your-domain.com` → service `http://online-eye:8787` (Docker) or `http://localhost:8787` (no Docker).
4. Docker: put the token into `server/.env` as `TUNNEL_TOKEN=...` and run `docker compose --profile tunnel up -d`. Without Docker: `cloudflared service install <token>`.
5. In the app enter the address `https://oe.your-domain.com` and the Online Eye token.

To try it without a domain, use a "quick tunnel": `cloudflared tunnel --url http://localhost:8787` gives a temporary `https://….trycloudflare.com` address (it changes on every restart — for permanent use you need your own domain).

**Security.** The API is protected by a token, but over plain `http://` it travels unencrypted. If the server is reachable from the internet, put HTTPS in front of it (e.g. [Caddy](https://caddyserver.com): one line `my-domain.com { reverse_proxy localhost:8787 }`) or connect over [Tailscale](https://tailscale.com)/WireGuard. The `data/` folder contains the Telegram session — never share it. In Telegram's "Active sessions" the server appears as **Online Eye · Server**.

## Where the data lives

- Windows: `%APPDATA%\com.onlineeye.app\`
- Android: the app's internal storage

`session.json` is the access key to your account. **Never share it.** Logs are in `accounts/<your id>/logs/*.jsonl` (one line = one event: `on` / `off` / `seen` / `hidden`, time in ms). Discord: people and logs are in the `discord/` folder, the bot token is in `config.json`.

## Building from source

Stack: [Tauri 2](https://tauri.app) (Rust + system WebView), Telegram client — [grammers](https://codeberg.org/Lonami/grammers), UI — plain HTML/CSS/JS, no frameworks.

You need (for building only): Rust (stable), Node.js 20+, on Windows — Visual Studio Build Tools (C++). For Android also: JDK 17, Android SDK + NDK, `rustup target add aarch64-linux-android armv7-linux-androideabi`.

```powershell
npm install
npm run dev            # development mode
npm run build          # Windows: exe + installer → src-tauri/target/release/bundle/nsis/
npm run android:build  # Android APK (Linux/macOS, or Windows in Developer Mode)
powershell -ExecutionPolicy Bypass -File scripts/build-android.ps1  # Android APK on Windows without Developer Mode → dist/
```

To bake an API key into the build, set the `TG_API_ID` and `TG_API_HASH` environment variables before building.

To sign the APK, create `src-tauri/gen/android/keystore.properties` (the file and the key are never committed):

```properties
storeFile=C:/path/to/online-eye.jks
password=your_password
keyAlias=onlineeye
```

You can preview the UI without Tauri: `python -m http.server -d ui` → open the page — test data from `ui/mock.js` is used (add `?discord` to the URL to see Discord with a connected bot).

### Automatic GitHub releases

`.github/workflows/release.yml` builds the Windows installer, the portable exe, the APK and the Linux server when you push a tag:

```powershell
git tag v1.6.0
git push origin v1.6.0
```

Repository secrets (Settings → Secrets → Actions), all optional:

| Secret | Purpose |
|--------|---------|
| `TG_API_ID`, `TG_API_HASH` | bake in the API key — users won't have to enter their own |
| `ANDROID_KEYSTORE` | the keystore in base64 (`[Convert]::ToBase64String([IO.File]::ReadAllBytes("online-eye.jks"))`) |
| `ANDROID_KEYSTORE_PASSWORD`, `ANDROID_KEY_ALIAS` | key password and alias |

Without a keystore the APK is signed with a throwaway key — it installs, but won't update over an older version.

## License

MIT
