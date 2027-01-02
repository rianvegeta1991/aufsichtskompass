# Aufsichtskompass

Web-App zu **IT-Compliance und IT-Governance für deutsche Versicherungsunternehmen** (Solvency II):
Regelwerks-Bibliothek mit Originaltext-Viewer, Interdependenzen, tägliches Screening und Lernbereich.
Schwerpunkt ist **DORA**. **Deutsch ist die Quellsprache** (Code, Kommentare, Commits, Oberfläche);
zweisprachig sind nur die *Inhalte* dort, wo die Quelle sie liefert (EU-Recht DE/EN).

Der vollständige Auftrag steht in `C:\Users\Bastian\Downloads\prompt_it-compliance-app.md`
(Abschnitte 1–12, Phasenplan mit Abnahmekriterien). Er ist die Messlatte für alles Weitere.

## Live

- **Seite:** https://rianvegeta1991.github.io/aufsichtskompass/
- **Repo:** https://github.com/rianvegeta1991/aufsichtskompass
- Deploy = `git push origin main` → Workflow `.github/workflows/pages.yml` stellt den Ordner
  1:1 über GitHub Actions online (nicht „Deploy from a branch"). Von Hand: `gh workflow run pages.yml`.
- Lokal: `preview_start` mit dem Namen `aufsichtskompass` → Port **8798** (`serve.ps1`).

## Zwei Teile, die man nicht verwechseln darf

| Teil | Was | Wo |
|---|---|---|
| **App** | Statische PWA, reines Vanilla-ES-Modul-JS. Liest nur JSON. Kein Build, kein Node. | `index.html`, `js/`, `sw.js` |
| **Werkzeug** | Rust-Programm `kompass`. Holt Quellen, erkennt Änderungen, baut Suchindizes, schreibt JSON. | `werkzeug/` |

Die App **rechnet nichts aus, was sie nicht anzeigen muss**. Alles Fachliche steht als Daten in
`daten/` – ein neues oder geändertes Regelwerk darf **nie** einen Code-Patch erfordern, nur einen
Eintrag in `daten/regelwerke.json` bzw. `daten/quellen.json` und einen Lauf des Werkzeugs.

## Befehle

```
cd werkzeug
cargo build --release
./target/release/kompass.exe abruf                 # alle aktiven Konnektoren
./target/release/kompass.exe abruf --rw dora       # nur ein Regelwerk
./target/release/kompass.exe abruf --erzwingen     # Dateien der aktuellen Fassung neu erzeugen
./target/release/kompass.exe index                 # nur Suchindizes + bestand.json
./target/release/kompass.exe pruefen               # Datenbestand auf Konsistenz prüfen
cargo test                                          # Parser- und Stammbildungs-Tests
```

**`--erzwingen` legt keine neue Fassung an**, sondern schreibt die vorhandene mit dem aktuellen
Parser neu. Das ist der Weg für Parserkorrekturen – eine Fassung, die es bei der Quelle nie gab,
darf nicht entstehen. Ohne den Schalter entscheidet der Vergleich aus ETag und SHA-256 über
Text und Fundstellen, ob eine neue Fassung übernommen wird.

## Daten (`daten/`)

| Datei | Inhalt |
|---|---|
| `regelwerke.json` | Redaktioneller Katalog: 56 Einträge mit Typ, Herausgeber, Verbindlichkeit, Status, Darstellungsmodus, Tiefe, Relevanz, Themen, `geprueft`-Flag |
| `quellen.json` | Konnektoren je Regelwerk samt **dokumentierter Nutzungsbedingung** und Kosten |
| `themen.json` | 22 Themen (IKS, IKT-Risikomanagement, Change Management …) |
| `fussnoten.json` | KAMaRisk-Hinweise **und** die Liste der bewusst nicht aufgenommenen Regelwerke (VAIT, BAIT) |
| `bestand.json` | Vom Werkzeug erzeugt: welches Regelwerk hat Volltext, in welcher Fassung und Sprache |
| `suchindex.json` | Verzeichnis der Indexdateien |
| `aenderungen.json` | Protokoll übernommener Fassungen mit neu/geändert/entfallen je Fundstelle |
| `rw/<id>/fassungen.json` | Versionsregister: Stand, Abrufzeit, ETag, Hash, gültig-bis |
| `rw/<id>/<fassung>/struktur.json` | Gliederungsbaum mit stabilen Kennungen und Deep-Link-Pfaden |
| `rw/<id>/<fassung>/text-<de\|en>.json` | Text je Fundstelle mit SHA-256 |
| `rw/<id>/<fassung>/index-<de\|en>.json` | Vorgebauter BM25-Index |

Fassungsordner sind **unveränderlich**. Eine neue Fassung kommt daneben, die alte bleibt (Archiv).

## Konnektoren

| Typ | Quelle | Stand |
|---|---|---|
| `cellar` | EU-Recht über `publications.europa.eu/resource/celex/<CELEX>` | umgesetzt |
| `gii` | deutsche Gesetze über `gesetze-im-internet.de/<kennung>/xml.zip` | umgesetzt |
| `bafin` | BaFin-Veröffentlichungen als HTML, Bauarten `rundschreiben` und `faq` | umgesetzt (Phase 2c) |
| `oscal` | OSCAL-Katalog als JSON (NIST SP 800-53 Rev. 5 über `raw.githubusercontent.com`) | umgesetzt (v1.12) |
| `bafin-pdf` | BaFin-Veröffentlichung nur als PDF (MaRisk, Aufsichtsmitteilung) | offen: PDF-Textextraktor fehlt |
| `rss` / `seite` | Feeds und Seitenüberwachung fürs Screening | umgesetzt (Phase 5) |

Alle Konnektoren holen nur ab und parsen; die Versionslogik liegt gemeinsam
in `uebernehmen()` in `main.rs` – Hash-Vergleich, neue Fassung, Änderungsereignis,
Indexbau. Ein weiterer Konnektor braucht deshalb nur Abruf und Parser.

### BaFin (`bafin`, Phase 2c)

- **Volltext ist zulässig** – das war die eigentliche Hürde, nicht die Technik. Die
  Nutzungsbedingungen der BaFin („Haftungsausschluss & Copyright", geprüft am
  01.10.2026) erlauben Speichern, Weitergeben und Vervielfältigen **mit deutlicher
  Quellenangabe**; amtliche Werke nach § 5 Absatz 2 UrhG dürfen nicht verändert werden.
  Deshalb trägt jede Fassung `bafin::HINWEIS` mit „© Bundesanstalt für
  Finanzdienstleistungsaufsicht / www.bafin.de". Einzelheiten in `SICHERHEIT.md`.
- **Unverändert heißt wörtlich unverändert.** Die Seiten setzen `abbr` mitten in den Satz
  („Versicherungsaufsichtsgesetz (<abbr>VAG</abbr>)"). Wer die Textstücke mit Leerzeichen
  verbindet, erhält „( VAG )" – also eine Veränderung. `reintext()` fügt deshalb **ohne**
  Trennzeichen zusammen. Nicht „aufräumen", das war ein Fehler und ist behoben.
- **Bauart `rundschreiben`**: Fliesstext in `div.l-article__content`, Gliederung aus
  `h2`/`h3`/`h4` („9.", „9.1", „9.1.1" → `nr/9.1.1`), **jede Fundstelle eine Randziffer**
  (`rz/31`, Beschriftung „Rz. 31") – genau so wird zitiert. Absätze ohne Randziffer
  („a) …") und `ul`-Listen gehören zur offenen Randziffer. MaGo: 256 Randziffern.
- **Bauart `faq`**: Frage ist ein `p` mit der Klasse `c-richtext-accordion__opener`,
  Antwort sind die Absätze danach bis zur nächsten Frage; `h2` sind die Themengruppen
  (`gr/1`), Fragen werden durchgezählt (`frage/33`). **Nicht** nach den
  schema.org-Auszeichnungen gehen, die man im Browser sieht – die setzt erst das Skript
  der Seite, im Quelltext stehen sie nicht.
- Die FAQ wird laufend fortgeschrieben und steht deshalb **zusätzlich** in der
  Seitenüberwachung des Screenings: der tägliche Lauf meldet eine Änderung, der Text
  kommt mit dem wöchentlichen Abruf. Die Seite nennt kein Datum, die Fassungskennung ist deshalb das
  Abrufdatum.
- Eine neue BaFin-Veröffentlichung braucht: Katalogeintrag, Konnektor mit `url` und
  `bauart`, den Host `www.bafin.de` steht schon in `erlaubte_hosts` – und die Prüfung,
  ob am Dokument ein **abweichender** Nutzungshinweis steht.

### NIST SP 800-53 (`oscal`, v1.12)

- Quelle ist der OSCAL-Katalog, den NIST selbst im Repository `usnistgov/oscal-content`
  pflegt (Host `raw.githubusercontent.com` steht in `erlaubte_hosts`). Gemeinfrei in den USA;
  ein Urheberrecht außerhalb der USA ist nicht ausgeschlossen (steht in `quellen.json`).
- Gliederung Familie (`fam/ac`) > Control (`c/ac-2`) > Erweiterung (`c/ac-2.1`); jede
  Fundstelle ist ein Control. Beschriftung `AC-2(1)` aus der Eigenschaft `label` **ohne**
  `class` (die mit `class` ist die Form mit führender Null).
- Die Platzhalter `{{ insert: param, … }}` werden als `[Zuweisung: …]` bzw. `[Auswahl: …]`
  ausgeschrieben, sonst sind die Sätze unlesbar. Die Bewertungsteile aus SP 800-53A bleiben
  draußen. Der Text bleibt **englisch**; die Suche nimmt deshalb für Regelwerke ohne Index in
  der gewählten Sprache den ersten vorhandenen (`laden()` in `js/suche.js`) – ohne das wäre
  NIST nie gefunden worden.
- Zurückgezogene Controls nennen ihr Ziel („Withdrawn – incorporated into …“).

### gesetze-im-internet.de (`gii`)

- Je Gesetz eine ZIP mit einer XML-Datei; der Server schickt `ETag` und `Last-Modified`.
- `<norm>` ist alles: das Gesetz, jede Gliederungseinheit und jeder Paragraf.
  Die `gliederungskennzahl` ist ein Schlüssel aus **Dreiergruppen**, ihre Länge gibt die
  Ebene an (3 = Teil, 6 = Kapitel, 9 = Abschnitt). Daraus baut der Parser den Baum.
- **Deutsche Gesetze nummerieren mit Wortformen**: „Erstes Buch", „Zweiter Abschnitt" –
  das Typwort kann vorn oder hinten stehen. Deshalb trägt jeder Knoten das Feld `bez`
  mit der Beschriftung der Quelle; Anzeige und Suchindex bevorzugen sie gegenüber
  „Art + Nummer" (sonst stünde dort „Abschnitt Zweiter").
- Pfade der Gliederungsknoten laufen über die Kennzahl (`gl/030010010`), weil „Erstes"
  weder eine brauchbare URL noch eine Nummer ist. Paragrafen: `par/23`, `par/23/abs/1a`.
- **Absatzmarken hier**: `(1)`, aber auch `(1a)`, `(12b)` – anders als im EU-Recht.
- `paragraphen` im Konnektor beschränkt auf einzelne Vorschriften (HGB, AO). Bei einem
  solchen Auszug entfernt `aufraeumen()` die leeren Gliederungsäste – sonst stünden beim
  HGB 92 Kapitel ohne Inhalt im Baum – und Anlagen bleiben außen vor.

## Interdependenzen (Phase 4)

**Zwei Sorten Beziehungen, streng getrennt** – das ist der Kern:

| Datei | Herkunft | Inhalt |
|---|---|---|
| `daten/beziehungen.json` | redaktionell, von Hand | Typ, **Begründung**, Quelle der Zuordnung, Konfidenz, Prüfstatus |
| `daten/verweise.json` | `kompass verweise` aus dem Wortlaut | rund 6.700 belegte Verweise, jeder mit seiner Textstelle. Nennt der Text einen Rechtsakt, den der Katalog nicht führt, entsteht **kein** Verweis (bis v1.19 zeigte er fälschlich ins eigene Regelwerk) |

Was sich aus dem Text ergibt, wird **belegt**, nicht bewertet: Der Extraktor erkennt
„Artikel 6 Absatz 1", „§ 23 Absatz 1" und „Artikel 6 der Verordnung (EU) 2022/2554",
ordnet den Rechtsakt über die CELEX-Nummern des Katalogs zu und übernimmt einen Verweis
**nur, wenn das Ziel im Bestand existiert**. Verweise ins Leere wären schlimmer als keine.
Fachliche Beziehungen (entspricht, konkretisiert, lex specialis, Spannungsfeld) kann kein
Muster finden – die stehen redaktionell daneben, jede mit Begründung.

Weitere redaktionelle Dateien: `themenzuordnung.json` (Fundstelle → Thema),
`meldepflichten.json` (DORA / BSIG / DSGVO nebeneinander, jede Angabe mit Fundstelle),
`rollen.json` (RACI und drei Verteidigungslinien).

**`kompass pruefen` prüft diese Dateien gegen den Bestand**: Jeder Pfad muss existieren,
jedes Thema und jeder Beziehungstyp bekannt sein, jede Beziehung eine Begründung tragen.
Ein Tippfehler in `par/29` fällt damit beim Lauf auf und nicht erst als leere Stelle in der App.

Darstellung: `#/matrizen` mit fünf Ansichten (Mapping-Matrix, Heatmap, Meldepflichten,
Rollen, Graph), jeweils mit CSV-Export; der frühere Zeitstrahl ist `#/termine`. **In jeder Zelle steht eine Zahl oder
ein Zeichen** – Farbe ist immer nur Zugabe. Die Heatmap stuft deshalb die Helligkeit eines
Farbtons statt einen Ampelverlauf zu nutzen, und die Matrixzellen tragen die Typzeichen
(`=`, `⊂`, `∩`, `>`, `≠`, `§`) neben der Zahl.

## Screening (Phase 5)

`kompass screening [--nur-um 06:30] [--ausloeser <text>]` – täglich über
`.github/workflows/screening.yml`, jederzeit auch von Hand.

- **14 Feeds**, alle am 30.09.2026 einzeln geprüft: BaFin (Rundschreiben, Aufsicht,
  Presse, Maßnahmen), BSI, CERT-Bund, CERT-EU, EBA, ESMA, Europäische Kommission,
  GDV, Cloud Security Alliance.
- **Seitenüberwachung** für EIOPA und ENISA: Die beiden bieten keinen auffindbaren
  Feed. Der Bereich `#main-content` bzw. `main` wird geholt, gehasht und verglichen.
  Liefert der Selektor zu wenig Text, wird **gewarnt statt überschrieben** – sonst
  meldete eine geänderte Seitenstruktur täglich eine „Änderung".
- **Neue Level-2-Rechtsakte** über den SPARQL-Dienst: Was auf DORA beruht und nicht
  im Katalog steht, wird als Vorschlag „In Bibliothek aufnehmen" gemeldet.
- **Bewertung** über `daten/taxonomie.json`: Begriffe mit Gewicht, Synonymen, Themen
  und Regelwerken; Treffer in der Überschrift zählen doppelt; Ausschlussbegriffe
  ziehen ab. Jede Meldung trägt die Begriffe mit, die gegriffen haben.
- **Zusammenfassung** extraktiv ohne Sprachmodell: Sätze nach Begriffsüberdeckung
  gewichtet, die besten zwei in Originalreihenfolge.

Drei Fallen, die beim Bauen aufgefallen sind und in den Tests festgehalten sind:

1. **Wortgrenzen**: „ITS" traf mitten in „bereits". Gesucht wird jetzt mit Wortgrenze
   am Anfang – Komposita wie „IKT-Risikomanagementrahmen" greifen weiter.
2. **Akronyme groß**: Das englische „its" traf die Abkürzung ITS. Kurze
   Großbuchstaben-Kürzel werden in der Schreibweise der Quelle gesucht.
3. **Eigene Schwelle je Quelle** (`mindestpunkte`): CERT-Bund liefert 250 Hinweise
   zu beliebiger Software. Ohne eigene Schwelle landeten alle im Feed; mit 22 nur
   noch das, was zusätzlich zum Aufsichtsthema passt.

Ablage: `daten/news/<jahr>-<monat>.json`, Verzeichnis `news/index.json`, Protokoll
`screening-laeufe.json`, Abrufgedächtnis `screening-stand.json`. Von fremden
Beiträgen werden nur Titel, Adresse, Datum und ein kurzer Auszug gespeichert.

**Ein Commit aus Actions löst keinen Deploy aus.** GitHub startet für Commits mit dem
Standard-Token bewusst keine weiteren Workflows (Schleifenschutz). Der Screening-Lauf
stößt `pages.yml` deshalb am Ende selbst an (`gh workflow run pages.yml`, Berechtigung
`actions: write`). Ohne diesen Schritt lägen die täglichen Daten im Repo, aber nicht
auf der Seite – genau so war es beim ersten Lauf.

**Zeitsteuerung (seit v1.13 nachholend):** GitHub-Cron läuft in UTC **und startet bei Last Stunden zu spät** –
im Dezember 2026 kamen die Läufe zwischen 11 und 22 Uhr UTC statt um 05:30. Das alte Fenster „06:30 ± 30 Minuten“
traf dann nie mehr, jeder Lauf endete grün mit „Nichts zu tun“, und 25 Tage lang kam keine Meldung (aufgefallen
erst bei der Durchsicht). Jetzt gilt: `--nur-um 06:30` arbeitet, wenn es in Berlin mindestens 06:30 ist **und**
für den heutigen Berliner Tag noch kein Lauf in `screening-laeufe.json` steht (`lauf_faellig`, mit Unit-Tests).
Der Auftrag feuert deshalb fünfmal am Tag (04:30, 05:30, 08:30, 12:30, 17:30 UTC); ein Vorab-Schritt spart
bei erledigtem Tag das Bauen. **Ein grüner Lauf heißt nicht, dass etwas passiert ist** – auf die Daten schauen
(`git log` auf „Screening:“-Commits, `screening-laeufe.json`).

## Lernbereich (Phase 7)

Inhalte als Daten unter `daten/lernen/`: `lektionen.json` (drei Lektionen samt Lernpfad),
`quizzes.json` (drei Quizzes zu je zehn Fragen), `fallstudien.json` (Entscheidungsbaum mit
Musterlösung), `karten.json` (24 Karteikarten), `cheatsheets.json` (drei Kurzfassungen).
Eine neue Lektion oder Frage braucht **keine** Code-Änderung.

**Sechs Fragearten**, alle in `eingabefeld()` in `js/lernen.js`: `mc`, `mehrfach`,
`wahrfalsch`, `luecke`, `zuordnung`, `reihenfolge`. Die Reihenfolge-Frage wird über
Hoch-/Runter-Knöpfe sortiert, nicht per Ziehen – das bleibt mit Tastatur und auf dem
Handy bedienbar. Jede Frage nennt nach der Antwort ihre Erläuterung **und** die
Fundstelle, an der sich die Antwort überprüfen lässt.

**Verteilte Wiederholung** der Karteikarten: Abstände 1, 3, 7, 16 und 35 Tage aus der
Datendatei. Wer die Karte weiß, rückt eine Stufe vor; wer sie nicht weiß, fängt vorn an.

**`kompass lernstand`** prüft alle 140 Fundstellenbezüge der Lerninhalte gegen den
Bestand und merkt sich deren Hash. Ändert sich der Text einer Fundstelle, steht die
betroffene Lektion, Frage oder Karte beim nächsten Lauf als **„zu prüfen"** in
`daten/lernen/pruefstand.json` – damit erfüllt die App die Forderung, betroffene Fragen
bei Änderungen der Vorgaben automatisch zu markieren. Nach der Durchsicht:
`kompass lernstand --bestaetigen`. Ein Bezug „ohne Fundstelle" heißt: Tippfehler im Pfad.

**Teilnahmebestätigung**: eigene Druckansicht (`.urkunde`, `@media print`), gespeichert
wird sie über den Druckdialog als PDF. Sie ist bewusst als das ausgewiesen, was sie ist –
kein Zertifikat und kein Nachweis gegenüber Dritten.

**Fallstrick beim Schreiben der Inhalte:** Deutsche Anführungszeichen mit geradem
Schlusszeichen (`„so"`) beenden den JSON-String und machen die Datei ungültig. Richtig
ist `„so“`. Beide Dateien waren davon betroffen; `python -c "import json,io; json.load(...)"`
findet es sofort.

## Eigene Zusammenfassungen (Phase 3)

Für Werke ohne zulässigen Volltext (ISO, COBIT, ITIL, CSA CCM …) liegen eigene
Zusammenfassungen unter `daten/zusammenfassungen/<id>.json`. Je Eintrag: Kennung,
Titel, Zweck, Kernanforderungen, typische Nachweise und Bezüge.

**Der Kniff:** `kompass zusammenfassungen` formt sie in **dieselbe Form** wie die
Originaltexte um – Gliederungsbaum plus Text je Fundstelle – und übergibt sie an
dieselbe Versionslogik. Dadurch funktionieren Viewer, Deep-Links, Suche,
Themenzuordnung, Beziehungen und Matrizen ohne einen einzigen Sonderweg. Was sich
unterscheidet, steht im Katalog (`modus: zusammenfassung`) und im Quellenhinweis der
Fassung; der Viewer zeigt daraufhin den Pflichthinweis
„Eigene Zusammenfassung – ersetzt nicht das Original" samt Bezugsfassung, Herkunft
und Prüfstatus (`zusammenfassungshinweis()` in `js/viewer.js`).

Enthalten sind **24 Werke** (Umfang je Werk in `bestand.json`). Die ersten sieben (Stand v1.7):

| Werk | Umfang | Pfade |
|---|---|---|
| ISO/IEC 27001:2022 | Klauseln 4–10 und alle 93 Annex-A-Controls (100) | `kl/6`, `a/5.19` |
| COBIT 2019 | alle 40 Objectives (EDM 5, APO 14, BAI 11, DSS 6, MEA 4) | `o/apo12` |
| ITIL 4 | alle 34 Practices (14 allgemeine, 17 Service, 3 technische) | `p/sm05` |
| BSI C5 | 17 Kriterienbereiche | `kb/sso` |
| GDV-Verhaltensregeln | 12 Regelungsfelder | `k/05` |
| CSA CCM v4 | 17 Domänen | `d/sta` |
| NIST CSF 2.0 | 6 Funktionen | `f/gv` |

Seit v1.12 kamen dazu: ISO/IEC 27002 (93 Controls), 27005, 27017, 27018, 22301, COSO IC,
IDW PS 330/860/951, ISAE 3402, GoBD, MaRisk (06/2026), die beiden BaFin-Mitteilungen
(DORA-Umsetzungshinweise, Art.-16-Hinweise), EIOPA-Leitlinien zu Governance und Cloud sowie
TIBER-DE. **Unterschiedliche Verlässlichkeit, steht in `herkunft`/`geprueft` und im
Katalog-Hinweis:** MaRisk, die BaFin-Mitteilungen, die EIOPA-Leitlinien und TIBER-DE sind nach
dem Wortlaut der Quelle (PDF bzw. Seite) zusammengefasst; ISO, COSO, IDW, ISAE und GoBD stammen
**aus dem Gedächtnis** und sind gegen das Original abzugleichen. Seit v1.19 sind 17 Werke am Original bzw. an
frei zugänglichen Quellen durchgesehen: `geprueft: true` heißt „am Original abgeglichen“ (durch KI, nicht
durch einen Menschen), die Felder `herkunft`/`hinweis` sagen je Werk, was offen ist.

**Wichtig zur Sorgfalt:** Der Normtext darf nicht wiedergegeben werden – die Texte sind
durchweg selbst formuliert. Kennungen und Titel stammen aus dem Gedächtnis und sind
**noch nicht gegen die Norm abgeglichen**; genau dafür steht `geprueft: false` in der
Datei und „ungeprüft" im Hinweis der App. Wo ein Werk seine Teile selbst **nicht**
nummeriert (ITIL, GDV-Verhaltensregeln), ist die eigene Zählung in der Datei **und** im
Katalog-Hinweis als solche gekennzeichnet – sonst sähe sie wie eine amtliche Kennung aus.

## Deep-Links

Adressen laufen über den Hash, weil GitHub Pages keine Pfade auf `index.html` umschreiben kann:

```
#/rw/dora/art/28/abs/4     Artikel 28 Absatz 4, Absatz wird hervorgehoben
#/rw/dora/eg/47            Erwägungsgrund 47
#/rw/dora/kap/V            Kapitel V mit allen Artikeln
#/rw/vag/par/23/abs/1a     § 23 Absatz 1a VAG
#/rw/hgb/gl/030010010      Gliederungseinheit eines deutschen Gesetzes
#/suche/Informationsregister
#/themen/iks  ·  #/bibliothek  ·  #/aenderungen  ·  #/quellen  ·  #/lesezeichen
```

`404.html` rechnet zusätzlich Pfadadressen (`…/dora/art/28`) in diese Hash-Form um.

## Mobiles Format (seit v1.1)

Drei Schwellen, alle gemessen und nicht geraten:

| Breite | Verhalten |
|---|---|
| ab 1400 px | Seitenmenü links, Viewer dreispaltig (Baum · Text · Kontext) – darunter blieben dem Text 13–24 Zeichen je Zeile |
| 761–1399 px | Viewer zweispaltig, Kontext-Panel darunter; gemessen 47–76 Zeichen je Zeile |
| bis 1100 px | Seitenmenü wird zur Schublade, **untere Navigationsleiste** (`#tabbar`) mit Start, Bibliothek, Suche, Themen und „Mehr"; Kopf ohne Suchfeld (dafür ein Lupen-Knopf) und ohne Wort am Erscheinungsbild-Knopf; Filter der Bibliothek in einem zugeklappten Block |
| bis 760 px | Viewer bekommt **Reiter** Text · Gliederung · Kontext (`.viewer[data-ansicht]`) |
| bis 900 px | breite Tabellen werden zu gestapelten Karten (`table.stapel`, Spaltenname aus `data-spalte`) |
| bis 700 px | Karten einspaltig, Graph ausgeblendet (die Tabelle darunter sagt dasselbe) |

Warum die Reiter sein müssen: vorher lag der Gliederungsbaum mit 193 Einträgen **vor** dem
Text – auf 375 px begann der Artikel erst bei 924 px Scrolltiefe, das Kontext-Panel bei 8.325 px.
Mit Reitern beginnt der Text bei 341 px.

- Tabellen immer über `tabelle(spalten, zeilen)` aus `ui.js` bauen, nie von Hand: nur dann
  tragen die Zellen ihren Spaltennamen und stapeln sich auf dem Handy sauber.
- Die untere Leiste, die Schublade und der Kopf rechnen mit `env(safe-area-inset-*)`
  (Notch und Gestenbalken) und mit `--kopf-h` / `--tabbar-h`. Wer den Kopf ändert, ändert
  `--kopf-h` mit – daran hängen Baum, Kontext, Reiterleiste und die klebenden Tabellenköpfe.
- Tap-Ziele in Navigation, Reitern, Baum und Werkzeugzeile sind auf mindestens 44 px gesetzt.

## Aufbau der Oberfläche (seit v1.17)

Ergebnis einer Durchsicht von Konzept und Gestaltung im Januar 2027. Das soll so bleiben:

- **Menü nach Tätigkeit:** Nachschlagen · Arbeiten · Aktuell · Lernen · Eigenes · Über die Daten (`MENUE` in
  `js/app.js`). Alte Adressen gelten weiter; `#/matrizen/zeitstrahl` leitet auf `#/termine` um.
- **Start** (`js/start.js`): Aufgaben aus `daten/einstiege.json`, Termine, Neues seit dem letzten Besuch. Keine
  Bestandszahlen – die stehen unter `#/quellen`. Überarbeitete eigene Zusammenfassungen zählen dort nicht als Rechtsänderung.
- **Termine** (`daten/termine.json`): nur Daten, die am Rechtstext oder an der Quelle geprüft sind, sonst `geprueft: false`.
- **Warnungen** (`warnung: {stufe, text, ersatz?}` im Katalog): erscheinen im Viewer, im Zitat, in Suche, Themen und
  Bibliothek. Eine Einschränkung nur im `hinweis` zu nennen reicht nicht, der ist in der Bibliothek gekürzt (v1.15).
- **Rot nur für Warnungen.** „bindend“ ist petrolgrau gefüllt; in Karmin stand es ununterscheidbar neben den Warnungen.
- **Direkttreffer** der Suche nutzen `kuerzel[]` im Katalog. Ein neues Regelwerk braucht dort seine üblichen Namen.
- **Kinder immer über `el()` oder `haenge()` anhängen.** `append(null)` schreibt das Wort „null“ auf die Seite – so stand
  es bis v1.16 in der Kontextspalte von elf Regelwerken.
- **Druck:** immer hell, mit Fassungsangabe und Rechtshinweis; Matrizen quer.

## Wöchentlicher Textabruf (seit v1.18)

`.github/workflows/abruf.yml`, Einzelheiten in `BETRIEB.md`. Bremse bei mehr als 5 % Verlust, Protokoll in
`daten/abruf-laeufe.json`, Anzeige über `abrufstand()` in `js/news.js`. Nach einer Parseränderung die betroffenen
Werke mit `--erzwingen` neu schreiben, sonst entsteht beim nächsten Abruf eine Fassung, die es nie gab.

## Vollständigkeit der EU-Texte (seit v1.20)

Der alte CELLAR-Parser übersprang unbekannte Hüllen stillschweigend: 14 von 23 Werken waren lückenhaft, die
Änderungsakte zu 45–66 %. Seitdem gilt: **Unbekanntes wird betreten, nicht übergangen**, und jeder Abruf misst den
gespeicherten Text gegen die Quelle (`messung.rs`, Feld `textanteil`, Befehl `kompass messen [--rw <id>]`). Unter 99 %
wird nichts übernommen. Ein Import gilt erst als fertig, wenn diese Zahl stimmt – nicht, wenn er durchläuft.

Konsolidierte Fassungen stehen je Konnektor unter `konsolidiert` in `quellen.json`; genommen wird die jüngste mit
erreichtem Stichtag. **Neue Konsolidierungen findet das Werkzeug nicht selbst**, sie müssen dort eingetragen werden.
Für Solvency II ist die Fassung zum 30.01.2027 schon hinterlegt. Präambel und Erwägungsgründe kommen aus der Ursprungsfassung.

## Konventionen

- **Farben:** Karmin `#C6093B` als Primärfarbe, Petrolgrau als Sekundärfarbe. Statusfarben sind
  **nicht grün/rot**, sondern **Petrol gegen Dunkelrot** – sie unterscheiden sich in Helligkeit
  *und* Farbton und bleiben bei Rot-Grün-Schwäche unterscheidbar. Jede Statusfarbe trägt zusätzlich
  eine Beschriftung oder ein Zeichen; **Farbe nie als einziges Merkmal**.
- **Kontrast:** WCAG 2.2 AA in beiden Modi. Geprüft wird nicht nach Gefühl, sondern über die
  gerenderten Elemente (siehe „Testen").
- **Version:** `APP_VERSION` in `js/app.js`. Bei jedem veröffentlichten Update die minor-Zahl um 1
  erhöhen – als **ganze Zahl** weiterzählen (nach 1.9 kommt 1.10).
- **Service Worker:** bei jeder Veröffentlichung `CACHE` in `sw.js` hochzählen. Der Worker cacht
  **einzeln** (`cache.add` je Datei), nie `addAll` – sonst legt eine fehlende Datei den ganzen
  Offline-Betrieb lahm.
- **Icons:** `icon.svg`/`icon-maskable.svg` sind die Vorlagen, die PNGs entstehen in PowerShell mit
  `System.Drawing` (`icons.ps1`) – auf dem Rechner gibt es keinen SVG-Renderer. **Bei Logoänderungen
  beide Stellen nachziehen.**

## Fallstricke (aus Erfahrung)

- **EUR-Lex ist für Automaten gesperrt.** `eur-lex.europa.eu/legal-content/...` antwortet mit
  HTTP 202 und leerem Körper (`x-amzn-waf-action: challenge`). Der amtliche Dienst **CELLAR**
  (`publications.europa.eu/resource/celex/<CELEX>`, Content-Negotiation auf XHTML) liefert dieselben
  Fassungen und schickt `ETag` und `Last-Modified` mit. Nicht zurück auf die Weboberfläche wechseln.
- **Level-2-Rechtsakte nicht von Hand pflegen.** Die zwölf RTS/ITS zu DORA stammen aus einer
  SPARQL-Abfrage (`publications.europa.eu/webapi/rdf/sparql`, Rechtsgrundlage CELEX 32022R2554).
  Dieselbe Abfrage findet künftige Rechtsakte; sie gehört in Phase 5 in das Screening.
- **Absatzmarken sind sprachabhängig:** Deutsch „(1)", Englisch „1.". Beide Formen räumt
  `marke_lesen`/`marke_weg` weg; die Tests in `cellar.rs` halten das fest.
- **Der Suchstamm muss auf beiden Seiten gleich sein.** `stamm()` gibt es zweimal: in
  `werkzeug/src/suche.rs` (Index) und in `js/suche.js` (Abfrage). Ändert sich eine Regel, muss sie
  **an beiden Stellen** geändert werden – sonst findet die Suche indexierte Wörter nicht mehr.
  Gegenprobe: `cargo test` und in der Browser-Konsole `kompass.suche.proben()`.
- **Service Worker beim Entwickeln:** Er fängt auf `localhost` bewusst **nichts** ab, und das
  Gerüst läuft in Produktion als stale-while-revalidate. Vorher wurde stundenlang eine Fassung
  geprüft, die es im Ordner längst nicht mehr gab.
- **`serve.ps1` schickt `Cache-Control: no-store`** – aus demselben Grund.
- **BaFin hat seine Seitenstruktur umgebaut:** die bekannten Deep-Links (`/DE/PublikationenDaten/...`)
  antworten mit 404. Keine Links raten – die betroffenen Katalogeinträge tragen `geprueft: false`
  und einen Suchbegriff statt einer erfundenen URL.
- **Screenshots im Browser-Fenster sind leer oder laufen in einen Timeout, wenn das Fenster
  versteckt ist.** Dann über `get_page_text`/`read_page` oder `javascript_tool` prüfen, nicht
  am Bild verzweifeln.
- **CSS-Übergänge laufen in einem versteckten Fenster nicht.** `getComputedStyle` liefert dann
  dauerhaft den Startwert – die Schublade sah dadurch aus, als ginge sie nicht auf, obwohl die
  Regeln stimmten. Gegenprobe: `document.visibilityState` prüfen oder `transition: none` setzen.
- **Keine Backslashes durch Bash-Heredocs schicken.** Der Bash-Aufruf entschärft sie eine
  Ebene zu viel: aus `\r\n` im Patch-Skript wurde ein echter Zeilenumbruch mitten im
  JavaScript-String – die Datei war syntaktisch kaputt, und der Browser meldete nur
  „Invalid regular expression". Patch-Skripte mit Escapes gehören als Datei ins
  Scratchpad und werden von dort ausgeführt.
- **Beim Patchen per Skript erst lesen, dann schreiben.** `open(p,'w')` in derselben Zeile wie
  `open(p).read()` leert die Datei, bevor gelesen wird – so gingen `app.js` und `sw.js` einmal
  komplett verloren (aus dem letzten Commit wiederhergestellt). Die Hilfsskripte im
  Scratchpad machen es richtig: Inhalt lesen, ersetzen, prüfen, dann schreiben.

## Sicherheit (Phase 8)

Einzelheiten und die ASVS-L2-Checkliste stehen in `SICHERHEIT.md`, der Betrieb samt
Sicherung in `BETRIEB.md`. Vier Dinge, die beim Weiterbauen zu beachten sind:

1. **Die Leine** (`werkzeug/src/netz.rs`): **jeder** Abruf läuft über
   `netz::Leine` – nur https, Host aus `quellen.json` (`erlaubte_hosts`), keine
   Adressliterale, Umleitungen werden erneut geprüft. Ein neuer Konnektor oder Feed
   braucht deshalb **zwei** Einträge: den Abrufweg und den Host. `kompass pruefen`
   schlägt sonst an. Nie einen `reqwest::Client` von Hand bauen.
2. **Fremde Adressen** (Feeds) gehen in der App durch `externURL()` aus `js/ui.js`
   und im Werkzeug durch `ist_webadresse()`. `el()` hat **keine** `html:`-Option
   mehr – wer HTML einsetzen will, baut Knoten.
3. **Die CSP** steht als `meta` im Kopf von `index.html` (`default-src 'none'`).
   Kein CDN, keine Schrift von außen, kein Inline-Skript. Wer eine Bibliothek
   einbinden will, legt sie als Datei dazu – und prüft die Konsole auf
   `securitypolicyviolation`.
4. **Keine Live-Abrufe in Tests.** Die Fixtures lassen nur `beispiel.test` zu;
   der Auftrag „Pruefung" sucht in `werkzeug/tests/` nach echten Adressen und
   schlägt fehl, wenn eine auftaucht.

## Testen

Verifizieren statt hoffen: `preview_start` (Port 8798), Konsole auf Fehler prüfen, Zustand per DOM
auslesen. Die Kontrastprüfung läuft über die gerenderten Elemente – Verhältnis aus
`getComputedStyle(color)` und der ersten deckenden Hintergrundfarbe gegen 4.5:1 (bzw. 3:1 für große
Schrift), in **beiden** Erscheinungsbildern.

Für das Werkzeug: `cargo test` (Einheitstests je Modul plus
Ablauftests in `werkzeug/tests/ablauf.rs`, die das fertige Programm gegen einen
Datenordner im Temp-Verzeichnis laufen lassen), `cargo clippy --all-targets -- -D warnings`
und `kompass pruefen` (Katalogfelder, Konnektorbezüge, Zuordnungen, Beziehungen,
jede konfigurierte Adresse gegen die Leine, und ob jeder als „Text" markierte
Knoten auch wirklich Text hat). Abdeckung messen: `cargo llvm-cov --summary-only`
(Kernlogik 90 %, Zahlen in `SICHERHEIT.md`). Dasselbe läuft bei jedem Push als
Auftrag „Pruefung".

## Stand und offene Punkte

**Alle Phasen des Auftrags sind abgearbeitet**: Phase 1 (Fundament), 2 (EU-Recht),
2b (deutsche Gesetze), **2c (BaFin)**, 3 (eigene Zusammenfassungen, sieben Werke),
4 (Themenseiten, Beziehungen, Matrizen), 5 (Screening), 6 (Versionierung und
Änderungserkennung – Diff-Ansicht steht noch aus), 7 (Lernbereich), 8 (Härtung nach
ASVS L2, siehe `SICHERHEIT.md`).

Stand v1.20 (02.01.2027): **alle 56 Katalogeinträge mit Text, 10.150 adressierbare Fundstellen**,
davon **32 im Volltext**: DORA (DE/EN), die zwölf Level-2-Rechtsakte,
NIS2, DSGVO, Solvency II (Richtlinie und DVO) und AI Act konsolidiert, CRA, Data Act,
VAG, BSIG und BDSG vollständig, HGB und AO als IT-relevanter Auszug, von der BaFin die
MaGo für SII-VU (256 Randziffern) und die FAQs zu DORA (45 Fragen) sowie NIST SP 800-53
(1.196 Controls). Die übrigen 24 Werke sind eigene Zusammenfassungen.
Die MaGo für kleine VU liegt seit v1.17 im Volltext vor. **Bis v1.11 (Anfang Oktober 2026) wurde „alle Phasen fertig"
zu früh gemeldet:** 24 Katalogeinträge hatten damals gar keinen Text – das ist jetzt behoben,
aber ein Hinweis darauf, Zahlen im Bestand (`bestand.json`) statt aus dem Kopf zu nennen. Viewer mit Gliederungsbaum, Deep-Links,
Glossar aus den Begriffsbestimmungen, Zitat-Export, Lesezeichen und Notizen, BM25-Suche
über alle Rechtskreise. Seit v1.1 das mobile Format (siehe oben): geprüft auf 320, 375,
768 und 1440 px – kein Querscrollen, keine Tap-Ziele unter 40 px, WCAG-AA-Kontraste in
beiden Erscheinungsbildern.

Dazu 22 Themenseiten mit Zielbild, Fundstellentabelle, Prüfungsschwerpunkten und
Nachweisen; **375 Themenzuordnungen** und **122 fachliche Beziehungen** mit Begründung,
Konfidenz und Prüfstatus; rund 6.700 belegte Verweise aus dem Wortlaut; fünf
Matrix-Ansichten mit CSV-Export; Beziehungen im Kontext-Panel des Viewers.

Die wertvollsten Beziehungen sind seit v1.9 die zur MaGo, weil beide Seiten im Volltext
liegen: Randziffer 11 ordnet das Verhältnis zu DORA selbst, Rz. 215 löst „kritisch" gegen
„wichtig" über einen Erst-Recht-Schluss, Rz. 225 zeigt, wo die MaGo über DORA hinausgeht
(Ausgliederungsbeauftragte), und FAQ Frage 4 sagt ausdrücklich, dass DORA die
Ausgliederungsanforderungen des § 32 VAG ergänzt und nicht verdrängt.

Offen, in dieser Reihenfolge sinnvoll:

1. **Kennungen abgleichen** – die Kennungen und Titel der kostenpflichtigen Werke (ISO,
   COBIT, ITIL) sowie der aus dem Gedächtnis geschriebenen Zusammenfassungen (COSO, IDW,
   ISAE, GoBD) sind gegen die jeweilige Bezugsfassung zu prüfen; erst dann `geprueft: true`
   in `daten/zusammenfassungen/<id>.json` setzen und neu übernehmen. Ebenso die Fassung der
   GDV-Verhaltensregeln und der Direktlink zum C5-Katalog.
2. **PDF-Veröffentlichungen der BaFin** – MaRisk (Rundschreiben 06/2026 (BA), 9. Novelle)
   und die Aufsichtsmitteilung Umsetzungshinweise DORA erscheinen nur als PDF. Dafür fehlt
   ein Textextraktor; die Links sind verifiziert, die Einträge bleiben auf
   „Zusammenfassung". Wer das angeht: eigener Konnektortyp `bafin-pdf`, Bedingungen sind
   dieselben wie bei HTML.
3. **Diff-Ansicht (Rest aus Phase 6)** – die Hashes je Fundstelle und das Änderungslog
   liegen vor; was fehlt, ist die Gegenüberstellung zweier Fassungen in der App.
   Ebenfalls offen: XLSX- und PDF-Export (zurzeit CSV und Druckansicht).
4. **Reste aus Phase 8** – `cargo audit` als Schritt im Auftrag „Pruefung"
   (hier nicht installiert), Actions auf Commit-Stand festnageln statt `@v4`,
   und echte HTTP-Kopfzeilen statt `meta` (geht erst ohne GitHub Pages).
   Die Liste steht am Ende von `SICHERHEIT.md`.

Hinweis zum Umfang: Die Suchindizes sind zusammen rund 7 MB (1,8 MB gzip) und werden bei
der ersten Suche vollständig geladen. `verweise.json` ist rund 2 MB groß (0,2 MB gzip) und wird deshalb
**erst auf Anforderung** geholt – in der Matrix über einen Knopf, im Viewer über „Belegte
Verweise laden". Wächst der Bestand deutlich weiter, sollten beide nach Relevanz gestaffelt
nachgeladen werden.

## Rechtliches

- Originaltext nur dort, wo er zulässig ist: EU-Recht (EUR-Lex, Weiterverwendung mit Quellenangabe),
  deutsche Gesetze (§ 5 UrhG), NIST (gemeinfrei). Alles andere bekommt **eigene Zusammenfassungen**,
  keine enge Paraphrase, keine übernommenen Sätze.
- Jede Anzeige eines Originaltextes trägt Quelle, Fassung, Abrufdatum und den Hinweis
  „Rechtsverbindlich ist nur die amtlich veröffentlichte Fassung."
- Keine Firmennamen, keine Logos, keine fremden Marken in der App.
