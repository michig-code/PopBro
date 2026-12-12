<div align="center">

<img src="docs/logo.svg" alt="PopBro Logo" width="120" />

# PopBro

**Der Browser, der nur dir gehört – privat, verschlüsselt und federleicht.**

Ein komplett eigener Browser im Liquid-Glass-Look, inspiriert von Pop!_OS / COSMIC.
Gebaut mit Rust, Tauri und einer handgeschriebenen Web-Oberfläche.

![Plattform](https://img.shields.io/badge/Windows-10%20%7C%2011-0078D4?logo=windows&logoColor=white)
![Android](https://img.shields.io/badge/Android-APK-3DDC84?logo=android&logoColor=white)
![Tauri](https://img.shields.io/badge/Tauri-2-FFC131?logo=tauri&logoColor=white)
![Rust](https://img.shields.io/badge/Rust-core-DEA584?logo=rust&logoColor=black)
![Version](https://img.shields.io/badge/version-0.1.0-7c5cff)

<img src="docs/screenshots/start.jpg" alt="PopBro Startseite" width="860" />

</div>

---

## ✨ Highlights

| | |
|---|---|
| 🫧 **Liquid-Glass-Design** | Durchscheinende Glasflächen, mehrere wählbare Designs, animiertes Onboarding mit fliegenden Blasen. |
| 🏝️ **Dynamic Island** | Oben in der Leiste: zeigt bei Hover Tracker, RAM, Verschlüsselung, Downloads und mehr – und fragt z. B. „Passwort speichern?“. |
| 🔐 **Alles verschlüsselt** | Verlauf, Lesezeichen, Logins und Cookies liegen verschlüsselt auf der Platte (AES-GCM + Argon2id). Lesbar nur mit deinem Browser-Passwort oder PIN. |
| 🛡️ **Tracker- & Script-Schutz** | Eingebauter Tracker-Blocker und ein Script-Wächter, der Seiten prüft, *bevor* sie laden. Pro Seite abschaltbar. |
| 🕶️ **Private Fenster** | HTTPS-only, DNS-over-HTTPS, optional Tor oder eigener Proxy/VPN. Nichts wird gespeichert. |
| 🤖 **KI, wenn du willst** | Claude, OpenAI, Gemini, Ollama & Co. mit eigenen Schlüsseln (verschlüsselt) oder Web-Login. Zusammenfassen, Seitenleisten-Chat, Antworten in der Adressleiste, Spracheingabe. |
| 🧩 **Tabs, wie man sie will** | Tab-Gruppen per Drag & Drop, Split-View am Fensterrand, Schlafmodus und Leistungs-Limiter für RAM/CPU/FPS. |
| 🛠️ **Eigene DevTools** | Elemente, Konsole, Netzwerk, Speicher – gebaut auf dem Chrome DevTools Protocol, im PopBro-Look. |

## 🖼️ Ein Blick hinein

<table>
<tr>
<td width="50%"><img src="docs/screenshots/island.jpg" alt="Dynamic Island" /><br/><sub><b>Dynamic Island</b> mit Live-Infos zur Seite</sub></td>
<td width="50%"><img src="docs/screenshots/shield.jpg" alt="Tracker-Schutz" /><br/><sub><b>Schutzschild</b> – Tracker und Skripte pro Seite im Blick</sub></td>
</tr>
<tr>
<td><img src="docs/screenshots/split.jpg" alt="Split-View" /><br/><sub><b>Split-View</b> – Tab an den Rand ziehen</sub></td>
<td><img src="docs/screenshots/private.jpg" alt="Privates Fenster mit Tor" /><br/><sub><b>Privates Fenster</b> mit Tor, HTTPS-only und DoH</sub></td>
</tr>
<tr>
<td><img src="docs/screenshots/lock.jpg" alt="Sperrbildschirm" /><br/><sub><b>Verschlüsselter Tresor</b> – Passwort oder PIN zum Entsperren</sub></td>
<td><img src="docs/screenshots/ai.jpg" alt="KI-Assistent" /><br/><sub><b>KI-Assistent</b> mit API-Schlüssel oder Web-Login</sub></td>
</tr>
<tr>
<td><img src="docs/screenshots/devtools.jpg" alt="DevTools" /><br/><sub><b>Eigene DevTools</b></sub></td>
<td><img src="docs/screenshots/downloads.jpg" alt="Downloads" /><br/><sub><b>Download-Manager</b> direkt in der Leiste</sub></td>
</tr>
<tr>
<td><img src="docs/screenshots/perf.jpg" alt="Leistung" /><br/><sub><b>Leistungs-Limiter</b> für Tabs im Hintergrund</sub></td>
<td><img src="docs/screenshots/settings.jpg" alt="Einstellungen" /><br/><sub><b>Einstellungen</b> für Datenschutz & Sicherheit</sub></td>
</tr>
</table>

## 🚀 Funktionen im Detail

**Oberfläche**
- Alle Toolbar-Symbole sitzen gemeinsam auf einer gläsernen „Insel“, Fenster-Buttons in einer eigenen Blase.
- Mehrere Designs, umschaltbar im ☰-Menü; anpassbare Startseite mit Schnellzugriffen.
- Lesemodus (`F9`), eigene Fehlerseiten mit Minispiel *Signal Hop*, Weltsprachen-Unterstützung.

**Privatsphäre & Sicherheit**
- Verschlüsselter Tresor für Verlauf, Logins, Einstellungen und Browserprofil.
- Passwort-Manager mit Speichern-Abfrage in der Dynamic Island und Autofill-Liste.
- Seitenberechtigungen, Site-Info, Cookie-Abfrage in privaten Fenstern.
- Import aus Chrome, Edge, Firefox, Opera GX & Co. (Lesezeichen, Verlauf, Cookies, Passwörter per CSV).

**Produktivität**
- Tab-Gruppen, Lesezeichen als Glas-Blasen unter der Adressleiste, Split-View.
- Eigener Download-Manager, Seiten-Screenshot, Chrome-Erweiterungen über das Puzzle-Symbol.
- KI-Spracheingabe (`Strg+Leertaste`) auf Windows.

**Installer**
- Eine einzige `.exe`: **Installieren**, **Deinstallieren** oder **Portable starten** (legt einen lokalen Datenordner an, keine Registry-Einträge).

## 📱 Android

Es gibt eine eigene Android-App (`mobile/`) mit echten WebViews pro Tab, PIN-Tresor (Android Keystore), Tracker-Blocker und Script-Schutz. Die Oberfläche (Deutsch/Englisch) hat die Insel unten am Daumen. Erweiterungen, Tor und Chrome-Import gibt es dort nicht.

## 🔧 Selbst bauen

```bash
git clone https://github.com/michig-code/popbro
cd popbro
npm install
npm run build
```

Den Installer findest du danach unter `src-tauri/target/release/bundle/nsis/`. Voraussetzungen, Cross-Build von Linux, GitHub Actions und der Android-Build stehen in **[BUILD.md](BUILD.md)**.

## 🧱 Technik

| Bereich | Stack |
|---|---|
| Kern | Rust, [Tauri 2](https://tauri.app) |
| Web-Engine | WebView2 (Windows), Android WebView |
| Oberfläche | HTML, CSS, JavaScript – ohne Framework |
| Krypto | AES-GCM, Argon2id, Windows DPAPI / Android Keystore |
| Android | Kotlin-Plugin für Tab-WebViews |
| CI | GitHub Actions (Windows-Installer, signierte APK mit Emulator-Test) |

```
src/          Desktop-Oberfläche (HTML/CSS/JS)
src-tauri/    Rust-Kern, Tresor, Blocker, KI, DevTools, Installer
mobile/       Android-App (Tauri + Kotlin-Plugin)
scripts/      Build-Helfer
docs/         Logo und Screenshots
```

## 🗺️ Status

PopBro ist ein junges Projekt (v0.1.0) und wird aktiv entwickelt. Aktuell Windows zuerst, Android als Beta-APK. Fehler und Ideen gerne als Issue.

---

<div align="center">
<sub>Mit 🫧 gebaut. PopBro ist kein Produkt von System76 und nicht mit Pop!_OS verbunden – nur vom Look inspiriert.</sub>
</div>
