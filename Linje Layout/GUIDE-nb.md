# Brukerveiledning for Linje Layout

Lag en side i Markdown, kontroller forhåndsvisningen og eksporter en søkbar PDF eller et bilde.

Nye dokumenter får endelsen `.layout`. Du kan åpne en eksisterende `.folio`-fil og lagre den på samme sted. Bruk **Lagre som** for å lage en egen `.layout`-kopi.

Bruk **Verktøy** øverst til venstre for å vise eller skjule verktøypanelet. **Navigator** og **Stiler** ved siden av åpner hver sin liste. Åpner du verktøyene i PDF-visning, kommer du tilbake til delt visning.

Klikk eller dra bryteren øverst for å velge **Kilde**, **Delt** eller **PDF**. I smale vinduer kan du holde pekeren over ikonene for å se navnene. **Tilpass** følger vinduet. Når du zoomer inn eller ut, beholdes prosenten selv om du endrer vindusstørrelsen eller viser og skjuler paneler. Klikk på zoomteksten for fast 100 % med ett skjermpunkt per PDF-punkt. Bruk tilpassingsknappen for å gå tilbake.

Verktøyvinduer og innstillinger åpnes i én av to størrelser, avhengig av innholdet. Dra i nedre høyre hjørne for å endre størrelsen. I lange skjemaer kan du rulle i innholdet mens knappene nederst står i ro.

I et nytt, tomt dokument kan du åpne en av de fem siste filene. **Tøm listen** fjerner bare snarveiene. Legg til innhold for å aktivere PDF-eksport. Hold pekeren over en understreket feil for å lese forklaringen.

## Planlegg siden og behold en redigerbar fil

1. Velg papir og retning. Bruk én side til en forside eller plakat. For lengre tekst kan du angi `mode: flow` i Defaults.
2. Bruk uavhengige bokser i en Row til innhold ved siden av hverandre. Bruk spalter når teksten skal fortsette i neste spalte. I Layers ligger de siste boksene øverst. Sjekk både kilderekkefølgen og den ferdige siden.
3. Lagre `.layout`-filen før du velger bilder. Ta vare på bildefilene sammen med den. Rett manglende koblinger og tekst som ikke får plass før eksport. Kontroller skrifter og linjeskift etter flytting til en annen maskin.
4. Når du lager en bestilt forside, lagrer du det redigerbare oppsettet og velger så **Lagre og sett inn** for å sende en PDF tilbake. Endrer du oppsettet senere, må du eksportere på nytt og kontrollere forsiden i mottakerprogrammet.

## Kom i gang

Linje Layout starter med et tomt dokument og bruker valgene under **Innstillinger → Nye dokumenter**. I **Defaults** finner du innstillingene for **Contemporary** med Georgia, 25 mm marger og tre overskriftsstørrelser. Skriv under innstillingene eller velg **Boks** til venstre. Velg **Arkiv → Ny** for å starte på et nytt dokument.

Vil du flytte en boks, markerer du Box-linjen, innstillingene med innrykk og teksten. Klipp ut med Command-X og lim inn mellom to bokser med Command-V. Bruk Command-C for å kopiere. Behold én Defaults-del øverst.

Velg **Arkiv → Åpne eksempel**. Klikk på en boks i forhåndsvisningen for å finne teksten i kilden. Endre en overskrift og se hvordan teksten flytter seg. Velg **Lagre som…** for å beholde din egen kopi.

Åpne Navigator for å finne en bestemt boks, også når den er skjult av et annet lag. Dra i skillet mellom kilden og forhåndsvisningen for å gi den ene mer plass. Velg Vis → Tilpass til side for å tilbakestille zoom.

Velg **Rediger → Finn** med Command-F. Enter eller Command-G går til neste treff. Shift-Enter går til forrige treff. Esc lukker søket. Velg Formater dokument eller Formater markering for å rydde innrykk. Command-Z angrer en endring.

## Utseende og språk

