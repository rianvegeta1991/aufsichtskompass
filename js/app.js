// Gerüst und Router. Alle Adressen laufen über den Hash, damit Deep-Links auch auf
// GitHub Pages funktionieren (dort gibt es kein Rewrite auf index.html):
//   #/                       Start
//   #/bibliothek             Katalog
//   #/rw/dora/art/28/abs/4   Fundstelle im Viewer
//   #/suche/Informationsregister
//   #/themen  ·  #/themen/iks  ·  #/aenderungen  ·  #/quellen  ·  #/lesezeichen
// 404.html rechnet zusätzlich Pfad-Adressen (…/dora/art/28) in diese Hash-Form um.

import { el, leere, haenge, chip, datum, zahl, titel, kurz, tabelle, fehlerkarte, ton, externURL, textLaden, warnchip, exportknoepfe, VERBINDLICHKEIT, MODUS } from './ui.js';
import * as daten from './daten.js';
import * as nutzer from './nutzer.js';
import * as bibliothek from './bibliothek.js';
import * as viewer from './viewer.js';
import * as suche from './suche.js';
import * as matrizen from './matrizen.js';
import * as analyse from './analyse.js';
import * as news from './news.js';
import * as lernen from './lernen.js';
import * as start from './start.js';
import * as termine from './termine.js';
import { umfang } from './start.js';

export const APP_VERSION = '1.20';

const seite = document.getElementById('seite');

// ------------------------------------------------------------ Erscheinungsbild

function themaKnopfBeschriften() {
  const k = document.getElementById('thema-knopf');
  const w = nutzer.thema();
  const zeichen = { system: '◐', hell: '☀', dunkel: '☾' }[w];
  const wort = { system: 'Systemeinstellung', hell: 'Hell', dunkel: 'Dunkel' }[w];
  // Das Wort steht in einem eigenen Element: auf dem Handy blendet das CSS es aus,
  // sonst sprengt der Knopf den Kopf (gemessen: 164 px breit, Seite lief auf 407 px).
  leere(k).append(el('span', { 'aria-hidden': 'true' }, zeichen), el('span.knopf-wort', wort));
  k.setAttribute('title', `Erscheinungsbild: ${wort} – zum Wechseln klicken`);
  k.setAttribute('aria-label', `Erscheinungsbild: ${wort}. Zum Wechseln klicken.`);
}

function themaEinrichten() {
  nutzer.themaAnwenden();
  themaKnopfBeschriften();
  document.getElementById('thema-knopf').addEventListener('click', () => {
    const folge = { system: 'hell', hell: 'dunkel', dunkel: 'system' };
    nutzer.themaSetzen(folge[nutzer.thema()]);
    themaKnopfBeschriften();
  });
}

// ------------------------------------------------------------------ Navigation

// Gruppiert nach dem, was man tun will, nicht nach dem Bau der App. Die Adressen sind die
// alten - Meldepflichten und Rollen liegen weiter unter #/matrizen/....
const MENUE = [
  { pfad: '', name: 'Start', zeichen: '⌂' },
  { trenner: 'Nachschlagen' },
  { pfad: 'bibliothek', name: 'Bibliothek', zeichen: '▤', zahl: 'regelwerke' },
  { pfad: 'themen', name: 'Themen', zeichen: '◈', zahl: 'themen' },
  { pfad: 'suche', name: 'Suche', zeichen: '⌕' },
  { trenner: 'Arbeiten' },
  { pfad: 'matrizen/meldepflichten', name: 'Meldepflichten', zeichen: '⚑' },
  { pfad: 'matrizen/rollen', name: 'Rollen & Linien', zeichen: '☷' },
  { pfad: 'matrizen', name: 'Zusammenhänge', zeichen: '⊞' },
  { trenner: 'Aktuell' },
  { pfad: 'termine', name: 'Termine', zeichen: '◷', zahl: 'termine' },
  { pfad: 'newsfeed', name: 'Meldungen', zeichen: '◎' },
  { pfad: 'aenderungen', name: 'Textänderungen', zeichen: '⟳' },
  { trenner: 'Lernen' },
  { pfad: 'lernen', name: 'Lernbereich', zeichen: '✎' },
  { trenner: 'Eigenes' },
  { pfad: 'lesezeichen', name: 'Lesezeichen & Notizen', zeichen: '★' },
  { trenner: 'Über die Daten' },
  { pfad: 'quellen', name: 'Quellen & Betrieb', zeichen: '⚙' },
];

/** Welcher Menüpunkt gehört zur Adresse? Meldepflichten und Rollen haben einen eigenen. */
function menuepunkt(teile) {
  const zwei = teile.slice(0, 2).join('/');
  if (zwei === 'matrizen/zeitstrahl') return 'termine';
  return MENUE.some((m) => m.pfad === zwei) ? zwei : teile[0] || '';
}

// Untere Leiste im mobilen Format: die vier Hauptwege, dazu "Mehr" fuer die Schublade.
const TABBAR = [
  { pfad: '', name: 'Start', zeichen: '⌂' },
  { pfad: 'bibliothek', name: 'Bibliothek', zeichen: '▤' },
  { pfad: 'suche', name: 'Suche', zeichen: '⌕' },
  { pfad: 'themen', name: 'Themen', zeichen: '◈' },
];

function tabbarZeichnen(aktiv) {
  const leiste = document.getElementById('tabbar');
  leere(leiste);
  for (const m of TABBAR) {
    leiste.append(el('a', { href: '#/' + m.pfad, 'aria-current': aktiv === m.pfad ? 'page' : null },
      el('span.zeichen', { 'aria-hidden': 'true' }, m.zeichen),
      el('span', m.name)));
  }
  const mehr = el('button', { type: 'button', 'aria-expanded': 'false', 'aria-controls': 'nav' },
    el('span.zeichen', { 'aria-hidden': 'true' }, '☰'),
    el('span', 'Mehr'));
  mehr.addEventListener('click', () => {
    const offen = document.body.classList.toggle('nav-offen');
    mehr.setAttribute('aria-expanded', offen ? 'true' : 'false');
  });
  leiste.append(mehr);
}

