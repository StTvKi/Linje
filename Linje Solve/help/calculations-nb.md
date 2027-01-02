# Brukerveiledning for Linje Solve

I **Hjelp** kan du bytte mellom **Brukerveiledning** og **Skrive beregninger**. Der finner du eksempler du kan kopiere.

Linje Solve starter som standard med en tom notatbok. Skriv notater og beregninger i samme dokument. Resultatene vises ved siden av teksten og oppdateres når du endrer en verdi. Du kan bruke programmet uten å lagre notatboken.

Velg **Hjelp → Åpne eksempelnotatbok** for å prøve kursbudsjettet i en ulagret kopi. Vil du se eksemplet hver gang du starter Solve, slår du på **Innstillinger → Filer → Vis eksempel ved oppstart**.

Nye notatbøker får endelsen `.solve`. Du kan åpne en eksisterende `.tall`-fil og lagre den på samme sted. Bruk **Lagre som** for å lage en egen `.solve`-kopi.

Bruk **Verktøy** øverst til venstre for å vise eller skjule verktøypanelet. Åpner du verktøyene i PDF-visning, kommer du tilbake til delt visning.

Klikk eller dra bryteren øverst for å velge **Kilde**, **Delt** eller **PDF**. I smale vinduer kan du holde pekeren over ikonene for å se navnene. **Tilpass** følger vinduet. Når du zoomer inn eller ut, beholdes prosenten selv om du endrer vindusstørrelsen eller viser og skjuler paneler. Klikk på zoomteksten for fast 100 % med ett skjermpunkt per PDF-punkt. Bruk tilpassingsknappen for å gå tilbake.

Verktøyvinduer og innstillinger åpnes i én av to størrelser, avhengig av innholdet. Dra i nedre høyre hjørne for å endre størrelsen. I lange skjemaer kan du rulle i innholdet mens knappene nederst står i ro.

I et nytt, tomt dokument kan du åpne en av de fem siste filene. **Tøm listen** fjerner bare snarveiene. Legg til innhold for å aktivere PDF-eksport. Hold pekeren over en understreket feil for å lese forklaringen.