Under **Innstillinger → Utseende** kan du velge **System** for å følge maskinens innstilling, eller velge **Lys** eller **Mørk**. **Høy kontrast** gir hvit tekst på svart bakgrunn og gule markeringer. **Kontor** gir lys bakgrunn og en skrifttype uten seriffer i kildefeltet.

Velg **Midnatt** og åpne **Arkiv → Åpne eksempel**. Finn `width: 48%` i kilden. Navnet på egenskapen, tallet og enheten har ulike farger på mørk bakgrunn. Forhåndsvisningen og eksporterte filer beholder dokumentets egne skrifter og farger.

Under Redigering kan du endre tekststørrelsen i kildefeltet og vise ordtelling, linjenumre og innrykkslinjer. Ordtellingen for kilden tar med oppsettet. Visning teller teksten i det ferdige dokumentet.

I kilden viser uthevede kommandoer som `Box` og `End Box` hvor et element begynner og slutter. Fargene i redigeringsfeltet er uavhengige av fargene du velger for siden.

Velg English eller Norsk bokmål under Språk. Menyer og hjelp følger valget. Koden, eksemplene og teksten i dokumentet beholder språket sitt. Under Nye dokumenter velger du papirformat, retning og om teksten skal flyte over flere sider. Bruk Standard for å endre det åpne dokumentet.

På Mac kan du åpne Tastatursnarveier under Redigering i innstillingene. Søk etter en kommando og klikk på snarveien. Trykk ønsket tastekombinasjon. Delete fjerner snarveien og Esc avbryter. Nullstill gjenoppretter standarden for én kommando.

## Skriv og plasser tekst

Velg **Figur** for å sette inn et rektangel, en sirkel, en ellipse, en trekant, en rombe, en pil eller en stjerne. Legg til tekst under **Tekst**. Velg **Utseende** for å endre en boks. Hjørneradius angir avrundingen av et rektangel i millimeter. Bruk 0 for rette hjørner.

**Mål og posisjon** viser rammen på siden. Bredde og høyde oppgis i millimeter. I rader og lag kan du også velge bredde i prosent. X måles fra venstre papirkant og Y fra toppen. Velg **Angi posisjon** for å starte med de målte koordinatene. **Automatisk flyt** fjerner begge koordinatene. I en laggruppe velger du festepunkt og forskyvning vannrett og loddrett.

**Standard** åpner et eget vindu med forhåndsvisning. **Bruk** endrer kilden i ett angretrinn. **Avbryt** lar kilden være i fred.

Velg **Dokument** i **Navigator** for å vise treet, eller vis bare overskrifter, bokser, figurer, bilder, rader og lag, spalter, linjer eller stiler. **A–Z** sorterer bare listen. Klikk for å gå til kildelinjen.

Velg **Boks**, skriv teksten og prøv en farge eller en annen bredde. Kontroller siden før du velger **Sett inn**. Dobbeltklikk på en boks i forhåndsvisningen eller i Navigator for å endre den. Tøm et lokalt felt for å arve verdien. I en rad eller laggruppe velger du nummeret til boksen du vil redigere. Velg **Standard** for papir, avstander, tekstfarge, fyllfarge i bokser og PDF-metadata. I **Bilde** kan du sammenligne Tilpass og Fyll med fast høyde.

Du kan også skrive direkte i kilden. Koden starter med Box. Skriv egenskaper med to mellomrom foran og la det stå en tom linje før teksten. Bruk # for overskrift, to stjerner på hver side av fet tekst og én på hver side av kursiv tekst. Lag et nytt avsnitt med en tom linje.

Blyanten viser hvilket element du har valgt. Et plusstegn legger til et nytt. Velg en boks i en rad og trykk **Endre boks**. **Endre rad** åpner samme vindu med innstillingene for raden. **Mål og posisjon** og **Utseende** åpner valgt boks eller linje. Står du på en rad eller laggruppe, åpner de henholdsvis oppsettet og fellesverdiene.

