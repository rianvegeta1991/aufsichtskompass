# Betrieb

Was im Alltag zu tun ist, was von allein läuft, und wie man etwas zurückholt.
Stand: 01.10.2026 (v1.8). Sicherheitsfragen stehen in `SICHERHEIT.md`.

## Was von allein läuft

| Wann | Was | Wo |
|---|---|---|
| täglich 06:30 Europe/Berlin | Screening: 14 Feeds, 2 überwachte Seiten, neue Level-2-Rechtsakte über den SPARQL-Dienst; committet die Daten und stößt die Veröffentlichung an | `.github/workflows/screening.yml` |
| einmal je Kalenderwoche (Start montags, Nachholer mittwochs und freitags) | Abruf aller Regelwerkstexte, neue Fassungen übernehmen, Ableitungen neu bauen, Bestand prüfen; committet und stößt die Veröffentlichung an | `.github/workflows/abruf.yml` |
| bei jedem Push auf `main` | Veröffentlichung der Seite (ca. 20 Sekunden) | `.github/workflows/pages.yml` |
| bei jedem Push und jedem Pull Request | Lints, 107 Tests, `kompass pruefen` über den ganzen Datenbestand | `.github/workflows/pruefung.yml` |

Der Cron von GitHub läuft in UTC **und kommt bei Last oft Stunden zu spät** (Dezember 2026:
11 bis 22 Uhr UTC statt 05:30). Der Auftrag feuert deshalb fünfmal am Tag (04:30, 05:30,
08:30, 12:30, 17:30 UTC); das Werkzeug arbeitet mit `--nur-um 06:30` nur, wenn es in Berlin
mindestens 06:30 ist und für den heutigen Tag noch kein Lauf protokolliert ist. So bleibt es
bei einem Lauf pro Tag, und ein verspäteter Lauf wird nachgeholt.

**Gesundheitsprüfung:** Ein grüner Lauf heißt nicht, dass gearbeitet wurde. Die letzten
Läufe stehen in `daten/screening-laeufe.json`; liegt der neueste Start mehr als zwei Tage
zurück, stimmt etwas nicht. Die App warnt ab 36 Stunden auf der Startseite und bei den Meldungen.

**Wichtig:** Ein Commit mit dem Standard-Token löst keine weiteren Aufträge aus
(GitHub verhindert so Endlosschleifen). Darum stoßen `screening.yml` und `abruf.yml`
die Veröffentlichung selbst an (`gh workflow run pages.yml`). Ohne diesen Schritt
lägen die Daten im Repository, wären aber nicht online.

Beide Aufträge teilen sich die Gruppe `daten-schreiben` und laufen nie gleichzeitig, weil
beide nach `daten/` schreiben und auf `main` pushen.

## Der wöchentliche Abruf

`abruf.yml` ruft `kompass abruf --wenn-faellig` auf. Gearbeitet wird, solange in der
laufenden Kalenderwoche (Montag bis Sonntag, Berliner Zeit) kein vollständiger Lauf ohne
Fehler in `daten/abruf-laeufe.json` steht. Ein Zeitfenster gibt es nicht. War eine Quelle
gestört, versucht es der nächste Start derselben Woche erneut.

**Hat er gearbeitet?** Jeder wirkliche Lauf hinterlässt einen Eintrag im Protokoll und einen
Commit „Abruf …“, auch wenn sich nichts geändert hat. Ein Start ohne Arbeit schreibt
„Nicht gearbeitet“ in die Zusammenfassung des Laufs und committet nichts. Liegt der neueste
Eintrag mehr als neun Tage zurück, stimmt etwas nicht.

**Plausibilitätsbremse.** Ein Parserfehler soll nicht von selbst live gehen. Eine neue
Fassung wird **nicht** übernommen, sondern als „zu pruefen“ gemeldet, wenn gegenüber der
Vorfassung in einer Sprache

- mehr als 5 % der Fundstellen entfallen (und mindestens drei),
- der Text um mehr als 5 % schrumpft,
- die Sprachfassung ganz fehlt oder
- eine entfallene Fundstelle noch in Themenzuordnung, Beziehungen, Meldepflichten oder
  Rollen gebraucht wird.

Zum Vergleich: Die Novellen von BSIG und BDSG im Dezember 2026 strichen 0,4 % und 0,7 % der
Fundstellen, und der Text wuchs. Die Bremse gilt auch für `--erzwingen` und für die eigenen
Zusammenfassungen.

### Wenn der Lauf rot ist

Die Zusammenfassung des Laufs nennt jedes betroffene Regelwerk mit Grund. Alles andere ist
trotzdem übernommen.

