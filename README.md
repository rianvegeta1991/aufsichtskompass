# Aufsichtskompass

IT-Compliance und IT-Governance für deutsche Versicherungsunternehmen (Solvency II) – als
Wissensbasis, Analysewerkzeug, Frühwarnsystem und Lernplattform. Schwerpunkt: **DORA**.

**Seite:** https://rianvegeta1991.github.io/aufsichtskompass/

Private, nichtkommerzielle Anwendung. Keine Rechtsberatung. Rechtsverbindlich ist nur die
amtlich veröffentlichte Fassung.

## Was drin ist

- **Regelwerks-Bibliothek** mit 56 Katalogeinträgen – Gesetze, Verordnungen, Rundschreiben,
  Leitlinien, Normen und Frameworks, jeweils mit Typ, Herausgeber, Verbindlichkeit, Status,
  Darstellungsmodus, Tiefe und Prüfstatus.
- **Originaltext-Viewer** für 32 Regelwerke: DORA (deutsch und englisch), die zwölf
  Level-2-Rechtsakte (RTS/ITS), NIS2, DSGVO, Solvency II (Richtlinie und Delegierte
  Verordnung), AI Act, Cyber Resilience Act, Data Act, dazu VAG, BSIG, BDSG vollständig
  und HGB und AO als IT-relevanter Auszug – und von der BaFin die **MaGo für SII-VU**
  (Rundschreiben 09/2025 (VA), adressierbar je Randziffer: `rz/31`), die **MaGo für
  kleine VU** (Rundschreiben 01/2020 (VA)) sowie die
  **FAQs zu DORA** (45 Fragen) und **NIST SP 800-53 Rev. 5** (1.196 Controls, englisch) sowie die Änderungsakte zum AI Act (KI-Omnibus 2026/1744) und zu Solvency II (Richtlinie 2025/2, Delegierte Verordnung 2026/269).
  Dazu 24 Werke als eigene Zusammenfassung. Die aktuellen Zahlen stehen in der App unter
  „Quellen & Betrieb“. Unvollständige, überholte oder nicht mehr angewandte Werke tragen dort,
  wo man liest und zitiert, eine Warnung.
- **Startseite nach Aufgaben** (Vorfall melden, Vertrag prüfen, Fundstelle suchen …) mit den
  nächsten **Terminen** und allem, was seit dem letzten Besuch neu ist.
- **Fundstellensuche**: „Art. 28 Abs. 4 DORA“, „§ 32 VAG“ oder „MaGo Rz. 31“ führt direkt hin.
- **Wöchentlicher Abgleich** der Regelwerkstexte mit den Quellen, mit Bremse gegen Textverlust.
  Gliederungsbaum, Deep-Link auf jeden Absatz bzw. Paragrafen, Glossar aus den
  Begriffsbestimmungen, Zitat-Export mit Quellenangabe, Lesezeichen und Notizen.
- **Volltextsuche** über alle Fundstellen (BM25, deutsche Stammbildung), clientseitig.
- **Zusammenhänge**: Mapping-Matrix, Heatmap Thema × Regelwerk, Meldepflichten-Matrix
  (DORA / BSIG / DSGVO), Rollen- und Three-Lines-Sicht, Netzwerkgraph –
  jeweils mit CSV-Export. Dazu rund 6.700 Verweise, die das Werkzeug aus dem Wortlaut der
  Texte selbst gewonnen hat, jeder mit seiner Belegstelle.
- **Themenseiten** zu 22 Themen mit Zielbild, Fundstellen über alle Regelwerke hinweg,
  Prüfungsschwerpunkten und typischen Nachweisen.
- **Tägliches Screening** (der erste Lauf ab 06:30 Uhr, verspätete Läufe werden nachgeholt): 14 geprüfte Feeds von BaFin, BSI, CERT-Bund,
  EBA, ESMA, Kommission, GDV und anderen, Seitenüberwachung für EIOPA und ENISA,
  neue DORA-Rechtsakte über den SPARQL-Dienst. Jede Meldung nennt die Begriffe, die
  ihre Relevanz begründen; dazu Newsfeed und ein Protokoll jedes Laufs.
- **Lernbereich**: drei Lektionen mit Lernpfad, drei Quizzes mit sechs Fragearten,
  eine Fallstudie mit Entscheidungsbaum, 24 Karteikarten mit verteilter Wiederholung,
  Cheat Sheets und eine druckbare Teilnahmebestätigung. Jede Erläuterung verlinkt die
  Fundstelle; ändert sich dort der Text, meldet das Werkzeug die Stelle zur Überprüfung.
- **Versionierung**: jede Fassung bleibt unveränderlich liegen, mit SHA-256 je Fundstelle als
  Grundlage der Änderungserkennung.
- Hell und dunkel, WCAG 2.2 AA, offlinefähig als PWA.
- **Gehärtet**: Content-Security-Policy ohne Drittinhalte, Allowlist für alle Abrufe
  des Werkzeugs (Schutz vor SSRF), Export und Löschung der eigenen Daten, 81 Tests
  (Kernlogik zu 90 % abgedeckt). Einzelheiten in [SICHERHEIT.md](SICHERHEIT.md)
  und [BETRIEB.md](BETRIEB.md).