Velg **Vis → Forslag** eller trykk **F2** for å vise eller skjule forslag. Esc lukker raden. Skriv de to første bokstavene i en funksjon eller et tidligere navn. Klikk på et forslag eller velg det første med Tab. Eksempelet følger funksjonen du skriver. Prøv round( eller convert( for å se argumentene.

## Velg hva du vil dele

- **Regn videre senere.** Lagre `.solve`-filen med linjen `// tall-layout`. Endre én verdi og kontroller enheter, resultater og diagram før du deler filen.
- **Bruk tallene i en tekst.** Velg **Rediger → Kopier dokument som Markdown** for en kopi med faste verdier. Kopier på nytt hvis du endrer beregningene i Linje Solve.
- **Publiser.** Kontroller synlige formler, kolonnenavn og avrunding i forhåndsvisningen. Sett notatboken inn i Binder for å lage en bok, eller eksporter en egen PDF. Prøv å kopiere viktige tall fra den ferdige filen.

## Kom i gang

Velg **Ny notatbok**. Skriv én beregning per linje og behold den tomme linjen før Mva.

```text
# Kostnadsoverslag
Arbeid = 7,5 * 820 kr
Materialer = 1 250 kr
! Delsum = sum()

Mva = Delsum * 25%
! Total = Delsum + Mva
```

Marker en formel for å bruke den på nytt. Kopier, klipp ut og lim inn med ⌘C, ⌘X og ⌘V på Mac eller Ctrl+C, Ctrl+X og Ctrl+V i Windows. Velg **Rediger → Kopier dokument som Markdown** for å dele resultatene uten formler.

Endre `7,5` til `8`. Totalen øker fra **9 250,00 kr** til **9 762,50 kr**. Klikk på resultatet for å kopiere det. Plasser markøren på en gruppesum for å se hvilke linjer den omfatter. Velg **Hjelp → Skrive beregninger** for flere eksempler.

## Utseende

Under **Innstillinger → Utseende** kan du velge **System** for å følge maskinens innstilling, eller velge **Lys** eller **Mørk**. **Høy kontrast** gir hvit tekst på svart bakgrunn og gule markeringer. **Kontor** gir lys bakgrunn og en skrifttype uten seriffer i kildefeltet.

Prøv **Midnatt** med kostnadsoverslaget ovenfor. I `Mva = Delsum * 25%` har navnet, referansen, regnetegnet og tallet ulike farger på mørk bakgrunn. Referanser er blå, funksjoner rosa og enheter gylne. Kildefeltet fremhever også innstillinger for diagrammer og kolonner.

Tema og tekststørrelse i kildefeltet påvirker ikke beregningene, sideoppsettet eller PDF-en.

## Innstillinger og språk

Åpne **Innstillinger** med ⌘, på Mac eller Ctrl+, på Windows. Velg engelsk eller norsk bokmål. Datoformatet kan følge språket eller være norsk (18.12.2026), amerikansk (12/18/2026) eller ISO 8601 (2026-12-18). Valget gjelder automatiske datoer.

Under **Filer** kan du velge standardmappe og foreslått filnavn for nye notatbøker. Bruk den første overskriften med eller uten dagens dato, eller behold **Uten navn.solve**. Du kan endre både navn og mappe når du lagrer.

## Kombiner notater og beregninger

Skriv vanlig tekst direkte. Bruk `=` når Linje Solve skal varsle om en ufullstendig beregning. Med `// 2 + 2` vises uttrykket som tekst uten at prefikset følger med på utskriften. Både norsk og engelsk kan brukes i notatboken.

| Skriv | Hva skjer |
| --- | --- |
| `Timer = 7,5` | Gir verdien navnet Timer. |
| `Lønn = Timer * 900 kr` | Henter verdien fra linjen over. |
| `Lønn + 25%` | Legger til 25 prosent. |
| `Lønn * 25%` | Beregner bare andelen. |
| `ans / 2` | Halverer det forrige resultatet. |
| `round(10 / 3; 2)` | Avrunder verdien til to desimaler før videre bruk. |

Bruk mellomrom som tusenskilletegn. Både komma og punktum fungerer som desimaltegn. Bruk parenteser for å samle uttrykk, for eksempel `100 / (2 * 5)`.

En tom linje, en overskrift, et notat eller et fremhevet resultat med `!` avslutter gruppen. Med tomme parenteser bruker `sum()`, `average()`, `min()` og `max()` den aktive gruppen. Tidligere navn er fortsatt tilgjengelige.

## Endre navn og kopiere beregninger

Merk navnet der du har definert det, og skriv det nye navnet. Linje Solve oppdaterer beregninger og diagrammer som viser til verdien. Notater med samme ord blir stående.

Kopier hele beregningslinjer og lim dem inn på en ny linje. Linje Solve gir duplikater egne navn, for eksempel `Timer_2`, og oppdaterer referansene i kopien. Referanser til verdier utenfor blokken peker fortsatt på de opprinnelige verdiene. Kontroller tvetydige uttrykk og eksisterende feil. Bruk **Angre** for å gå tilbake.

## Enheter, valuta og priser

| Skriv | Resultat |
| --- | --- |
| `2 kg + 250 g` | 2,25 kg |
| `72 m² × 36000 kr/m²` | 2 592 000,00 kr |
| `500 kr med 20% rabatt` | 400,00 kr |
| `25% av 800 kr` | 200,00 kr |

Skill mellom store og små bokstaver i enheter. `mil` er 10 km. Bruk `mi` for engelske mil, `galUS` for amerikanske gallon og `galUK` for britiske. Skriv `10 Δ°C` for en temperaturforskjell og `10 °C` for en temperatur. `convert(10; km; mi)` omregner 10 km til engelske mil.

Skriv enhetspriser uten mellomrom rundt skråstreken, som i `kr/m²`. Bruk samme valuta i hele beregningen. Linje Solve henter ikke valutakurser.

## Tabeller og diagrammer

Velg **Kolonnenavn** for hele dokumentet eller **Denne tabellen** for en enkelt gruppe. Kopier også linjen med `// @columns` for å beholde lokale overskrifter. Legg en fotnote ved navnet med `Rot[^1] = sqrt(9)` og skriv `[^1]: Kvadratrot.` på en egen linje.

Velg **Diagrammer**, merk beregningene og bruk pilene for å endre rekkefølgen. Nye diagrammer legges til slutt slik at beregningsgruppene beholder resultatene. Plasser markøren på diagramlinjen og åpne verktøyet igjen for å oppdatere den. Høyreklikk på et navngitt resultat for å sette inn et diagram direkte.

Bruk **Funksjoner** for å velge tidligere resultater, redigere argumenter og se svaret. **Regn om enheter** lar deg endre en omregning. **Fotnote** viser teksten ved beregningen. I **Oversikt** kan du velge overskrifter, navngitte verdier, diagrammer eller noter. Søk i listen, sett inn en referanse til en tidligere beregning eller kopier en fast verdi. Dra i skillelinjene for å endre bredden på oversikten, redigeringsfeltet og forhåndsvisningen. Verdiene må ha samme enhet. Prøv å endre en av verdiene i eksemplet.

```text
Nord = 120 kr
Sør = -35 kr
Total = Nord + Sør
// @chart Nord, Sør, Total
```

Hvis du markerer en del av et tall eller en navngitt referanse, bruker **Funksjoner** og **Regn om enheter** hele tallet eller referansen.

I **Funksjoner** kan du skrive ferdig argumentet og gå til neste felt. Hvis uttrykket er ufullstendig, ser du hva du må rette nederst i vinduet. Klikk på en forkortet melding for å lese hele teksten.

Bruk opptil 64 verdier i et stolpediagram. Bruk `// @line Jan, Feb, Mar` for en linje eller `// @grouped JanPlan, JanFaktisk, FebPlan, FebFaktisk` for stolper i par. De to siste krever 2–8 verdier. Diagrammet følger beregningene i forhåndsvisning og PDF. Markdown-eksporten inneholder en liste med faste resultater.

## Finn og forhåndsvis

Trykk ⌘F på Mac eller Ctrl+F på Windows. Trykk Enter for neste treff og Shift+Enter for forrige. Esc går tilbake til notatboken.

Åpne **Finn og erstatt** med ⌥⌘F på Mac eller Ctrl+H i Windows. **Erstatt** endrer gjeldende treff. **Erstatt alle** endrer alle treff i teksten, også i navn og formler. Du kan angre hele endringen i ett trinn. Kontroller resultatene etterpå. Vil du gi en beregning nytt navn og oppdatere referansene, endrer du navnet direkte på definisjonslinjen.

Velg **Delt** eller **PDF** for å se sidene. Hold ⌘ eller Ctrl mens du ruller over siden for å zoome. Klikk på synkronisering i statuslinjen for å rulle feltene sammen eller hver for seg. Klikk på en linje for å finne den i det andre feltet.

## Lagre og gjenopprett

Lagre notatboken som en UTF-8-fil med endelsen `.solve`. Behold den valgfrie linjen med `// tall-layout`. Den inneholder oppsett og kolonnenavn.

**Autolagring** oppdaterer en lagret fil etter omtrent 1,5 sekunder uten redigering. Nye og gjenopprettede notatbøker må lagres manuelt først. Et lokalt utkast beskytter endringene også når autolagring er av. Ved **Utkast · Prøv igjen** bør du lagre en kopi i en skrivbar mappe med én gang.

Når du lukker eller erstatter en notatbok med ulagrede endringer, velger du **Lagre**, **Ikke lagre** eller **Avbryt**. Dette gjelder også mens du venter på autolagring. Slår du av autolagring, avbrytes en planlagt lagring. **Ulagrede endringer** vises til filen er oppdatert.

## Sammenlign versjoner

Velg **Filen er endret på disken…** og bla gjennom forskjellene mellom teksten i vinduet og den lagrede filen. **Lagre en kopi…** beholder begge versjonene. **Last inn på nytt** forkaster ulagrede endringer. **Overskriv** erstatter filen på disken. **Avbryt** lar notatboken stå åpen.

Velg **Finn original…** hvis du har flyttet eller gitt nytt navn til den samme uendrede filen. Bruk **Lagre som…** for å lagre et annet sted.

## PDF-metadata og kontroll

Velg **Oppsett og eksport → Avanserte innstillinger → PDF-metadata** for å overstyre automatisk tittel eller angi forfatter, organisasjon, emne, kommaseparerte nøkkelord, opphavsrett, dokumentnummer og revisjon. Lagre notatboken for å beholde feltene i oppsettet. Eldre versjoner av Linje Solve kan vise en ukjent oppsettslinje som tekst. Feltene lagres i PDF-egenskapene og XMP.

Før lagring åpner Linje den ferdige PDF-en på nytt i minnet og kontrollerer sidetall, sideformat, metadata og innebygde skrifttyper, også i innlagte sider. Ved feil stopper eksporten og en eventuell tidligere fil beholdes. Kontrollen sertifiserer ikke PDF/A, PDF/UA eller PDF/X. Det lokale MCP-verktøyet **inspect_pdf** viser metadata, språk, om XMP finnes, skrifttyper, antall lenker og om en lagret PDF har bokmerker.

Revisjonen i PDF-egenskapene er uavhengig av versjonsnummeret du skriver på siden. Kontroller begge før publisering. Hvis revisjonen er fylt ut, tar arkivkopien med en beskrivelse av XMP-feltet. Opplysningene kan leses lokalt. Hold sensitive opplysninger utenfor disse offentlige feltene.

## Lag en arkivkopi

Velg **Arkiv → Eksporter PDF/A-2b…** for å lagre en arkivkopi av gjeldende dokument. Valget gjelder bare denne eksporten. Ta vare på den redigerbare originalen separat.

Linje bygger inn en sRGB-fargeprofil og kontrollerer arkivmetadata og ressurser før lagring. Bildekanter kan se litt annerledes ut fordi PDF/A slår av interpolering av bilder. Krever arkivet dokumentasjon på samsvar, kan du validere den ferdige filen med PDF/A-2b-profilen i veraPDF.

## Lag en trykkopi

Velg **Arkiv → Eksporter PDF/X-4…**. Velg trykkeriets CMYK-profil for riktig papir og trykkmetode (.icc eller .icm), og lagre en egen PDF. Linje bygger inn profilen og beholder fargestyrt RGB-innhold for konvertering hos trykkeriet.

Sideformatet blir ferdig beskåret størrelse. Linje legger ikke til utfall eller skjæremerker. Lenketekst er synlig, men lenkene er ikke aktive i trykkopien. Be trykkeriet kontrollere filen før trykk, særlig hvis de krever utfall eller bare CMYK.

Fargene kan se annerledes ut når PDF-leseren simulerer trykk, særlig der gjennomsiktige lag overlapper. Kontroller den lagrede trykkopien med trykkeriets profil. Be om prøvetrykk når fargene er avgjørende.

Les **Trykkontroll for PDF/X-4** før du lagrer. Sjekk ferdigformat, trykkprofil, registrerte fargerom og innebygde skrifttyper. Se over sidene med gjennomsiktighet eller ufullstendig kontroll. Linje måler hvert bilde i størrelsen det får på trykk. Under 300 ppi kan du vurdere et bilde med flere piksler eller gjøre bildet mindre i dokumentet. Følg trykkeriets råd om oppløsning.

Du kan fortsette etter et råd eller avbryte før PDF-en skrives. Feil i blant annet trykkprofil eller innebygging av skrifttyper stopper eksporten.

Hvis Linje avviser profilen, be trykkeriet om en komplett CMYK-trykkprofil i ICC v2- eller v4-format. Med det lokale verktøyet **inspect_pdf** kan du sjekke **pdf_details.print** i den lagrede kopien. Sammenlign **profile.sha256** med kontrollsummen til profilen fra trykkeriet. I en trykkopi fra Linje skal **trim_matches_media_pages** være lik antall sider.

## Leserekkefølge i PDF

Eksporterte PDF-er er ennå ikke testet manuelt med VoiceOver på macOS eller NVDA på Windows. Automatiske kontroller undersøker dokumentstrukturen. Hvordan skjermleserne leser opp innholdet og håndterer navigering, er fortsatt uavklart.

Ved eksport får overskrifter og avsnitt automatisk PDF-tagger for skjermlesere. Titler i notatboka får taggen H1 og tilhørende seksjoner H2. Seksjoner før første tittel får H1 slik at leseren kan navigere også i notatbøker uten tittel. Overskriftene ser ut som før på papiret. Hver beregningsrad leses én celle om gangen, også når teksten går over flere linjer. Gjentatte topp- og bunntekster holdes utenfor leserekkefølgen.

Beregningstabeller har egne tagger for kolonneoverskrifter og dataceller, også ved sideskift. Bruk beskrivende kolonnenavn slik at det blir lettere å forstå hver verdi. Aktive lenker merkes for navigasjon.

Bakgrunner og tabellstreker holdes utenfor leserekkefølgen. Forklar viktige trender i tekst og ta med verdiene når et diagram skal kunne forstås uten å se det.

Linje legger til Unicode-tabeller for MacRoman og støttede asiatiske tegnsett når skriften mangler en slik tabell. På macOS bruker Linje også teksten bak enkelttegn til å fylle hull i Unicode-tabellene for enkelte TrueType-skrifter. Linje hopper over tvetydige tilfeller. Dette hjelper PDF-lesere med søk og kopiering. I **inspect_pdf** viser **fonts_without_to_unicode** hvilke skrifter som mangler en eksplisitt tabell.

Feltet **tagged** i **inspect_pdf** viser om PDF-en har en taggstruktur. Under **pdf_details.headings** viser **by_level** antall overskrifter på hvert nivå fra H1 til H6 i hele filen. **level_jumps** teller sprang over nivåer. **first_jump** viser hvor det første spranget er. Er **headings** null, mangler strukturen eller kan ikke leses. Kontroller leserekkefølgen med en skjermleser før deling.

## Oppsett og eksport

I **Oppsett og eksport** kan du klikke på hver av de tre overskriftene for å åpne og lukke delene uavhengig av hverandre.

Velg **Oppsett og eksport → Dokumentstil → Standarder for nye notatbøker…** for å angi stil, papirstørrelse, sideretning, desimaler og om beregningene skal vises. Den åpne notatboken forblir uendret.

Bruk valgene direkte under **Dokumentstil** for å endre stil, papirstørrelse og sideretning i den åpne notatboken. Nye notatbøker starter med **Contemporary** og to desimaler hvis du ikke har valgt en annen standard. Annenhver rad har en lys salviegrønn bakgrunn som gjør det lettere å følge tallene. Eksisterende notatbøker uten lagret oppsett beholder **Technical**.

I samme del styrer **Vis beregninger** om formelkolonnen vises. Under **Desimaler** velger du automatisk visning eller 0–12 desimaler. Visningen endrer ikke presisjonen i senere beregninger. Under **Dokumentstruktur** velger du nummerering av overskrifter, tittelside og innholdsfortegnelse.

Åpne **Topptekst og bunntekst** for å redigere feltene til venstre, i midten og til høyre. Klikk på **+** ved feltet for å sette inn `{date}`, `{filename}`, `{page}` eller `{pages}`. Prøv `Side {page} av {pages}` eller tøm feltene for å skjule sidetall. Velg `{pdf.author}` for å bruke forfatteren fra **Rediger PDF-metadata**.

Under **Avanserte innstillinger → Dokumentspråk** kan du beholde visningsspråket eller velge norsk bokmål eller engelsk for eksport til PDF og Word. Her finner du også **Typografi**, **Bokstavavstand**, **Marger** og **PDF-metadata**. Bruk nullstillingsknappen for å gjenopprette standardverdien for ett felt.

Tabeller som går over flere sider, får gjentatte kolonnenavn.

Klikk på den første feilmeldingen i statuslinjen for å markere linjen. Klikk på antall feil eller trykk ⌘4 på Mac eller Ctrl+4 i Windows for å åpne **Feil i dokumentet** nederst i vinduet. Velg en feil for å gå til linjen. Bruk **Kopier** for én feil, **Kopier alt** for hele listen eller **Lagre rapport…** for en egen tekstfil.

Rett den første feilen og sjekk linjene som bruker resultatet på nytt før du deler beregningen. I kostnadsoverslaget under **Kom i gang** bør du kontrollere både Delsum og Total når du endrer timetallet. En tidligere Markdown-kopi beholder de gamle verdiene.

Åpne **Oppsett og eksport** med ⌘E på Mac eller Ctrl+E i Windows. Klikk på **Eksporter PDF** for å lagre sidene slik de vises i forhåndsvisningen. Pilen ved siden av knappen gir deg PDF, PDF/A-2b, PDF/X-4, **Word-dokument** og **Markdown**. Du finner de samme formatene i **Arkiv**.

**Word-dokument** lagrer en egen redigerbar DOCX-fil med tabeller, noter og diagrammer som bilder. **Vis beregninger** styrer om formelkolonnen er med. Word beregner sideskiftene på nytt. **Markdown** lagrer faste resultater i en MD-fil. Velg **Rediger → Kopier dokument som Markdown** for å lime dem inn i Linje Writer. Behold notatboken og eksporter på nytt når tallene endres. Fortsetter du eksporten med feil, vises **—** i stedet for resultatet på disse linjene.

| Eksempel | Notatbok | Markdown |
| --- | --- | --- |
| Kursbudsjett | [Studio.solve](../examples/Studio.solve) | [Studio.md](../examples/Studio.md) |
| Enheter og fotnoter | [Measurements.solve](../examples/Measurements.solve) | [Measurements.md](../examples/Measurements.md) |

## Arbeid med Codex

Be for eksempel om «Bruk Linje Solve via MCP til å beregne areal og pris på gulv. Lever notatbok og PDF.» Codex skriver forklaringer og navngitte formler. Linje Solve regner ut resultatene. Be Codex kontrollere enheter, resultater og forhåndsvisning før lagring og PDF-eksport. Ved redigering skal Codex bevare oppsettet. Be om en kopi av et diagram eller bruk `export_results` til å hente navngitte verdier. Kontroller en utfylt mal før du lagrer kopien. Behold eventuelle `.ark.json`-filer sammen med resultatene.

Velg **Del åpen tekst og markering via MCP** i innstillingene for å dele det åpne vinduet, også ulagrede endringer. Se gjennom forslaget og bruk det som én endring du kan angre, eller avvis det. Slå av delingen eller lukk dokumentet for å koble fra.

Bruk `inspect_pdf` for å kontrollere sidetall, format og tekst i en lagret PDF. Første side har nummer 1. Sjekk selve siden med `preview_pdf` hvis en importert side ser ut til å mangle tekst. På Windows bruker MCP prosessoren til å tegne PDF-sidene. Ved import av komplekse sider bør du også kontrollere skrifter og gjennomsiktighet i PDF-leseren mottakeren bruker.

## Versjon og lisenser

Åpne **Om Linje Solve** for å se versjonsnummeret, **Lisens** og **Tredjepartslisenser**. Velg **Standardbiblioteket i Rust** i listen og trykk på **Åpne lisensmerknader for Rust…**.