| Meldung | Was zu tun ist |
|---|---|
| **Fehler** (Quelle nicht erreichbar) | Abwarten, der nächste Start holt nach. Bleibt es dabei, die Adresse in `quellen.json` prüfen. |
| **zu pruefen**: Fundstellen entfallen, Text schrumpft | Quelle im Browser ansehen. Ist die Kürzung echt: Auftrag „Abruf“ von Hand starten, mit der Id des Regelwerks und dem Haken „Angehaltene Fassung übernehmen“ – oder lokal `kompass abruf --rw <id> --trotz-bremse`. Ist es der Parser: erst ihn korrigieren. |
| **zu pruefen**: Fundstelle wird redaktionell noch gebraucht | Nur lokal lösbar, weil die redaktionelle Datei mit geändert werden muss: `kompass abruf --rw <id> --trotz-bremse`, Zuordnungen anpassen, `kompass pruefen`, pushen. |
| **Lauf verworfen** | `kompass pruefen` ist durchgefallen; übernommen wurde nur das Protokoll. Der Befund steht im Schritt „Ableiten und pruefen“. Beheben, dann den Auftrag von Hand starten. |

`--trotz-bremse` verlangt immer ein benanntes Regelwerk.

Hat sich ein **Parser** geändert, danach `kompass abruf --rw <id> --erzwingen` laufen lassen
und den Bestand mit einchecken. Sonst hält der nächste Lauf den anders zerlegten Text für
eine neue Fassung, die es bei der Quelle nie gab.

### Aufbau von `daten/abruf-laeufe.json`

```json
{
  "regelwerke": {
    "vag":  { "status": "unveraendert", "bestaetigt": "2027-01-11T02:10:05Z" },
    "bdsg": { "status": "zu pruefen", "bestaetigt": "2027-01-04T02:10:05Z", "grund": "30 von 329 Fundstellen entfallen …" }
  },
  "laeufe": [
    {
      "start": "2027-01-11T02:10:05Z", "ende": "2027-01-11T02:10:21Z",
      "ausloeser": "schedule", "umfang": "alle", "ergebnis": "zu pruefen",
      "geprueft": 31, "geaendert": 1, "zu_pruefen": 1, "fehler": 0,
      "regelwerke": [
        { "regelwerk": "vag", "status": "unveraendert" },
        { "regelwerk": "bsig", "status": "geaendert", "fassung": "2027-01-08", "geaendert": 2 },
        { "regelwerk": "bdsg", "status": "zu pruefen", "grund": "30 von 329 Fundstellen entfallen …" }
      ]
    }
  ]
}
```

- `laeufe`: neuester zuerst, höchstens 30. `umfang` ist `alle` oder die Id bei `--rw`;
  `ausloeser` ist `schedule`, `workflow_dispatch` oder `von Hand`.
- `ergebnis`: `ok`, `zu pruefen` oder `Fehler` (der schlechteste Status gewinnt).
  `verworfen` (Text) steht nur da, wenn die Schlussprüfung den Lauf verworfen hat.
- `geprueft` zählt erreichte Quellen, also alle außer `Fehler`.
- `status` je Regelwerk: `unveraendert`, `geaendert` (auch Erstaufnahme), `neu erzeugt`
  (`--erzwingen`), `zu pruefen`, `Fehler`. `neu`/`geaendert`/`entfallen` zählen Fundstellen
  und fehlen bei null; `grund` steht nur bei `zu pruefen` und `Fehler`.
- `regelwerke.<id>.bestaetigt` ist der letzte Zeitpunkt, zu dem der Bestand nachweislich der
  Quelle entsprach. Bei Ausfall und Bremse bleibt er stehen – **das ist das Feld für eine
  Altersanzeige**. Fehlt es, gab es noch keinen gelungenen Abruf seit Einführung des Protokolls.

Das Feld `abgerufen` in `fassungen.json` bleibt dagegen der Zeitpunkt, zu dem die Fassung in
den Bestand kam. Wiederholte Läufe schreiben weder dort noch in `bestand.json`,
`suchindex.json`, `verweise.json` oder `pruefstand.json` bloß neue Uhrzeiten.

## Von Hand arbeiten

```bash
cd werkzeug
cargo build --release
./target/release/kompass pruefen              # Datenbestand prüfen (tut nichts weh)
./target/release/kompass abruf                # alle Quellen abrufen
./target/release/kompass abruf --rw vag       # nur ein Regelwerk
./target/release/kompass abruf --rw vag --erzwingen   # vorhandene Fassung neu erzeugen
./target/release/kompass abruf --rw vag --trotz-bremse   # angehaltene Fassung nach Durchsicht übernehmen
./target/release/kompass abruf-bericht        # letzten Abruf aus dem Protokoll zeigen
./target/release/kompass zusammenfassungen    # eigene Zusammenfassungen übernehmen
./target/release/kompass index                # Suchindizes und Verweise neu bauen
./target/release/kompass screening            # Screening sofort, ohne Zeitfenster
./target/release/kompass lernstand            # Lerninhalte gegen den Bestand prüfen
./target/release/kompass lernstand --bestaetigen
```

Alle Befehle nehmen `--daten <pfad>`; ohne Angabe wird `daten` bzw. `../daten`
gesucht. Lokal ansehen lässt sich die Seite mit `serve.ps1` (Port 8798).