/** Schublade schliessen, wenn daneben getippt wird. */
function schubladeSchliessen() {
  document.body.classList.remove('nav-offen');
  document.getElementById('nav-knopf').setAttribute('aria-expanded', 'false');
  const mehr = document.querySelector('#tabbar button');
  if (mehr) mehr.setAttribute('aria-expanded', 'false');
}

async function navZeichnen(aktiv) {
  const nav = document.getElementById('nav');
  const [k, th, te] = await Promise.all([daten.katalog(), daten.themen(), termine.liste()]);
  const zahlen = {
    regelwerke: k.regelwerke.length,
    themen: th.themen.length,
    termine: te.kommend.length,
  };
  leere(nav);
  for (const m of MENUE) {
    if (m.trenner) { nav.append(el('h2', m.trenner)); continue; }
    nav.append(el('a', {
      href: '#/' + m.pfad,
      'aria-current': aktiv === m.pfad ? 'page' : null,
    },
      el('span', { 'aria-hidden': 'true', style: 'width:1.1em;text-align:center' }, m.zeichen),
      el('span', m.name),
      m.zahl ? el('span.zahl', zahl(zahlen[m.zahl])) : null,
      m.stufe ? el('span.stufe', m.stufe) : null));
  }
  nav.append(el('p', { style: 'margin:22px 10px 0;font-size:.72rem;color:var(--color-text-muted)' },
    `Version ${APP_VERSION}`));
}

// ---------------------------------------------------------------------- Router