Skriv ferdig målet før du går til neste felt. Du ser eventuelle feil nederst i redigeringsvinduet. Klikk på en forkortet melding for å lese hele teksten.

Bruk **Rad** for uavhengige bokser og **Spalter** når én tekst skal fortsette i neste spalte. Velg **Flyt** for lengre dokumenter. Del store grupper som ikke får plass på én side.

## Lag en rad med tre bokser

1. Velg **Rad** og trykk **3** under **Radoppsett**. Prøv **Bred venstre** og sett mellomrommet til 6 mm. Under forhåndsvisningen ser du hvor bred hver boks blir. Automatisk høyde følger den høyeste boksen.
2. Åpne **Fellesverdier**. Sett innvendig avstand til 2 mm under **Boks**. Velg **Tekst** og midtstill teksten. Prøv en gullfarget stripe øverst under **Kant og aksent**. Verdiene lagres én gang på raden.
3. Klikk på en boks i forhåndsvisningen eller velg nummeret øverst. Skriv under **Innhold** og velg fyllfarge under **Utseende**. Du kan bytte boks uten å miste endringer. **Flytt til venstre** og **Flytt til høyre** flytter innhold og egne innstillinger sammen.
4. Velg **Sett inn** for en ny rad eller **Oppdater** for en eksisterende. Du kan angre hele endringen i ett steg. **Avbryt** lar dokumentet være uendret.

En boks følger først dokumentets standardverdier, så gruppen og deretter en eventuell navngitt stil. Egne verdier i boksen har siste ord. Et tomt felt som viser **Rad · 2**, henter verdien 2 fra raden. Bruk **×** for å fjerne en egen verdi og følge raden eller stilen igjen.

Under **Fellesverdier** ser du hvilke bokser som har egne verdier. Er flere verdier like, kan du for eksempel velge **Bruk 2 på alle**. Er de forskjellige, velger du **Bruk verdi fra…** og deretter en boks. Har du angitt en verdi på raden, fjerner **Bruk på alle** bare unntakene for den egenskapen. Navngitte stiler beholdes. Under **Radoppsett** kan du la boksene følge radens bredder eller høyde igjen. For å gi én boks en andel av ledig bredde velger du **Mål og posisjon → Proporsjonal**. Andel 2 får dobbelt så mye plass som andel 1.

## Plasser bokser og lag

Høyreklikk på Endre boks for å duplisere eller flytte boksen. Mange av de samme valgene finnes ved å høyreklikke på boksen. Med Lag kan du legge tekst over en figur eller et bilde. Første lag ligger bakerst. Velg et tildekket lag med nummeret øverst i **Endre lag**. Bruk **Flytt bakover** eller **Flytt fremover** for å endre rekkefølgen. **Fellesverdier** fungerer som for en rad. Dekkevnen gjelder hele boksen. Legg teksten i en egen boks over bakgrunnen hvis bare bakgrunnen skal være gjennomsiktig.

Velg **Linje** for å sette inn en vannrett linje. Velg **Endre linje** for å endre farge, dekkevne, linjetype, bredde og tykkelse. Bruk **Angi posisjon** for fast plassering eller **Automatisk flyt** for å la linjen følge innholdet. Vil du ha en linje over en figur, velger du laggruppen og deretter **Linje** i venstre panel. Juster festepunkt og forskyvning. Legg teksten i en egen boks.

## Skrift, farger og bilder

Prøv en loddrett etikett. Velg **Boks**, skriv OSLO og velg **Innhold → Tekstretning → Loddrett**. Bokstavene står oppreist og leses ovenfra og ned. **Tekstrotasjon** endrer vinkelen på hele teksten separat. Åpne **Skrifttyper og overskrifter** for å velge skrifttyper og størrelse på de seks overskriftsnivåene.