## Nach einer Änderung

1. `cargo clippy --all-targets -- -D warnings` und `cargo test` im Ordner `werkzeug`.
2. `kompass pruefen` – muss „Pruefung ohne Befund“ melden.
3. Bei Änderungen an Dateien, die der Service Worker vorhält: `CACHE` in `sw.js`
   hochzählen (`aufsichtskompass-vN`), sonst bekommen Wiederkehrer die alte Fassung.
4. `APP_VERSION` in `js/app.js` erhöhen.
5. Push nach `main`; der Deploy läuft an. Prüfen lässt sich das Ergebnis am
   schnellsten so:

```bash
curl -s https://rianvegeta1991.github.io/aufsichtskompass/js/app.js | grep APP_VERSION
```

Der Browser hält Dateien von GitHub Pages bis zu zehn Minuten (`max-age=600`).
Wer gleich nachsehen will, lädt mit `fetch(url, {cache:'reload'})` oder hart neu.

## Datenhaltung und Sicherung

Es gibt **keine Datenbank**. Alles liegt als JSON im Repository, und damit ist das
Repository die Sicherung – mit Verlauf, nicht nur mit Stand:

- `daten/rw/<id>/<fassung>/` – jede übernommene Fassung, **unveränderlich**.
  Nichts darin wird je überschrieben; eine neue Fassung bekommt einen neuen Ordner.
- `daten/rw/<id>/fassungen.json` – Versionsregister mit Hash, ETag, Abrufzeit.
- `daten/aenderungen.json` – Protokoll, welche Fundstellen neu, geändert oder
  entfallen sind.
- `daten/news/<jahr>-<monat>.json`, `daten/screening-laeufe.json`,
  `daten/abruf-laeufe.json` – Meldungen und Laufprotokolle.
- `daten/screening-stand.json` – ETags und Hashes der Quellen. Darf verlorengehen:
  der nächste Lauf holt dann einmal alles neu.

**Zweite Kopie:** Wer sich nicht auf GitHub allein verlassen will, legt einen
Spiegel an (`git clone --mirror` und regelmäßig `git remote update`) – damit liegt
der gesamte Verlauf auch außerhalb.

### Etwas zurückholen

| Fall | Weg |
|---|---|
| Eine Fassung versehentlich überschrieben | `git checkout <commit> -- daten/rw/<id>/<fassung>` – die alten Dateien stehen im Verlauf. |
| Ein Screening-Lauf hat Unsinn eingesammelt | Commit des Laufs zurücknehmen (`git revert <commit>`), danach `daten/screening-stand.json` prüfen: steht dort schon der neue ETag, holt der nächste Lauf die Quelle nicht erneut – dann den betroffenen Eintrag dort entfernen. |
| Index oder Verweise kaputt | `kompass index` baut beide neu; sie sind abgeleitet und jederzeit wiederherstellbar. |
| Parser korrigiert, Bestand soll nachziehen | `kompass abruf --rw <id> --erzwingen` – schreibt die **vorhandene** Fassung neu und erfindet keine, die es bei der Quelle nie gab. |
| Seite online veraltet, Repository aktuell | `gh workflow run pages.yml`. Erst prüfen: `git rev-list --left-right --count main...origin/main` (0/0 = alles gepusht), dann die Version der Pages-URL gegen `raw.githubusercontent.com` vergleichen. |

### Was der Nutzer auf seinem Gerät hat

Lesezeichen, Notizen, Relevanz-Einstufungen, Lernfortschritt und das
Erscheinungsbild liegen im `localStorage` – sie sind **nicht** Teil der Sicherung
und nicht wiederherstellbar, wenn jemand seinen Browserspeicher leert. Unter
„Lesezeichen & Notizen“ gibt es deshalb einen Export als JSON (und einen
Löschknopf, siehe `SICHERHEIT.md`).

## Wenn etwas klemmt

- **Eine Quelle liefert nichts mehr:** Das Protokoll des Laufs nennt Status und
  Grund je Quelle (in der App unter „Screening“). Bei „Host steht nicht in
  quellen.json“ fehlt der Eintrag unter `erlaubte_hosts` – das ist Absicht, siehe
  `SICHERHEIT.md`.
- **Parser bricht ab („nur N Fundstellen geparst“):** Die Quelle hat ihren Aufbau
  geändert. Der Bestand bleibt unberührt – erst den Parser nachziehen, dann
  abrufen. Nichts erzwingen, solange die Zahl nicht stimmt.
- **Deploy bleibt hängen:** `gh run list`, dann `gh api repos/OWNER/REPO/pages/builds`
  (Dauer 0 = nie gestartet). Die Statusseite von GitHub meldet solche
  Warteschlangen-Hänger nicht.
- **Suche findet nichts Neues:** Die Indizes sind abgeleitet; `kompass index` neu
  bauen und prüfen, ob `daten/suchindex.json` die Datei des Regelwerks führt.