function adresse() {
  const roh = decodeURIComponent(location.hash.replace(/^#\/?/, ''));
  const teile = roh.split('/').filter((t) => t !== '');
  return { roh, teile };
}

// Scrollposition: Ein neuer Aufruf beginnt oben, Zurück/Vor kehrt an die alte Stelle
// zurück. Ohne das öffnete sich jede Seite auf der Höhe der vorigen. Jeder Eintrag im
// Verlauf bekommt eine Nummer; trägt er beim Ankommen schon eine, war es Zurück oder Vor.
if ('scrollRestoration' in history) history.scrollRestoration = 'manual';
const hoehen = new Map();
let verlaufNr = 0;
let hierNr = null;
addEventListener('scroll', () => { if (hierNr !== null) hoehen.set(hierNr, scrollY); }, { passive: true });

function scrollVorbereiten() {
  hierNr = null;
  const alt = history.state && history.state.nr;
  const nr = alt || `${Date.now()}-${++verlaufNr}`;
  if (!alt) history.replaceState({ ...(history.state || {}), nr }, '');
  scrollTo(0, 0);
  return { nr, ziel: alt ? hoehen.get(alt) : undefined };
}

function scrollAbschliessen({ nr, ziel }) {
  // Zwei Bilder warten: der Viewer springt im ersten selbst zur Fundstelle.
  requestAnimationFrame(() => requestAnimationFrame(() => {
    if (ziel !== undefined) scrollTo(0, ziel);
    hierNr = nr;
  }));
}

async function leiten() {
  const verlauf = scrollVorbereiten();
  const { teile } = adresse();
  const wurzel = teile[0] || '';
  await navZeichnen(menuepunkt(teile));
  tabbarZeichnen(wurzel);
  leere(seite).append(el('p.leer', el('span.lade', { 'aria-hidden': 'true' }), ' lädt …'));
  schubladeSchliessen();

  try {
    switch (wurzel) {
      case '': await start.zeigen(seite); break;
      case 'termine': await termine.zeigen(seite); break;
      case 'bibliothek': await bibliothek.zeigen(seite); break;
      case 'rw': await viewer.zeigen(seite, teile[1], teile.slice(2).join('/')); break;
      case 'suche': await suchseite(seite, teile.slice(1).join('/')); break;
      case 'themen': await themenseite(seite, teile[1]); break;
      case 'aenderungen': await aenderungsseite(seite); break;
      case 'lesezeichen': await lesezeichenseite(seite); break;
      case 'quellen': await quellenseite(seite); break;
      case 'newsfeed': await news.zeigen(seite, teile[1] || ''); break;
      case 'matrizen': await matrizen.zeigen(seite, teile[1] || ''); break;
      case 'lernen': await lernen.zeigen(seite, teile[1] || '', teile.slice(2).join('/')); break;
      default:
        leere(seite).append(fehlerkarte(`Die Adresse „${location.hash}" kennt die App nicht.`));
    }
  } catch (e) {
    console.error(e);
    const netz = e instanceof TypeError && /fetch|load|network/i.test(e.message);
    leere(seite).append(el('h1', 'Seite nicht geladen'),
      fehlerkarte(netz ? 'Die Daten sind gerade nicht erreichbar. Prüfe die Verbindung und versuche es noch einmal.'
        : 'Beim Laden der Daten ist etwas schiefgegangen.', netz ? null : e.message),
      el('button.knopf.haupt', { type: 'button', style: 'margin-top:12px', onclick: () => leiten() }, 'Erneut versuchen'));
  }
  document.getElementById('inhalt').focus({ preventScroll: true });
  scrollAbschliessen(verlauf);
}

// -------------------------------------------------------- Bestand und Ausbaustand

async function bestandsblock() {
  const k = await daten.katalog();
  const mitText = (await Promise.all(k.regelwerke.map(async (r) => ({ r, f: await daten.aktuelleFassung(r.id) })))).filter((x) => x.f);
  const original = mitText.filter((x) => x.r.modus === 'original');
  return [
    el('div.gitter.drei', { style: 'margin-bottom:18px' },
      kennzahl(zahl(k.regelwerke.length), 'Regelwerke im Katalog', '#/bibliothek'),
      kennzahl(zahl(original.length), 'davon im Originaltext'),
      kennzahl(zahl(mitText.length - original.length), 'davon eigene Zusammenfassungen'),
      kennzahl(zahl(mitText.reduce((s, x) => s + x.f.fundstellen, 0)), 'adressierbare Fundstellen')),
  ];
}

function ausbaustand() {
  return [el('h2', { style: 'margin-top:22px' }, 'Ausbaustand'), el('div.karte', { style: 'padding:12px' },
    tabelle(['Phase', 'Inhalt', 'Stand'], [
      phasenzeile('1', 'Fundament: Datenmodell, Design-Tokens hell/dunkel, Gerüst, Werkzeugkette', 'fertig'),
      phasenzeile('2', 'Bibliothek und Viewer: CELLAR-Konnektor, DORA (DE/EN) und Level-2-Rechtsakte, Solvency II (Richtlinie und DVO), AI Act, CRA, Data Act, Anhänge, Deep-Links, Suche, NIST SP 800-53 (1.196 Controls im Originaltext), KI-Omnibus und die beiden Solvency-II-Änderungsakte als eigene Einträge', 'fertig (Solvency II und AI Act in der konsolidierten Fassung, jeder EU-Text wird auf Vollständigkeit gemessen)'),
      phasenzeile('2b', 'Konnektor für gesetze-im-internet.de: VAG, BSIG, BDSG vollständig, HGB und AO als Auszug', 'fertig'),
      phasenzeile('2c', 'BaFin: MaGo für SII-VU und für kleine VU im Volltext, dazu die DORA-FAQ – Nutzungsbedingungen geprüft und dokumentiert', 'fertig (PDF-Werke wie MaRisk bleiben Zusammenfassung)'),
      phasenzeile('3', 'Eigene Zusammenfassungen zu 24 Werken ohne zulässigen Volltext: ISO-Normen (27001, 27002, 27005, 27017, 27018, 22301), COBIT 2019, ITIL 4, BSI C5, CSA CCM, NIST CSF 2.0, MaRisk, BaFin-Aufsichtsmitteilungen, EIOPA-Leitlinien, TIBER-DE, GoBD, COSO, IDW, ISAE 3402', 'fertig; je Werk steht dabei, was am Original abgeglichen ist und was nicht'),
      phasenzeile('4', 'Themenseiten mit Fundstellen, Beziehungsmodell, Matrizen, Heatmap, Meldepflichten, Rollen, Graph, Termine, CSV-Export', 'fertig'),
      phasenzeile('5', 'Tägliches Screening: 14 Feeds, Seitenüberwachung, neue Rechtsakte über SPARQL, Newsfeed, Protokoll', 'fertig'),
      phasenzeile('6', 'Änderungserkennung: wöchentlicher Abruf, geänderte Fundstellen, Archiv, Gegenüberstellung alt gegen neu', 'läuft, die Gegenüberstellung fehlt noch'),
      phasenzeile('7', 'Lernbereich: Lektionen, sechs Quiz-Arten, Fallstudie mit Entscheidungsbaum, Karteikarten, Cheat Sheets, Bestätigung', 'fertig'),
      phasenzeile('8', 'Härtung: ASVS-L2-Prüfung, CSP, SSRF-Leine, Löschfunktion, automatische Tests, Betriebsdoku', 'fertig (cargo audit offen)'),
    ]))];
}

function phasenzeile(nr, inhalt, stand) {
  const fertig = stand.startsWith('fertig');
  return [el('strong', nr), inhalt, chip(stand, fertig ? 'original' : stand === 'offen' ? '' : 'zusammenfassung')];
}

/**
 * Link auf eine Meldung aus dem Screening. Fremde Feeds liefern die Adresse,
 * deshalb erst durch `externURL`; ohne brauchbare Adresse bleibt der Titel als
 * Text stehen (Phase 8).
 */
function meldungslink(m, ...inhalt) {
  const u = externURL(m.url);
  return u
    ? el('a', { href: u, target: '_blank', rel: 'noopener noreferrer' }, ...inhalt)
    : el('span', { title: 'Die Quelle hat keine verwendbare Adresse mitgeliefert.' }, ...inhalt);
}

function kurzname(katalog, id) {
  const r = katalog.regelwerke.find((x) => x.id === id);
  return r ? r.kurzname : id;
}

function kennzahl(wert, beschriftung, ziel) {
  const inhalt = [el('div.kennzahl-titel', beschriftung), el('div.kennzahl', wert)];
  return ziel
    ? el('a.karte', { href: ziel, style: 'text-decoration:none;color:inherit' }, ...inhalt)
    : el('div.karte', ...inhalt);
}

// ------------------------------------------------------------------ Suchseite

async function suchseite(wurzel, frage) {
  titel(frage ? `Suche: ${frage}` : 'Suche');
  leere(wurzel);
  wurzel.append(el('div.kopfzeile', el('div.wachs',
    el('h1', 'Suche'),
    el('p.unterzeile', 'Durchsucht alle abgerufenen Fundstellen. Gewichtung nach BM25; Wortstämme, damit „Meldungen" auch „Meldung" findet.'))));

  const feld = el('input', {
    type: 'search', value: frage || '', style: 'width:100%;max-width:560px;padding:10px 12px',
    'aria-label': 'Suchbegriff', placeholder: 'z. B. Art. 28 DORA, § 32 VAG, Informationsregister',
  });
  const form = el('form', { onsubmit: (e) => { e.preventDefault(); location.hash = '#/suche/' + encodeURIComponent(feld.value); } },
    el('div.filterleiste', feld, el('button.knopf.haupt', { type: 'submit' }, 'Suchen')));
  const raum = el('div');
  wurzel.append(form, raum);
  if (!frage) {
    raum.append(el('p.leer', 'Begriff oder Fundstelle eingeben. Beispiele: ',
      el('a', { href: '#/suche/' + encodeURIComponent('Art. 28 DORA') }, 'Art. 28 DORA'), ' · ',
      el('a', { href: '#/suche/' + encodeURIComponent('§ 32 VAG') }, '§ 32 VAG'), ' · ',
      el('a', { href: '#/suche/Informationsregister' }, 'Informationsregister'), ' · ',
      el('a', { href: '#/suche/Ausstiegsstrategie' }, 'Ausstiegsstrategie'), ' · ',
      el('a', { href: '#/suche/Notfall' }, 'Notfall')));
    feld.focus();
    return;
  }

  raum.append(el('p.leer', el('span.lade', { 'aria-hidden': 'true' }), ' sucht …'));
  const t0 = performance.now();
  const [{ treffer, begriffe, durchsucht, dokumente }, direkt, wege] = await Promise.all([
    suche.suchen(frage, { sprache: nutzer.hol('sprache') }), suche.direkttreffer(frage), suche.wegweiser(frage)]);
  const dauer = Math.round(performance.now() - t0);

  leere(raum);
  if (direkt.length || wege.length) {
    raum.append(el('section.karte.direkt', { 'aria-label': 'Direkt dorthin' },
      el('h2', 'Direkt dorthin'),
      el('ul.schlicht', { style: 'margin:0' },
        direkt.map((d) => el('li',
          el('a', { href: `#/rw/${d.rw.id}${d.pfad ? '/' + d.pfad : ''}` }, el('strong', d.rw.kurzname), d.pfad ? ` · ${d.bezeichnung}` : ''),
          ' ', warnchip(d.rw),
          d.pfad ? null : el('span.punktzahl', ' ' + kurz(d.bezeichnung, 110)),
          d.fehlt ? el('span.punktzahl', ' ' + d.fehlt) : null)),
        wege.map((w) => el('li', el('a', { href: w.ziel }, el('strong', w.name)), el('span.punktzahl', ' ' + w.kurz))))));
  }
  raum.append(el('p.unterzeile', { style: 'margin:6px 0 10px' },
    `${zahl(treffer.length)} Treffer in ${zahl(dokumente)} Fundstellen aus ${durchsucht} Indexdateien · ${dauer} ms · Stämme: `,
    ...begriffe.map((b) => chip(b))));

  if (!treffer.length) {
    raum.append(el('p.leer', 'Nichts gefunden. Regelwerke mit der Einstufung „nicht relevant" bleiben außen vor.'));
    return;
  }
  const liste = el('div.karte');
  for (const t of treffer.slice(0, 80)) {
    liste.append(el('div.treffer',
      el('div.zeile',
        el('a.chip', { href: `#/rw/${t.regelwerk}`, style: 'text-decoration:none' }, t.kurzname),
        chip(t.modus === 'original' ? 'Originaltext' : 'Zusammenfassung', t.modus === 'original' ? 'original' : 'zusammenfassung'),
        warnchip(t.rw),
        el('span.punktzahl', `Punkte ${t.punkte.toFixed(2)} · ${t.gefunden.length}/${begriffe.length} Begriffe`)),
      el('h3', el('a', { href: `#/rw/${t.regelwerk}/${t.pfad}` }, t.bezeichnung)),
      el('p.ausschnitt', ...suche.hervorheben(t.ausschnitt, begriffe))));
  }
  raum.append(liste);
  if (treffer.length > 80) raum.append(el('p.unterzeile', { style: 'margin-top:10px' }, `Es werden die 80 besten von ${zahl(treffer.length)} Treffern gezeigt.`));
}

// ------------------------------------------------------------------ Themenseite

async function themenseite(wurzel, id) {
  const [th, k] = await Promise.all([daten.themen(), daten.katalog()]);
  leere(wurzel);

  if (id) {
    const t = th.themen.find((x) => x.id === id);
    if (!t) { wurzel.append(fehlerkarte(`Das Thema „${id}" gibt es nicht.`)); return; }
    titel(t.name);
    const name = (rwId) => (k.regelwerke.find((r) => r.id === rwId) || {}).kurzname || rwId;

    wurzel.append(
      el('div.kopfzeile', el('div.wachs',
        el('p.brotkrumen', el('a', { href: '#/themen' }, 'Themen'), ' › ', t.name),
        el('h1', t.name),
        el('p.unterzeile', t.kurz))),
    );
    if (t.zielbild) {
      wurzel.append(el('div.karte', el('h2', 'Zielbild'), el('p', { style: 'margin:0' }, t.zielbild)));
    }
    const raum = el('div');
    wurzel.append(raum);
    raum.append(el('p.leer', el('span.lade', { 'aria-hidden': 'true' }), ' Fundstellen werden gesammelt …'));

    const [{ stellen, regelwerke }, b] = await Promise.all([analyse.zuThema(id), analyse.beziehungen()]);
    const bez = await analyse.bezeichnungen(stellen);
    const passende = b.beziehungen.filter((x) => (x.themen || []).includes(id));

    leere(raum);
    const termineHier = (await termine.liste()).kommend.filter((x) => (x.themen || []).includes(id));
    if (t.pruefschwerpunkte || t.nachweise) {
      raum.append(el('div.gitter.zwei', { style: 'margin-top:14px' },
        t.pruefschwerpunkte ? el('div.karte',
          el('h2', 'Typische Prüfungsschwerpunkte'),
          el('ul', { style: 'margin:0;padding-left:1.1em' }, t.pruefschwerpunkte.map((p) => el('li', { style: 'margin:6px 0' }, p)))) : null,
        t.nachweise ? el('div.karte',
          el('h2', 'Typische Nachweise'),
          el('div', { style: 'display:flex;flex-wrap:wrap;gap:6px' }, t.nachweise.map((n) => chip(n)))) : null));
    }
    if (t.werkzeuge) {
      raum.append(el('div', { style: 'display:flex;flex-wrap:wrap;gap:8px;margin-top:14px' },
        t.werkzeuge.map((w) => el('a.knopf.haupt', { href: w.ziel }, w.name + ' →'))));
    }
    if (termineHier.length) {
      raum.append(el('section.karte', { style: 'margin-top:14px' }, el('h2', 'Kommende Termine'),
        el('ol.termine', termineHier.map((x) => termine.zeile(x, name, true)))));
    }

    // Erst was bindet, dann wie die Aufsicht es auslegt, dann Standards. Nicht mehr
    // angewandte Werke standen frueher unmarkiert dazwischen.
    const rwVon = (s) => k.regelwerke.find((x) => x.id === s.rw) || {};
    const ausser = (s) => (rwVon(s).warnung || {}).stufe === 'ausser-anwendung';
    const gruppen = [
      ['Verbindlich', (s) => rwVon(s).verbindlichkeit === 'bindend', true],
      ['Aufsichtspraxis und Leitlinien', (s) => ['auslegung', 'leitlinie'].includes(rwVon(s).verbindlichkeit), false],
      ['Freiwillige Standards', () => true, false],
    ];
    let offen = stellen.filter((s) => !ausser(s));
    const bloecke = [];
    for (const [g, passt, auf] of gruppen) {
      bloecke.push([g, offen.filter(passt), auf]);
      offen = offen.filter((s) => !passt(s));
    }
    bloecke.push(['Nicht mehr in Anwendung', stellen.filter(ausser), false]);
    const nachKatalog = (a, b2) => k.regelwerke.indexOf(rwVon(a)) - k.regelwerke.indexOf(rwVon(b2));
    const bezText = (s) => bez.get(`${s.rw}|${s.pfad}`) || s.pfad;

    raum.append(
      el('div.kartenkopf', { style: 'margin-top:22px' },
        el('h2', `Fundstellen zu diesem Thema (${stellen.length})`),
        stellen.length ? exportknoepfe(`thema-${id}`, ['Gruppe', 'Regelwerk', 'Fundstelle', 'Verbindlichkeit', 'Darstellung', 'Achtung', 'Adresse'],
          () => bloecke.flatMap(([g, l]) => l.map((s) => [g, name(s.rw), bezText(s),
            (VERBINDLICHKEIT[rwVon(s).verbindlichkeit] || [])[1] || '', (MODUS[rwVon(s).modus] || [])[1] || '',
            (rwVon(s).warnung || {}).text || '', location.href.split('#')[0] + `#/rw/${s.rw}/${s.pfad}`]))) : null),
      ...(stellen.length ? bloecke.filter(([, l]) => l.length).map(([g, l, auf]) => el('details.karte.gruppe', { open: auf || null },
        el('summary', el('strong', g), el('span.chip', String(l.length))),
        tabelle(['Fundstelle', 'Regelwerk', 'Darstellung'], [...l].sort(nachKatalog).map((s) => {
          const r = rwVon(s);
          const m = MODUS[r.modus] || ['', r.modus || '', ''];
          return [
            el('a', { href: `#/rw/${s.rw}/${s.pfad}` }, bezText(s)),
            el('span', el('a', { href: `#/rw/${s.rw}` }, name(s.rw)), ' ', warnchip(r)),
            chip(m[1], m[0])];
        })))) : [el('p.leer', 'Für dieses Thema sind noch keine einzelnen Fundstellen zugeordnet.')]),

      el('h2', { style: 'margin-top:22px' }, `Regelwerke, die das Thema berühren (${regelwerke.length})`),
      el('div.gitter.drei', regelwerke.map((r) => el('a.karte', { href: `#/rw/${r.id}`, style: 'text-decoration:none;color:inherit' },
        el('h3', { style: 'margin:0 0 4px' }, r.kurzname),
        el('p', { style: 'margin:0;font-size:.84rem;color:var(--color-text-muted)' }, kurz(r.langtitel, 110))))),
    );

    if (passende.length) {
      raum.append(
        el('h2', { style: 'margin-top:22px' }, `Beziehungen mit Bezug zu diesem Thema (${passende.length})`),
        el('div.karte', passende.map((x) => el('p', { style: 'margin:0 0 10px' },
          el('a', { href: `#/rw/${x.von.rw}${x.von.pfad ? '/' + x.von.pfad : ''}` }, `${name(x.von.rw)}${x.von.pfad ? ' · ' + x.von.pfad : ''}`),
          ' ', chip(analyse.TYP_NAME[x.typ] || x.typ, x.typ === 'spannungsfeld' ? 'warn' : ''), ' ',
          el('a', { href: `#/rw/${x.nach.rw}${x.nach.pfad ? '/' + x.nach.pfad : ''}` }, `${name(x.nach.rw)}${x.nach.pfad ? ' · ' + x.nach.pfad : ''}`),
          el('span', { style: 'display:block;font-size:.87rem;color:var(--color-text-muted);margin-top:3px' }, x.begruendung)))),
      );
    }

    raum.append(el('div.hinweis.phase', { style: 'margin-top:20px' },
      el('div', el('strong', 'Hinweis: '),
        'Zielbild, Prüfungsschwerpunkte und Nachweise sind eigene Einordnungen (KI-erstellt) und fachlich noch nicht abgenommen. ',
        'Aktuelle Meldungen zum Thema stehen im ', el('a', { href: '#/newsfeed' }, 'Screening'),
        ', Lerninhalte im ', el('a', { href: '#/lernen' }, 'Lernbereich'), '.')));
    return;
  }

  titel('Themenübersichten');
  wurzel.append(
    el('div.kopfzeile', el('div.wachs',
      el('h1', 'Themenübersichten'),
      el('p.unterzeile', `${th.themen.length} Themen. Sie liegen als Daten vor – ein neues Thema braucht keine Code-Änderung.`))),
    el('div.gitter.drei', th.themen.map((t) => {
      const n = k.regelwerke.filter((r) => (r.themen || []).includes(t.id)).length;
      return el('a.karte', { href: `#/themen/${t.id}`, style: 'text-decoration:none;color:inherit' },
        el('h3', { style: 'margin:0 0 4px' }, t.name),
        el('p', { style: 'margin:0 0 8px;font-size:.86rem;color:var(--color-text-muted)' }, t.kurz),
        chip(`${n} Regelwerke`));
    })),
  );
}

// -------------------------------------------------------------- Änderungsseite

async function aenderungsseite(wurzel) {
  titel('Textänderungen');
  const [ae, k, stand] = await Promise.all([daten.aenderungen(), daten.katalog(), news.abrufstand()]);
  const alle = [...(ae.ereignisse || [])].reverse();
  const echte = alle.filter((e) => e.art !== 'Erstaufnahme');
  const erste = alle.filter((e) => e.art === 'Erstaufnahme');
  leere(wurzel).append(
    el('div.kopfzeile', el('div.wachs',
      el('h1', 'Textänderungen'),
      el('p.unterzeile', 'Welche Fundstellen sich gegenüber der vorigen abgerufenen Fassung geändert haben. Die Gegenüberstellung alt gegen neu fehlt noch.'))),
    stand,
    ...(echte.length ? echte.map((e) => aenderungskarte(e, k)) : [el('p.leer', 'Noch keine Änderung festgestellt.')]),
    el('details.karte.gruppe', { style: 'margin-top:18px' },
      el('summary', el('strong', 'Erstmals aufgenommen'), el('span.chip', String(erste.length))),
      tabelle(['Regelwerk', 'aufgenommen am'], erste.map((e) => [
        el('a', { href: `#/rw/${e.regelwerk}` }, kurzname(k, e.regelwerk)), datum(e.zeitpunkt)]))),
  );
}

function aenderungskarte(e, k) {
  const rw = k.regelwerke.find((r) => r.id === e.regelwerk);
  const inhalt = el('div', el('p.unterzeile', 'lädt …'));
  const box = el('details.karte.gruppe',
    el('summary', el('strong', kurzname(k, e.regelwerk)), el('span', umfang(e)),
      rw && rw.modus === 'zusammenfassung' ? chip('eigene Zusammenfassung überarbeitet', 'zusammenfassung') : null,
      e.hinweis ? chip('auf konsolidierte Fassung umgestellt', 'zusammenfassung', e.hinweis) : null,
      el('span.punktzahl', { style: 'margin-left:auto' }, `festgestellt am ${datum(e.zeitpunkt)}`)),
    inhalt);
  let geladen = false;
  box.addEventListener('toggle', async () => {
    if (!box.open || geladen) return;
    geladen = true;
    try {
      // Neue und geänderte Fundstellen stehen in der neuen Fassung, entfallene nur in der alten.
      const neu = daten.knotenkarten((await daten.struktur(e.regelwerk, e.fassung)).knoten);
      const alt = (e.entfallen || []).length && e.vorherige
        ? daten.knotenkarten((await daten.struktur(e.regelwerk, e.vorherige)).knoten) : null;
      const benennen = (karten, id) => {
        const kn = karten && karten.nachId.get(id);
        if (!kn) return { text: id };
        const vater = kn.art === 'absatz' ? karten.eltern.get(kn.id) : null;
        return { text: (vater ? daten.bezeichnung(vater) + ', ' : '') + daten.bezeichnung(kn), pfad: kn.pfad };
      };
      const block = (wort, ids, karten, verlinken) => (ids && ids.length ? [el('h3', `${wort} (${ids.length})`),
        el('ul.schlicht', ids.map((id) => {
          const b = benennen(karten, id);
          return el('li', verlinken && b.pfad ? el('a', { href: `#/rw/${e.regelwerk}/${b.pfad}` }, b.text) : b.text);
        }))] : []);
      leere(inhalt).append(
        el('p.punktzahl', e.hinweis ? el('strong', e.hinweis + ' ') : null, `Fassung ${datum(e.fassung)}, vorher ${datum(e.vorherige)}.`,
          rw && rw.relevanz ? ` Einstufung: ${{ relevant: 'relevant', referenz: 'Referenz', nichtrelevant: 'nicht relevant' }[nutzer.relevanz(rw)]}.` : ''),
        ...block('Neu', e.neu, neu, true), ...block('Geändert', e.geaendert, neu, true), ...block('Entfallen', e.entfallen, alt, false));
    } catch (fehler) {
      geladen = false;
      leere(inhalt).append(el('p', 'Die Fundstellen ließen sich nicht laden.'));
    }
  });
  return box;
}

// ------------------------------------------------------------ Lesezeichenseite

async function lesezeichenseite(wurzel) {
  titel('Lesezeichen & Notizen');
  const k = await daten.katalog();
  const lz = nutzer.lesezeichen();
  const notizen = [];
  for (const r of k.regelwerke) {
    for (const n of nutzer.notizenZu(r.id)) notizen.push({ rw: r, ...n });
  }
  haenge(leere(wurzel),
    el('div.kopfzeile', el('div.wachs',
      el('h1', 'Lesezeichen & Notizen'),
      el('p.unterzeile', 'Bleibt ausschließlich auf diesem Gerät (localStorage). Nichts davon wird übertragen.'))),
    el('h2', { style: 'margin-top:14px' }, `Lesezeichen (${lz.length})`),
    lz.length
      ? el('div.karte', el('ul', { style: 'margin:0;padding-left:1.1em' }, lz.map((l) => el('li', { style: 'margin:5px 0' },
          el('a', { href: `#/rw/${l.rw}/${l.pfad}` }, l.bez),
          el('span.punktzahl', ' · ' + datum(l.zeit))))))
      : el('p.leer', 'Noch nichts gemerkt. Im Viewer auf „☆ merken" tippen.'),
    el('h2', { style: 'margin-top:20px' }, `Gemerkte Meldungen (${nutzer.newsGemerkt().length})`),
    nutzer.newsGemerkt().length
      ? el('div.karte', el('ul', { style: 'margin:0;padding-left:1.1em' },
          nutzer.newsGemerkt().map((m) => el('li', { style: 'margin:5px 0' },
            meldungslink(m, m.titel, ' ↗'),
            el('span.punktzahl', ' · ' + datum(m.zeit))))))
      : el('p.leer', 'Noch keine Meldung gemerkt.'),
    rueckmeldungsblock(),
    eigene_daten(),
    el('h2', { style: 'margin-top:20px' }, `Notizen (${notizen.length})`),
    notizen.length
      ? el('div.karte', notizen.map((n) => el('div', { style: 'padding:9px 0;border-bottom:1px solid var(--color-border)' },
          el('p', { style: 'margin:0 0 3px' }, el('strong', n.rw.kurzname), el('span.punktzahl', ' · Kennung ' + n.id)),
          el('p', { style: 'margin:0;white-space:pre-wrap' }, n.text))))
      : el('p.leer', 'Noch keine Notiz.'),
  );
}

/**
 * Eigene Daten: zeigen, mitnehmen, löschen (Phase 8).
 *
 * Der Auftrag verlangt möglichst wenige personenbezogene Daten und eine
 * Löschmöglichkeit. Wenige Daten sind es von Anfang an – es gibt kein Konto und
 * nichts verlässt das Gerät. Was fehlte, war der Knopf: hier ist er, samt
 * Auflistung dessen, was überhaupt gespeichert ist, und einer Rückfrage vor dem
 * Löschen. Danach wird die Seite neu gezeichnet, damit nichts Altes stehenbleibt.
 */
function eigene_daten() {
  const u = nutzer.umfang();
  const posten = [
    ['Lesezeichen', u.lesezeichen], ['Notizen', u.notizen], ['gemerkte Meldungen', u.meldungen],
    ['als gelesen markiert', u.gelesen], ['eigene Relevanz-Einstufungen', u.relevanz],
    ['Rückmeldungen', u.rueckmeldungen], ['Lektionen', u.lektionen],
    ['Quiz-Ergebnisse', u.quizze], ['Karteikarten', u.karten],
  ].filter(([, n]) => n > 0);

  return el('div.karte', { style: 'margin-top:20px' },
    el('h2', { style: 'margin-top:0' }, 'Eigene Daten'),
    el('p', { style: 'margin:0 0 8px;color:var(--color-text-muted)' },
      'Gespeichert wird ausschließlich im Browser dieses Geräts (localStorage), ohne Konto und ohne Übertragung. ',
      'Gespeichert sind zurzeit: ',
      posten.length ? posten.map(([t, n]) => `${n} ${t}`).join(', ') + '.' : 'nichts.'),
    el('div', { style: 'display:flex;gap:8px;flex-wrap:wrap' },
      el('button.knopf', {
        type: 'button',
        onclick: () => textLaden('aufsichtskompass-eigene-daten.json', nutzer.ausgeben()),
      }, '↓ Als JSON mitnehmen'),
      el('button.knopf', {
        type: 'button',
        onclick: () => {
          if (!confirm('Alle eigenen Daten auf diesem Gerät löschen? Lesezeichen, Notizen, '
            + 'Lernfortschritt und Einstellungen sind danach weg. Das lässt sich nicht rückgängig machen.')) return;
          nutzer.loeschen();
          ton('Alle eigenen Daten gelöscht.');
          leiten();
        },
      }, '✕ Alles löschen')));
}

/** Was der Nutzer als unpassend markiert hat - als Hinweis für die Taxonomie. */
function rueckmeldungsblock() {
  const alle = Object.values(nutzer.rueckmeldungen());
  if (!alle.length) return null;
  const abgelehnt = alle.filter((r) => r.wert === 'nicht');
  const zaehler = new Map();
  for (const r of abgelehnt) {
    for (const b of r.begriffe || []) {
      const wort = b.split(' (')[0];
      zaehler.set(wort, (zaehler.get(wort) || 0) + 1);
    }
  }
  const top = [...zaehler.entries()].sort((a, b) => b[1] - a[1]).slice(0, 12);
  return el('div', { style: 'margin-top:20px' },
    el('h2', `Rückmeldungen zur Relevanz (${alle.length})`),
    el('div.karte',
      el('p', { style: 'margin:0 0 8px' },
        `${alle.filter((r) => r.wert === 'relevant').length} als passend, ${abgelehnt.length} als unpassend markiert.`),
      top.length
        ? el('div',
            el('p', { style: 'margin:0 0 6px' }, 'Begriffe, die bei den unpassenden Meldungen gegriffen haben – sie sind die Kandidaten für eine schärfere Gewichtung in ', el('code', 'daten/taxonomie.json'), ':'),
            el('div', { style: 'display:flex;flex-wrap:wrap;gap:6px' },
              top.map(([w, n]) => chip(`${w} (${n}×)`))))
        : el('p.unterzeile', { style: 'margin:0' }, 'Noch keine unpassende Meldung markiert.')));
}

// ----------------------------------------------------------------- Quellenseite

async function quellenseite(wurzel) {
  titel('Quellen & Betrieb');
  const q = await daten.quellen();
  const k = await daten.katalog();
  const [bestand, stand] = await Promise.all([bestandsblock(), news.abrufstand()]);
  leere(wurzel);
  wurzel.append(
    el('div.kopfzeile', el('div.wachs',
      el('h1', 'Quellen & Betrieb'),
      el('p.unterzeile', 'Je Quelle: Abrufweg, Format, Nutzungsbedingung, Kosten. Alles hier ist kostenlos und ohne Anmeldung nutzbar.'))),
    stand,
    ...bestand,
    el('div.karte', { style: 'padding:12px' },
      tabelle(['Regelwerk', 'Abrufweg', 'Kennung', 'Sprachen', 'Nutzung', 'Kosten', 'Aktiv'],
        q.konnektoren.map((c) => [
          el('a', { href: `#/rw/${c.regelwerk}` }, kurzname(k, c.regelwerk)),
          c.typ,
          el('code', c.celex || c.kennung || '–'),
          (c.sprachen || []).join(', ').toUpperCase(),
          q.nutzungsbedingungen[c.nutzung] ? kurz(q.nutzungsbedingungen[c.nutzung], 90) : c.nutzung || '–',
          'kostenlos',
          c.aktiv === false ? chip('inaktiv') : chip('aktiv', 'original')]))),
    el('h2', { style: 'margin-top:22px' }, 'Konnektortypen'),
    el('div.karte', el('dl.begriffe',
      Object.entries(q.typen).flatMap(([t, b]) => [el('dt', el('code', t)), el('dd', b)]))),
    el('h2', { style: 'margin-top:22px' }, 'Betrieb'),
    el('div.karte',
      el('p', el('strong', 'Abruf und Indexbau: '), 'Das Werkzeug ', el('code', 'kompass'), ' (Rust) unter ', el('code', 'werkzeug/'),
        ' holt die Quellen, erkennt Änderungen über ETag und Hash, schreibt neue Fassungen nach ', el('code', 'daten/'),
        ' und baut die Suchindizes. Befehle: ', el('code', 'kompass abruf'), ', ', el('code', 'kompass index'), ', ', el('code', 'kompass pruefen'), '.'),
      el('p', el('strong', 'Warum nicht direkt EUR-Lex: '), 'Die Weboberfläche von EUR-Lex weist automatisierte Abrufe über eine WAF ab (HTTP 202, leerer Körper). Der amtliche Dienst CELLAR liefert dieselben Fassungen mit ETag und Last-Modified.'),
      el('p', el('strong', 'Level-2-Rechtsakte: '), 'Die zwölf Rechtsakte zu DORA wurden nicht von Hand gepflegt, sondern über den SPARQL-Dienst des Amts für Veröffentlichungen ermittelt (Rechtsgrundlage CELEX 32022R2554).'),
      el('p', { style: 'margin:0' }, el('strong', 'Diese Seite ist statisch: '), 'Sie liest nur JSON-Dateien. Zwei GitHub-Actions-Aufträge schreiben die Daten ins Repository: täglich das Screening der Meldungen, wöchentlich der Abgleich der Regelwerkstexte.')),
    el('h2', { style: 'margin-top:22px' }, 'Sicherheit & Datenschutz'),
    el('div.karte',
      el('p', el('strong', 'Keine Konten, keine Übertragung: '),
        'Es gibt keine Anmeldung, keine Cookies und keine Zählpixel. Lesezeichen, Notizen, Relevanz-Einstufungen und Lernfortschritt bleiben im Speicher dieses Browsers. ',
        el('a', { href: '#/lesezeichen' }, 'Dort'), ' stehen sie zum Mitnehmen als JSON und zum Löschen bereit.'),
      el('p', el('strong', 'Keine Drittinhalte: '),
        'Die Seite lädt ausschließlich eigene Dateien – kein CDN, keine Schrift von außen. Durchgesetzt wird das über eine Content-Security-Policy mit ',
        el('code', "default-src 'none'"), '.'),
      el('p', el('strong', 'Abrufe an der Leine: '),
        'Das Werkzeug ruft nur Adressen ab, die in ', el('code', 'quellen.json'),
        ' unter ', el('code', 'erlaubte_hosts'), ' stehen – über https, ohne Adressliterale, und auch nach einer Umleitung wird erneut geprüft (Schutz vor SSRF).'),
      el('p', { style: 'margin:0' }, el('strong', 'Nachzulesen: '),
        'Die Prüfung nach OWASP ASVS Level 2 steht als ', el('code', 'SICHERHEIT.md'),
        ' im Repository, der Betrieb samt Sicherung und Wiederherstellung als ', el('code', 'BETRIEB.md'), '.')),
    ...ausbaustand(),
  );
}

// ------------------------------------------------------------------- Aufsetzen

function suchfeldEinrichten() {
  const form = document.getElementById('kopf-suche');
  const feld = document.getElementById('suchfeld');
  form.addEventListener('submit', (e) => {
    e.preventDefault();
    const q = feld.value.trim();
    if (q) location.hash = '#/suche/' + encodeURIComponent(q);
  });
  addEventListener('keydown', (e) => {
    if (e.key === '/' && document.activeElement.tagName !== 'INPUT' && document.activeElement.tagName !== 'TEXTAREA') {
      e.preventDefault();
      feld.focus();
    }
  });
}

function navKnopfEinrichten() {
  const k = document.getElementById('nav-knopf');
  k.addEventListener('click', () => {
    const offen = document.body.classList.toggle('nav-offen');
    k.setAttribute('aria-expanded', offen ? 'true' : 'false');
  });
}

function schubladeEinrichten() {
  document.addEventListener('click', (e) => {
    if (!document.body.classList.contains('nav-offen')) return;
    if (e.target.closest('#nav') || e.target.closest('#tabbar button') || e.target.closest('#nav-knopf')) return;
    schubladeSchliessen();
  });
  addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && document.body.classList.contains('nav-offen')) schubladeSchliessen();
  });
}

function serviceWorker() {
  if (!('serviceWorker' in navigator) || location.protocol === 'file:') return;
  navigator.serviceWorker.register('sw.js').catch(() => { /* ohne Offline-Kopie läuft die App auch */ });
}

// Der Sprunglink darf den Hash nicht ändern - daran hängt die Adresse der Seite.
document.querySelector('.sprung').addEventListener('click', (e) => {
  e.preventDefault();
  document.getElementById('inhalt').focus();
});

nutzer.besuchMerken();
themaEinrichten();
suchfeldEinrichten();
navKnopfEinrichten();
schubladeEinrichten();
document.getElementById('fuss-version').textContent = `Version ${APP_VERSION}`;
addEventListener('hashchange', leiten);
leiten();
serviceWorker();

// Für die Konsole: suche.proben() prüft den Gleichlauf der Stammbildung mit dem Werkzeug.
window.kompass = { suche, daten, nutzer, ton, APP_VERSION };