Åpne **Kant og aksent**. Klikk på fargeruten ved **Aksentfarge** og prøv en blågrønn farge. Velg **Høyre** og sett **Aksentbredde** til 3 mm. Kantlinjen har egen farge, linjetype og bredde. Fast bredde setter av plass. Velg **Ingen** for å skjule fargen eller **×** for å bruke den arvede verdien.

Bruk **Standard** for hele dokumentet, **Fellesverdier** for en rad eller laggruppe og nummeret til boksen for én boks. Fanene er synlige mens du ruller. Under **Utseende** kan du også åpne **Fargeovergang og vektorgrafikk**.

Velg **Skrift** på en tom side for å angi skrifttyper og størrelser for dokumentet. Du kan også høyreklikke på **Skrift** og velge **Skrift for dokumentet…** uansett hvor markøren står. For å endre en boks, gruppe eller stil plasserer du markøren der og klikker på **Skrift**. Vinduet viser hva du redigerer og eksempler på skriftene for brødtekst og overskrifter. Tøm et felt for å arve verdien. Velg Bruk for å lagre endringene samlet. Hvis kilden endres, kan du kopiere uferdige valg før du åpner Skrift på riktig boks igjen.

Skriv starten på et skriftnavn etter body eller headings. Velg et forslag med piltastene og trykk Tab eller Enter. Start Linje Layout på nytt etter at du har installert skrifter. Bruk Hjelp → Kort om syntaks for å finne eksempler på skrift, farger og figurer.

## Sett inn eller reparer et bilde

Lagre dokumentet først. Sett markøren i en boks og klikk på **Bilde** over **Linje** i venstre panel, eller velg **Sett inn → Bilde…**. Sjekk **Plassering**. Velg en annen boks etter linjenummer eller **Ny bildeboks** for å legge til en boks til slutt. Bruk **Velg bilde…** for å forhåndsvise PNG, JPEG eller WebP. **Kopier og sett inn** kopierer eksterne filer til et ledig navn ved siden av dokumentet. **Sett inn** kobler til en eksisterende lokal fil.

Skriv **Alternativ tekst** på dokumentets språk i **Bilder**. Beskriv det leseren trenger å vite. «Gangbrua i øst er stengt til mai» sier mer enn «Kart». Velg **Dekorativt bilde** når bildet ikke tilfører informasjon. Lar du begge stå tomme, får du en påminnelse i dialogen. Du kan fortsatt eksportere.

Kryss av for **Åpne Mål og posisjon etterpå** for å plassere bildeboksen med én gang. Du kan angre plasseringen og innsettingen hver for seg.

Velg et bilde i listen for å endre beskrivelsen senere. Trykk på **Bruk** når du er ferdig. Sjekk beskrivelsen når du bytter bilde. Velg en merket kobling under **Koblede bilder** for å erstatte bildet eller fjerne koblingen. Bildefilen blir liggende når du fjerner koblingen eller angrer. Ta med bildene når du flytter dokumentet.

## Delte verdier og boksstiler

Åpne Stiler og velg + Ny verdi. Gi en farge, skrift eller størrelse et kort navn. Velg Bruk ved verdien for å knytte den til en egenskap på valgt boks eller i Defaults. Klikk på navnet for å endre alle forekomstene. Under Gjentatte innstillinger kan du samle like valg med Del.

Velg en boks og klikk på + Ny stil. Gi stilen et navn med stor forbokstav. Legg til egenskaper og velg om stilen skal brukes på boksen med en gang. Velg en annen boks og klikk på Bruk ved stilen. Velg om lokale innstillinger skal beholdes eller erstattes. En boks kan ha én navngitt stil.

## PDF-metadata og kontroll

Legg til én innrykket linje per felt i **Defaults**, for eksempel **pdf author: Liv Berg**. Se eksemplet under **PDF-metadata** i syntaksveiledningen. Eldre versjoner kan melde at disse egenskapene er ukjente. Feltene lagres i PDF-egenskapene og XMP.

