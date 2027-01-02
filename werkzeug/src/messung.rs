//! Vollstaendigkeit eines EU-Textes: Was steht in der Quelle, was im Bestand?
//!
//! Anlass: Am 29.12.2026 wurden drei Aenderungsakte uebernommen, von denen mehr als die
//! Haelfte des Wortlauts fehlte - ohne jede Meldung. Die Zahl der Fundstellen sah gut aus,
//! nur ihr Inhalt war unvollstaendig. Deshalb wird jetzt der **Text** gemessen.
//!
//! Gezaehlt werden Woerter (Folgen aus Buchstaben und Ziffern) mit ihrer Haeufigkeit, nicht
//! Zeichenketten: So stoeren weder Leerraum noch Satzzeichen noch die Reihenfolge, und ein
//! Wort, das in der Quelle fuenfmal steht und im Bestand dreimal, fehlt zweimal. Gewichtet
//! wird nach Laenge, das Ergebnis ist also ein Anteil am Textumfang.
//!
//! Was die Fundstellen bewusst nicht aufnehmen (Kopfzeilen, Titel, Fussnotenapparat,
//! Schlussformel), wird **getrennt ausgewiesen** und nicht stillschweigend abgezogen.

use crate::modell::{Art, Block, Fassung, Fassungsregister, Knoten, Punkt, Quellenliste, Struktur, Textdatei};
use anyhow::{Context, Result, bail};
use scraper::{ElementRef, Html, Node, Selector};
use std::collections::BTreeMap;
use std::path::Path;

/// Unter diesem Anteil wird gewarnt. Begruendung: Alle 23 CELLAR-Werke und fuenf
/// konsolidierte Fassungen kommen mit dem heutigen Parser auf 100,00 % (Messung vom
/// 02.01.2027). Jede Luecke ist also ein Befund und keine Streuung.
pub const WARNUNG: f64 = 0.999;

/// Unter diesem Anteil wird nichts uebernommen. 1 % sind bei der kleinsten Verordnung rund
/// 110 Zeichen - ein Satz -, bei DORA schon ein ganzer Artikel. Der kleinste Schaden, der bis
/// v1.15 unbemerkt im Bestand lag, betrug 1,4 %; er waere hier haengen geblieben.
pub const SPERRE: f64 = 0.99;

/// Misst eine frisch geparste Fassung und haelt die Uebernahme an, wenn Text fehlt.
pub fn bremse(rw: &str, html: &str, sprache: &str, g: &crate::cellar::Geparst) -> Result<f64> {
    let m = messen(html, sprache, &g.knoten, &g.texte);
    urteil(rw, &m)?;
    // Vier Nachkommastellen genuegen, gerundet wird ab: 0,99996 ist nicht vollstaendig.
    Ok((m.anteil() * 10_000.0).floor() / 10_000.0)
}

fn urteil(rw: &str, m: &Messung) -> Result<()> {
    let proben = || m.proben.iter().take(5).map(|p| format!("\n      {p}")).collect::<String>();
    let prozent = 100.0 * m.anteil();
    if m.anteil() < SPERRE {
        bail!(
            "[{rw}] TEXTVERLUST: nur {prozent:.2} % des Quelltextes uebernommen ({} von {} Zeichen \
             fehlen, Grenze {:.1} %). Nichts wird uebernommen, der Bestand bleibt unberuehrt - \
             Parser pruefen (kompass messen --rw {rw}). Groesste Luecken:{}",
            m.fehlt, m.quelle, 100.0 * SPERRE, proben()
        );
    }
    if m.anteil() < WARNUNG {
        println!(
            "[{rw}] WARNUNG: {} von {} Zeichen der Quelle fehlen ({prozent:.2} % uebernommen). \
             Groesste Luecken:{}",
            m.fehlt, m.quelle, proben()
        );
    } else {
        println!("[{rw}] Vollstaendigkeit: {prozent:.2} % von {} Zeichen der Quelle.", m.quelle);
    }
    Ok(())
}