- **Auf dem Smartphone** ein eigenes Format: untere Navigationsleiste, Viewer mit den
  Reitern Text, Gliederung und Kontext, gestapelte Tabellen statt Querscrollen.

## Wie es gebaut ist

Zwei Teile, bewusst getrennt:

- **App** – statische Seite, Vanilla-ES-Module, kein Build und kein Node. Sie liest nur JSON
  aus `daten/` und speichert Eigenes (Lesezeichen, Notizen, Relevanz, Erscheinungsbild)
  ausschließlich im Browser.
- **Werkzeug** – Rust-Programm `kompass` unter `werkzeug/`. Es holt die Quellen, erkennt
  Änderungen, schreibt neue Fassungen und baut die Suchindizes.

```
cd werkzeug
cargo build --release
./target/release/kompass.exe abruf      # Quellen abrufen, Änderungen übernehmen
./target/release/kompass.exe pruefen    # Datenbestand prüfen
```

Alle fachlichen Inhalte liegen als Daten im Repository, nicht im Code: ein neues Regelwerk
braucht einen Eintrag in `daten/regelwerke.json` und `daten/quellen.json` – keinen Code-Patch.

## Quellen

Ausschließlich kostenlose, amtliche Quellen ohne Anmeldung:

| Quelle | Weg | Nutzung |
|---|---|---|
| EU-Recht | CELLAR des Amts für Veröffentlichungen (`publications.europa.eu/resource/celex/…`) | Weiterverwendung mit Quellenangabe (Beschluss 2011/833/EU) |
| Level-2-Rechtsakte | SPARQL-Dienst des Amts für Veröffentlichungen | wie oben |
| Deutsche Gesetze | gesetze-im-internet.de, XML-Fassung je Gesetz (ZIP) | amtliche Werke, § 5 UrhG |
| BaFin-Veröffentlichungen | bafin.de, HTML-Fassung je Veröffentlichung | Nutzungsbedingungen der BaFin: Wiedergabe unverändert und mit Quellenangabe („© Bundesanstalt für Finanzdienstleistungsaufsicht / www.bafin.de") |
| NIST SP 800-53 | OSCAL-Katalog, den NIST im Repository `usnistgov/oscal-content` pflegt | Werk der US-Bundesregierung, in den USA gemeinfrei; Quellenangabe |

Wo kein Volltext zulässig ist, stehen eigene Zusammenfassungen – in eigenen Worten, mit
Bezugsfassung, Herkunft, Prüfstatus und Verweis auf die Bezugsquelle. Enthalten sind
**ISO/IEC 27001:2022** (Klauseln 4–10 und alle 93 Annex-A-Controls), **ISO/IEC 27002**
(93 Controls), 27005, 27017, 27018 und 22301, **COBIT 2019** (40 Objectives), **ITIL 4**
(34 Practices), **BSI C5**, die **GDV-Verhaltensregeln**, **CSA CCM v4**, **NIST CSF 2.0**,
**COSO**, **IDW PS 330/860/951**, **ISAE 3402**, die **GoBD**, **MaRisk** (Rundschreiben
06/2026), die beiden **BaFin-Mitteilungen** zu DORA, die **EIOPA-Leitlinien** zu
Governance und Cloud sowie **TIBER-DE**. Sie laufen durch dieselbe Maschinerie
wie die Originaltexte und sind deshalb genauso durchsuchbar, verlinkbar und in den
Matrizen verankert. Jede Fundstelle trägt den Hinweis, dass hier nicht der Originaltext
steht; die Kennungen der kostenpflichtigen Werke sind noch gegen die Norm abzugleichen.

## Stand

**Alle Phasen des Auftrags sind abgearbeitet** – Phase 1 (Fundament), 2 (EU-Recht über
CELLAR), 2b (deutsche Gesetze), 2c (BaFin), 3 (eigene Zusammenfassungen), 4 (Themenseiten,
Beziehungen, Matrizen), 5 (tägliches Screening), 6 (Versionierung und Änderungserkennung,
Diff-Ansicht offen), 7 (Lernbereich) und 8 (Härtung nach ASVS Level 2).

Offen bleiben: Von den 24 Zusammenfassungen sind sieben am Original abgeglichen (GoBD, NIST CSF,
GDV, ISAE 3402, IDW PS 860, CSA CCM und – Katalog 2026 – BSI C5). Bei ISO, COBIT, ITIL, COSO und
zwei IDW-Standards sind nur Ausgabe, Aufbau und Titel geprüft, die Inhalte stehen im
kostenpflichtigen Original und tragen „ungeprüft“. Kein Abgleich ersetzt die Durchsicht durch
einen Menschen. MaRisk und die BaFin-Mitteilungen gibt es nur als PDF. Solvency II und der AI Act liegen konsolidiert
vor; konsolidierte Fassungen dienen der Dokumentation und sind nicht rechtsverbindlich.
Außerdem offen: ein regelmäßiger `cargo audit`, die Diff-Ansicht sowie XLSX- und PDF-Export. Der Ausbaustand steht auch
in der App unter „Quellen & Betrieb“.