Før lagring åpner Linje den ferdige PDF-en på nytt i minnet og kontrollerer sidetall, sideformat, metadata og innebygde skrifttyper, også i innlagte sider. Ved feil stopper eksporten og en eventuell tidligere fil beholdes. Kontrollen sertifiserer ikke PDF/A, PDF/UA eller PDF/X. Det lokale MCP-verktøyet **inspect_pdf** viser metadata, språk, om XMP finnes, skrifttyper, antall lenker og om en lagret PDF har bokmerker.

Revisjonen i PDF-egenskapene er uavhengig av versjonsnummeret du skriver på siden. Kontroller begge før publisering. Hvis revisjonen er fylt ut, tar arkivkopien med en beskrivelse av XMP-feltet. Opplysningene kan leses lokalt. Hold sensitive opplysninger utenfor disse offentlige feltene.

## Lag en arkivkopi

Velg **Fil → Eksporter PDF/A-2b…** for å lagre en arkivkopi av gjeldende dokument. **Lagre og sett inn** sender fortsatt en vanlig PDF til Linje Writer eller Binder. Velg arkivformatet ved eksport av det ferdige dokumentet. Valget gjelder bare denne eksporten. Ta vare på den redigerbare originalen separat.

Linje bygger inn en sRGB-fargeprofil og kontrollerer arkivmetadata og ressurser før lagring. Bildekanter kan se litt annerledes ut fordi PDF/A slår av interpolering av bilder. Krever arkivet dokumentasjon på samsvar, kan du validere den ferdige filen med PDF/A-2b-profilen i veraPDF.

## Lag en trykkopi

Velg **Fil → Eksporter PDF/X-4…**. For en forside som sendes til Linje Writer eller Binder velger du trykkformat ved eksport av den ferdige publikasjonen. Velg trykkeriets CMYK-profil for riktig papir og trykkmetode (.icc eller .icm), og lagre en egen PDF. Linje bygger inn profilen og beholder fargestyrt RGB-innhold for konvertering hos trykkeriet.

Sideformatet blir ferdig beskåret størrelse. Linje legger ikke til utfall eller skjæremerker. Lenketekst er synlig, men lenkene er ikke aktive i trykkopien. Be trykkeriet kontrollere filen før trykk, særlig hvis de krever utfall eller bare CMYK.

Fargene kan se annerledes ut når PDF-leseren simulerer trykk, særlig der gjennomsiktige lag overlapper. Kontroller den lagrede trykkopien med trykkeriets profil. Be om prøvetrykk når fargene er avgjørende.

Les **Trykkontroll for PDF/X-4** før du lagrer. Sjekk ferdigformat, trykkprofil, registrerte fargerom og innebygde skrifttyper. Se over sidene med gjennomsiktighet eller ufullstendig kontroll. Linje måler hvert bilde i størrelsen det får på trykk. Under 300 ppi kan du vurdere et bilde med flere piksler eller gjøre bildet mindre i dokumentet. Følg trykkeriets råd om oppløsning.

Du kan fortsette etter et råd eller avbryte før PDF-en skrives. Feil i blant annet trykkprofil eller innebygging av skrifttyper stopper eksporten.

Hvis Linje avviser profilen, be trykkeriet om en komplett CMYK-trykkprofil i ICC v2- eller v4-format. Med det lokale verktøyet **inspect_pdf** kan du sjekke **pdf_details.print** i den lagrede kopien. Sammenlign **profile.sha256** med kontrollsummen til profilen fra trykkeriet. I en trykkopi fra Linje skal **trim_matches_media_pages** være lik antall sider.

## Leserekkefølge i PDF

Eksporterte PDF-er er ennå ikke testet manuelt med VoiceOver på macOS eller NVDA på Windows. Automatiske kontroller undersøker dokumentstrukturen. Hvordan skjermleserne leser opp innholdet og håndterer navigering, er fortsatt uavklart.