pub struct Messung {
    /// Buchstaben und Ziffern des massgeblichen Textes der Quelle.
    pub quelle: usize,
    /// Dasselbe fuer den Bestand (Texte, Ueberschriften, Nummern).
    pub bestand: usize,
    /// Davon in der Quelle vorhanden, im Bestand nicht.
    pub fehlt: usize,
    /// Bewusst nicht uebernommen, nach Grund.
    pub ausgenommen: BTreeMap<&'static str, usize>,
    /// Textstuecke, die ueberwiegend fehlen - zur Fehlersuche, laengste zuerst.
    pub proben: Vec<String>,
}

impl Messung {
    /// Uebernommener Anteil am massgeblichen Text, 0.0 bis 1.0.
    pub fn anteil(&self) -> f64 {
        if self.quelle == 0 {
            return 0.0;
        }
        1.0 - self.fehlt as f64 / self.quelle as f64
    }
}

type Woerter = BTreeMap<String, usize>;

fn woerter(s: &str) -> impl Iterator<Item = &str> {
    s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty())
}

fn dazu(s: &str, aus: &mut Woerter) {
    for w in woerter(s) {
        *aus.entry(w.to_lowercase()).or_insert(0) += 1;
    }
}

fn umfang(s: &str) -> usize {
    s.chars().filter(|c| c.is_alphanumeric()).count()
}

/// Ein Textstueck der Quelle: Inhalt eines Absatzes, einer Zelle oder einer losen Zeile.
struct Stueck {
    text: String,
    pfad: String,
}

pub fn messen(html: &str, sprache: &str, knoten: &[Knoten], texte: &BTreeMap<String, Vec<Block>>) -> Messung {
    let dok = Html::parse_document(html);
    let mut stuecke = Vec::new();
    let mut ausgenommen = BTreeMap::new();
    if let Some(body) = dok.select(&Selector::parse("body").unwrap()).next() {
        sammle(body, false, &mut String::new(), &mut stuecke, &mut ausgenommen);
    }

    let mut vorrat = Woerter::new();
    aus_knoten(knoten, sprache, &mut vorrat);
    for bloecke in texte.values() {
        for b in bloecke {
            match b {
                Block::P { t } => dazu(&ohne_bild(t), &mut vorrat),
                Block::Liste { p } => p.iter().for_each(|q| aus_punkt(q, &mut vorrat)),
            }
        }
    }
    let bestand = vorrat.iter().map(|(w, n)| umfang(w) * n).sum();

    let mut quelle = 0;
    let mut fehlt = 0;
    let mut luecken: Vec<(usize, String)> = Vec::new();
    for s in &stuecke {
        let (mut ganz, mut weg) = (0, 0);
        for w in woerter(&s.text) {
            let n = umfang(w);
            ganz += n;
            match vorrat.get_mut(&w.to_lowercase()) {
                Some(v) if *v > 0 => *v -= 1,
                _ => weg += n,
            }
        }
        quelle += ganz;
        fehlt += weg;
        if weg * 2 > ganz {
            let kurz: String = s.text.split_whitespace().collect::<Vec<_>>().join(" ");
            luecken.push((weg, format!("{} | {}", s.pfad, kurz.chars().take(90).collect::<String>())));
        }
    }
    luecken.sort_by_key(|l| std::cmp::Reverse(l.0));
    Messung {
        quelle,
        bestand,
        fehlt,
        ausgenommen,
        proben: luecken.into_iter().map(|(n, s)| format!("{n:>6} {s}")).collect(),
    }
}

fn aus_knoten(kn: &[Knoten], sprache: &str, aus: &mut Woerter) {
    for k in kn {
        // "Artikel", "Kapitel" stehen in der Quelle als Ueberschrift. "Absatz" und
        // "Erwaegungsgrund" nicht - sie mitzuzaehlen, wuerde Luecken verdecken.
        if let Some(b) = &k.bez {
            dazu(b, aus);
        } else if matches!(k.art, Art::Teil | Art::Kapitel | Art::Abschnitt | Art::Artikel | Art::Anhang) {
            dazu(if sprache == "en" { k.art.wort().1 } else { k.art.wort().0 }, aus);
        }
        if let (Some(n), None) = (&k.nummer, &k.bez) {
            dazu(n, aus);
        }
        if let Some(t) = k.titel.get(sprache).or_else(|| k.titel.get("de")) {
            dazu(t, aus);
        }
        aus_knoten(&k.kinder, sprache, aus);
    }
}