Bruk Markdown-overskrifter for å lage bokmerker i PDF-en. Hver overskrift gir ett bokmerke med hele tittelen, også når den går over flere linjer. Bokmerket peker på første linje. Hvis teksten eller boksen er rotert, peker det på boksen. Fet skrift alene gir ikke bokmerker.

Ved eksport får overskrifter og avsnitt automatisk PDF-tagger for skjermlesere. Bruk Markdown-overskrifter fra nivå 1 til 6. PDF-taggene starter på H1 og fyller ut sprang i nivåene på tvers av bokser og sider. To overskrifter med ### etter en overskrift med # får begge H2. Skriftstørrelsene beholdes. Ordne boksene i ønsket leserekkefølge i kilden, særlig når de overlapper. Teksten leses nedover én spalte før den fortsetter i neste. Teksten i en delvis gjennomsiktig boks grupperes som én enhet i PDF-en. Legg overskrifter i egne bokser når du bruker gjennomsiktighet.

Bruk Markdown-lister for å bevare listepunktene og nivåene i PDF-en. Velg full opasitet på boksen slik at hvert punkt får sin egen tagg.

Bakgrunner, skillelinjer og dekorative bilder holdes utenfor leserekkefølgen. Et bilde med beskrivelse får en egen Figure-tagg før teksten i boksen. Den alternative teksten er for skjermlesere. Legg til en synlig bildetekst separat. Når du setter inn forsiden som en fast PDF-side i et annet program, følger ikke taggene med.

Linje legger til Unicode-tabeller for MacRoman og støttede asiatiske tegnsett når skriften mangler en slik tabell. På macOS bruker Linje også teksten bak enkelttegn til å fylle hull i Unicode-tabellene for enkelte TrueType-skrifter. Linje hopper over tvetydige tilfeller. Dette hjelper PDF-lesere med søk og kopiering. I **inspect_pdf** viser **fonts_without_to_unicode** hvilke skrifter som mangler en eksplisitt tabell.

Feltet **tagged** i **inspect_pdf** viser om PDF-en har en taggstruktur. Under **pdf_details.headings** viser **by_level** antall overskrifter på hvert nivå fra H1 til H6 i hele filen. **level_jumps** teller sprang over nivåer. **first_jump** viser hvor det første spranget er. Er **headings** null, mangler strukturen eller kan ikke leses. Kontroller leserekkefølgen med en skjermleser før deling.

## Eksporter én side som bilde

Klikk på **Eksporter PDF** for å lagre hele dokumentet som PDF. Pilen på samme knapp åpner en meny med PDF/A-2b, PDF/X-4 og bildeformater. Du finner de samme valgene i **Arkiv**.

Velg **PNG** for tekst og grafikk, **JPEG** for foto eller **WebP** for et tapsfritt bilde til nett. Kontroller sidetallet og forhåndsvisningen. Angi bredden i piksler eller velg en ppi-verdi for å regne den ut fra papirbredden. Høyden følger sideforholdet. På Windows bruker forhåndsvisningen og disse tre bildeformatene samme hvite papirbakgrunn ved delvis gjennomsiktige sidekanter. **Maks** gir opptil 16 megapiksler og 8192 piksler per sidekant.

**SVG** beholder figurer, linjer, fargeoverganger og tekst som skalerbare elementer. Bilder bygges inn som PNG. Visningen bruker skrifter på mottakerens maskin. Skrifterstatning kan endre utseendet. Velg PDF for trykk eller PNG for et bilde med fast utseende. Bare **Lagre og sett inn** sender en forside tilbake til programmet som ba om den.

## Lagre og eksporter

Lagre som .layout for å kunne redigere videre. Autolagring oppdaterer en lagret fil omtrent 1,5 sekunder etter siste endring. Nye og gjenopprettede dokumenter må lagres manuelt først. Klikk på Autolagring i statuslinjen for å slå funksjonen av eller på. Knappen for synkronisering styrer om kilden og forhåndsvisningen ruller sammen.

Når du lukker eller erstatter et dokument med ulagrede endringer, velger du **Lagre**, **Avbryt** eller **Forkast**. Du får også spørsmål hvis du lukker før autolagring. Slår du av autolagring, avbrytes en planlagt lagring. **Ulagrede endringer** vises til filen er oppdatert.

Linje Layout beskytter endringer med et lokalt utkast også når autolagring er av. Ved gjenoppretting åpnes en ulagret kopi.

Klikk på antall feil eller trykk Command-4 for å åpne **Feil i dokumentet**. Velg en feil for å gå til kildelinjen. Bruk **Kopier** for én feil, **Kopier alt** for hele listen eller **Lagre rapport…** for en egen tekstfil. Hvis tekst ikke får plass, kan du øke høyden eller velge automatisk høyde. Rett alle feil før du velger Eksporter PDF. Bruk en egen PDF-fil og behold kildefilen.

## Sammenlign versjoner

Velg **Filen er endret på disken…** og bla gjennom forskjellene mellom teksten i vinduet og den lagrede filen. **Lagre en kopi…** beholder begge versjonene. **Last inn på nytt** forkaster ulagrede endringer. **Overskriv** erstatter filen på disken. **Avbryt** lar dokumentet stå åpent.

## Forside til Linje Writer eller Linje Binder

Start forsidearbeidet fra dokumentet eller prosjektet. Linje Layout åpner en mal med riktig stil, papirformat og retning. Behold én side. Velg Lagre og sett inn og lagre PDF-filen sammen med dokumentet eller prosjektet. La vinduet Tittelside i Linje Writer stå åpent og bekreft PDF-en med Sett inn eller Oppdater. I Binder ser du gjennom valget før du bruker det. Bare eksporter PDF lager en kopi uten å sette den inn.

Når du lager en forside til et eldre dokument, bør du kontrollere stilen i forsidemenyen. Classic åpnes som Signature, Modern som Technical, Hybrid som Corporate og den opprinnelige Editorial med én spalte som Contemporary. Dagens Editorial med to spalter har en egen mal. Lagre en egen .layout-fil for å kunne redigere forsiden senere.

## Arbeid med Codex

Be for eksempel om «Bruk Linje Layout via MCP til å skrive og sette opp en invitasjon. Lever en redigerbar .layout-fil og en PDF.» Codex skriver teksten og plasserer den i bokser i Linje Layout. Be Codex gjenbruke stiler og felles verdier, sjekke at teksten får plass og kontrollere den eksporterte PDF-en.

En lokal MCP-klient med tilgang til arbeidsmappen kan arbeide med lagrede filer og kontrollere en eksportert PDF. For å dele åpne endringer må du åpne en lagret fil i arbeidsmappen og velge Del åpen tekst og markering via MCP under Deling. Valget gjelder dette vinduet og inkluderer ulagrede endringer.

Be klienten lese teksten med read_open_document og foreslå en endring med propose_open_edit. Se gjennom forslaget og forkast det eller bruk det som én handling du kan angre. Hvis teksten endres i mellomtiden, be om et nytt forslag. Slå av delingen eller lukk dokumentet for å koble fra.

## Kontroller en lagret PDF med Codex

Be om sideantall, papirformat og tekst med inspect_pdf. Første side har nummer 1. Bruk preview_pdf for å se den lagrede siden. På Windows kan en importert side mangle tekst som kan hentes ut. Kontroller derfor bildet av siden. På Windows bruker MCP prosessoren til å tegne PDF-sidene. Ved import av komplekse sider bør du også kontrollere skrifter og gjennomsiktighet i PDF-leseren mottakeren bruker.

## Versjon og lisenser

Åpne **Om Linje Layout** for å se versjonsnummeret, **Lisens** og **Tredjepartslisenser**. Velg **Standardbiblioteket i Rust** i listen og trykk på **Åpne lisensmerknader for Rust…**.