/// Der Platzhalter fuer Formelbilder ist kein Text der Quelle.
fn ohne_bild(t: &str) -> String {
    t.replace(crate::cellar::BILDMARKE, " ")
}

fn aus_punkt(p: &Punkt, aus: &mut Woerter) {
    dazu(&p.m, aus);
    dazu(&ohne_bild(&p.t), aus);
    p.u.iter().for_each(|u| aus_punkt(u, aus));
}

fn sammle(
    el: ElementRef,
    drin: bool,
    pfad: &mut String,
    aus: &mut Vec<Stueck>,
    ausgenommen: &mut BTreeMap<&'static str, usize>,
) {
    let laenge = pfad.len();
    let e = el.value();
    if !matches!(e.name(), "body" | "tbody" | "tr") {
        pfad.push('>');
        pfad.push_str(e.name());
        for (z, a) in [('.', "class"), ('#', "id")] {
            if let Some(w) = e.attr(a) {
                pfad.push(z);
                pfad.push_str(w);
            }
        }
    }
    if let Some(grund) = ausnahme(el, drin) {
        let n = umfang(&el.text().collect::<String>());
        *ausgenommen.entry(grund).or_insert(0) += n;
    } else {
        let drin = drin || ist_fundstelle(e.attr("id").unwrap_or(""));
        // Inline-Auszeichnung nicht zerlegen: "Arti<span>kel</span>" ist ein Wort.
        let mut lose = String::new();
        flach(el, drin, &mut lose);
        // Aenderungsmarken konsolidierter Fassungen sind Zeichen des Amts, kein Rechtstext.
        let rein = crate::cellar::marken_weg(&lose);
        let marken = umfang(&lose) - umfang(&rein);
        if marken > 0 {
            *ausgenommen.entry("Aenderungsmarken").or_insert(0) += marken;
        }
        if umfang(&rein) > 0 {
            aus.push(Stueck { text: rein, pfad: pfad.clone() });
        }
        bloecke(el, drin, &mut |k| sammle(k, drin, pfad, aus, ausgenommen));
    }
    pfad.truncate(laenge);
}

/// Behaelter, deren gesamter Inhalt in den Bestand gehoert. Darin gibt es keine Ausnahme
/// ausser den Fussnotenzeichen: Auch eine zitierte Fussnote ist dort geltender Wortlaut.
fn ist_fundstelle(id: &str) -> bool {
    ["art_", "anx_", "rct_", "cit_"].iter().any(|v| id.starts_with(v))
}

fn ist_inline(name: &str) -> bool {
    matches!(name, "span" | "a" | "b" | "i" | "em" | "strong" | "sub" | "sup" | "u")
}

/// Text eines Elements ohne seine Blockkinder.
fn flach(el: ElementRef, drin: bool, aus: &mut String) {
    for k in el.children() {
        match k.value() {
            Node::Text(t) => aus.push_str(t),
            Node::Element(e) if ist_inline(e.name()) => {
                if let Some(k) = ElementRef::wrap(k)
                    && ausnahme(k, drin).is_none() {
                        flach(k, drin, aus);
                    }
            }
            Node::Element(_) => aus.push(' '),
            _ => {}
        }
    }
}

/// Blockkinder, auch solche unterhalb von Inline-Elementen, und ausgenommene Inline-Teile.
fn bloecke<'a>(el: ElementRef<'a>, drin: bool, tu: &mut dyn FnMut(ElementRef<'a>)) {
    for k in el.children().filter_map(ElementRef::wrap) {
        if !ist_inline(k.value().name()) || ausnahme(k, drin).is_some() {
            tu(k);
        } else {
            bloecke(k, drin, tu);
        }
    }
}

/// Teile, die keine Fundstelle sind - mit dem Grund, unter dem sie ausgewiesen werden.
///
/// Bewusst eine Liste bekannter Kennzeichen: Was hier nicht steht, zaehlt als Text der
/// Quelle und faellt auf, wenn der Parser es nicht uebernimmt. Nichts aufnehmen, nur weil
/// es beim Messen stoert.
fn ausnahme(el: ElementRef, drin: bool) -> Option<&'static str> {
    let klasse = el.value().attr("class").unwrap_or("");
    let id = el.value().attr("id").unwrap_or("");
    let hat = |liste: &[&str]| liste.iter().any(|k| klasse.contains(k));
    if hat(&["oj-note-tag"]) || id.starts_with("src.E") {
        return Some("Fussnotenzeichen");
    }
    if drin {
        return None;
    }
    if hat(&["oj-note", "footnote"]) {
        return Some("Fussnoten");
    }
    if hat(&["eli-main-title", "title-doc-", "title-fam-member"]) {
        return Some("Titel des Rechtsakts");
    }
    if hat(&["oj-hd-", "hd-modifiers", "hd-toc-", "toc-1", "toc-2", "reference", "disclaimer", "arrow"]) {
        return Some("Kopfzeilen");
    }
    if hat(&["toc-item", "title-toc"]) || ist_verzeichnis(el) {
        return Some("Inhaltsverzeichnis");
    }
    if id.starts_with("fnp_") {
        return Some("Schlussformel");
    }
    let eltern = el.parent().and_then(ElementRef::wrap);
    let eltern_id = eltern.and_then(|e| e.value().attr("id")).unwrap_or("");
    if el.value().name() == "p" && eltern_id.starts_with("pbl_") {
        return Some("Eingangsformeln");
    }
    let text = el.text().collect::<String>();
    if el.value().name() == "p"
        && eltern.is_some_and(|e| e.value().name() == "body")
        && ["ELI:", "ISSN"].iter().any(|v| text.trim().starts_with(v)) {
            return Some("Kopfzeilen");
        }
    None
}

/// Inhaltsverzeichnis der Amtsblattfassung: die Zeile "INHALTSVERZEICHNIS" und die Tabellen,
/// die ihr ohne Unterbrechung folgen.
fn ist_verzeichnis(el: ElementRef) -> bool {
    let ueberschrift = |e: &ElementRef| {
        e.value().attr("class").unwrap_or("").contains("oj-ti-tbl")
            && matches!(e.text().collect::<String>().trim(), "INHALTSVERZEICHNIS" | "TABLE OF CONTENTS")
    };
    if ueberschrift(&el) {
        return true;
    }
    el.value().name() == "table"
        && el
            .prev_siblings()
            .filter_map(ElementRef::wrap)
            .find(|e| e.value().name() != "table")
            .is_some_and(|e| ueberschrift(&e))
}

// ------------------------------------------------------------------- Befehl

/// `kompass messen [--rw <id>] [--celex <nr>] [--quellen <ordner>]` - haelt den Bestand und
/// den aktuellen Parser gegen die Quelle, ohne etwas zu veraendern. Mit `--quellen` werden
/// die Quelltexte dort abgelegt und beim naechsten Mal von dort gelesen.
pub fn befehl(daten: &Path, nur: Option<&str>, celex: Option<&str>, ablage: Option<&str>) -> Result<()> {
    let roh = std::fs::read_to_string(daten.join("quellen.json"))?;
    let leine = crate::netz::Leine::aus_quellen(&serde_json::from_str(&roh)?)?;
    let liste: Quellenliste = serde_json::from_str(&roh)?;
    let mut auftraege: Vec<(String, String, String)> = Vec::new();
    if let Some(c) = celex {
        auftraege.push(("-".into(), c.into(), "deu".into()));
    } else {
        for k in liste.konnektoren.iter().filter(|k| k.typ == "cellar") {
            if nur.is_some_and(|n| n != k.regelwerk) {
                continue;
            }
            let register = daten.join("rw").join(&k.regelwerk).join("fassungen.json");
            // Gemessen wird gegen die Quelle, aus der die aktuelle Fassung stammt.
            let im_bestand = std::fs::read_to_string(register)
                .ok()
                .and_then(|r| serde_json::from_str::<Fassungsregister>(&r).ok())
                .and_then(|r| r.fassungen.last()?.quelle.celex.clone());
            let c = im_bestand.or(k.celex.clone()).unwrap_or_default();
            for s in &k.sprachen {
                auftraege.push((k.regelwerk.clone(), c.clone(), s.clone()));
            }
        }
    }
    println!("{:<18} {:<20} {:>8} {:>8} {:>7} {:>6}   ausgenommen", "Regelwerk", "CELEX", "Quelle", "Bestand", "fehlt", "");
    for (rw, c, s) in auftraege {
        let html = quelltext(&leine, &c, &s, ablage)?;
        let kurz = &s[..2];
        if let Some((mut kn, mut t)) = aus_bestand(daten, &rw, kurz)? {
            if crate::cellar::stichtag(&c).is_some() {
                // Die Praeambel kommt aus der Ursprungsfassung und steht nicht in dieser Quelle.
                // Mitgezaehlt wuerden ihre Woerter Luecken in den Artikeln verdecken.
                kn.retain(|k| k.art != Art::Praeambel);
                t.retain(|id, _| !id.starts_with("rct_") && !id.starts_with("cit_"));
            }
            zeile(&rw, &c, &messen(&html, kurz, &kn, &t), nur.is_some());
        }
        match crate::cellar::parse(&html) {
            Ok(g) => zeile("  Parser heute", &s, &messen(&html, kurz, &g.knoten, &g.texte), nur.or(celex).is_some()),
            Err(f) => println!("  Parser heute: {f}"),
        }
    }
    Ok(())
}

fn zeile(name: &str, celex: &str, m: &Messung, proben: bool) {
    let aus: Vec<String> = m.ausgenommen.iter().map(|(g, n)| format!("{g} {n}")).collect();
    println!(
        "{name:<18} {celex:<20} {:>8} {:>8} {:>7} {:>5.2}%  {}",
        m.quelle, m.bestand, m.fehlt, 100.0 * (1.0 - m.anteil()), aus.join(", ")
    );
    if proben {
        m.proben.iter().take(25).for_each(|p| println!("      {p}"));
    }
}

fn quelltext(leine: &crate::netz::Leine, celex: &str, sprache: &str, ablage: Option<&str>) -> Result<String> {
    let datei = ablage.map(|a| Path::new(a).join(format!("{celex}-{sprache}.html")));
    if let Some(d) = &datei
        && d.exists() {
            return Ok(std::fs::read_to_string(d)?);
        }
    let a = crate::cellar::hole(leine, celex, sprache, None)?
        .with_context(|| format!("{celex} ({sprache}) nicht geliefert"))?;
    if let Some(d) = &datei {
        std::fs::write(d, &a.koerper)?;
    }
    Ok(a.koerper)
}

type Inhalt = (Vec<Knoten>, BTreeMap<String, Vec<Block>>);

/// Struktur und Text der aktuellen Fassung, falls es eine gibt.
fn aus_bestand(daten: &Path, rw: &str, sprache: &str) -> Result<Option<Inhalt>> {
    let ordner = daten.join("rw").join(rw);
    let Ok(roh) = std::fs::read_to_string(ordner.join("fassungen.json")) else { return Ok(None) };
    let register: Fassungsregister = serde_json::from_str(&roh)?;
    let Some(f) = register.fassungen.last() else { return Ok(None) };
    let s: Struktur = serde_json::from_str(&std::fs::read_to_string(ordner.join(&f.id).join("struktur.json"))?)?;
    let t: Textdatei =
        serde_json::from_str(&std::fs::read_to_string(ordner.join(&f.id).join(format!("text-{sprache}.json")))?)?;
    Ok(Some((s.knoten, t.into_iter().map(|(k, v)| (k, v.b)).collect())))
}

/// Befund zu einer gespeicherten Fassung: zu wenig Text oder Stichtag in der Zukunft.
pub fn pruefe_fassung(rw: &str, f: &Fassung) -> Option<String> {
    if let Some(a) = f.textanteil
        && a < SPERRE {
            return Some(format!("{rw}/{}: nur {:.2} % des Quelltextes im Bestand", f.id, 100.0 * a));
        }
    let tag = f.quelle.celex.as_deref().and_then(crate::cellar::stichtag)?;
    let heute = chrono::Utc::now().with_timezone(&chrono_tz::Europe::Berlin).date_naive();
    (tag > heute).then(|| format!("{rw}/{}: Fassung gilt erst ab {tag}, steht aber als aktuelle im Bestand", f.id))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::cellar::{Geparst, parse};
    use crate::modell::Quelle;

    fn probe(saetze: usize) -> String {
        let absaetze: String = (1..=saetze)
            .map(|n| format!(r#"<div id="001.{n:03}"><p class="oj-normal">({n}) Satz Nummer {n} mit eigenem Inhalt.</p></div>"#))
            .collect();
        format!(
            r#"<html><body><table><tr><td><p class="oj-hd-ti">Amtsblatt</p></td></tr></table>
            <div class="eli-container">
              <div class="eli-main-title"><p class="oj-doc-ti">PROBEVERORDNUNG</p></div>
              <div class="eli-subdivision" id="art_1"><p class="oj-ti-art">Artikel 1</p>{absaetze}</div>
              <p class="oj-note">Eine Fussnote.</p>
            </div></body></html>"#
        )
    }

    fn ohne(mut g: Geparst, weg: usize) -> Geparst {
        for n in 1..=weg {
            g.texte.remove(&format!("001.{n:03}"));
        }
        g
    }

    #[test]
    fn vollstaendiger_text_ergibt_hundert_prozent() {
        let html = probe(3);
        let g = parse(&html).unwrap();
        let m = messen(&html, "de", &g.knoten, &g.texte);
        assert_eq!((m.fehlt, m.anteil()), (0, 1.0), "{:?}", m.proben);
        // Weggelassenes ist ausgewiesen, nicht verschwunden.
        assert_eq!(m.ausgenommen["Fussnoten"], 12);
        assert_eq!(m.ausgenommen["Kopfzeilen"], 9);
        assert_eq!(m.ausgenommen["Titel des Rechtsakts"], 15);
    }

    #[test]
    fn textverlust_haelt_die_uebernahme_an() {
        let html = probe(200);
        // 1 von 200 Saetzen: Warnung, aber Uebernahme.
        let anteil = bremse("probe", &html, "de", &ohne(parse(&html).unwrap(), 1)).unwrap();
        assert!((SPERRE..WARNUNG).contains(&anteil), "{anteil}");
        // 10 von 200: Schluss.
        let f = bremse("probe", &html, "de", &ohne(parse(&html).unwrap(), 10)).unwrap_err().to_string();
        assert!(f.contains("TEXTVERLUST") && f.contains("Nichts wird uebernommen"), "{f}");
        assert!(f.contains("Satz Nummer"), "die Luecke steht in der Meldung: {f}");
    }

    #[test]
    fn mehrfach_vorkommende_woerter_zaehlen_einzeln() {
        // "Satz" steht noch im Bestand - trotzdem fehlt es dort, wo der Absatz fehlt.
        let html = probe(2);
        let g = ohne(parse(&html).unwrap(), 1);
        let m = messen(&html, "de", &g.knoten, &g.texte);
        assert_eq!(m.fehlt, umfang("Satz Nummer 1 mit eigenem Inhalt"));
    }

    #[test]
    fn unbekanntes_markup_faellt_auf_statt_durchzurutschen() {
        let html = probe(3).replace(r#"<p class="oj-note">"#, r#"<p class="neu-2030">Unbekannter Absatz</p><p class="oj-note">"#);
        let g = parse(&html).unwrap();
        let m = messen(&html, "de", &g.knoten, &g.texte);
        assert_eq!(m.fehlt, umfang("Unbekannter Absatz"));
    }

    #[test]
    fn pruefung_meldet_luecke_und_vorzeitige_fassung() {
        let mut f = Fassung {
            id: "2025-01-17".into(),
            stand: String::new(),
            abgerufen: String::new(),
            quelle: Quelle { name: String::new(), url: String::new(), celex: Some("09999L0001-20250117".into()), hinweis: String::new() },
            etag: None,
            hash: String::new(),
            gueltig_bis: None,
            fundstellen: 1,
            textanteil: Some(1.0),
        };
        assert_eq!(pruefe_fassung("probe", &f), None);
        f.textanteil = Some(0.41);
        assert!(pruefe_fassung("probe", &f).unwrap().contains("41.00 %"));
        f.textanteil = None;
        f.quelle.celex = Some("09999L0001-29990101".into());
        assert!(pruefe_fassung("probe", &f).unwrap().contains("gilt erst ab"));
    }
}
