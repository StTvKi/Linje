# Brukerveiledning for Linje Binder

Åpne en mappe med Markdown-dokumenter, se gjennom endringer og publiser enkeltvise PDF-filer eller en bok. Du kan bruke Binder uten dokumentstyring.

Åpne prosjektmappen med den skjulte prosjektfilen. Nye prosjekter bruker `.linje-binder.md`. Binder åpner og oppdaterer en eksisterende `.linje-studio.md` på samme sted. Behold bare én prosjektfil i hver mappe. Eldre innlegg i `.tall` og `.folio` kan ligge der de er.

Nye dokumenter og tomme prosjekter starter med **Contemporary**, med blekkblå kapitteloverskrifter og salviegrønt på annenhver tabellrad. Har prosjektet en egen stil, brukes den når du oppretter et dokument i prosjektet.

Marker tekst i et felt og bruk ⌘C for å kopiere eller ⌘X for å klippe ut. Lim inn med ⌘V, også i andre programmer. Velg **Rediger i Linje Writer** for å endre selve kapittelteksten.

Binder viser linje- og stolpediagrammer fra Mermaid i forhåndsvisningen av kapitlet og boka og i eksportert PDF. For koblede diagrammer henter Binder gjeldende verdier fra tabellen over i samme lagrede kapittel. Rediger tabellen i Writer og lagre kapitlet. Binder prøver å holde tabellen og det første diagrammet sammen. Faste kopier beholder sine egne verdier.

## Utforsk prosjektet og sammenlign kapitler

Når du åpner et prosjekt eller en mappe, kommer du til **Prosjekt**. Innholdet følger leserekkefølgen. Velg en status for å avgrense listen, og klikk på et kapittel for å åpne **Dokument**. Under **Prosjektverktøy** finner du blant annet manglende filer, prosjektoversikt som PDF og filhistorikk. **Ordne kapitler** åpner dokumentlisten. Når du drar et kapittel til en ny plass, lagrer Binder rekkefølgen i prosjektfilen og oppretter den ved behov. Markdown-filene blir liggende i mappene sine.

1. I **Galleri** ser du førstesiden av hvert tilgjengelige Markdown-dokument. Bytt mellom **Små** og **Store**, eller søk etter tittel eller filsti. Hold pekeren over et utropstegn for å lese varselet.
2. Klikk på **Velg to for å sammenligne** og velg to kort. Det første åpnes til venstre. I **Sammenlign** kan du velge andre filer fra listene eller bla gjennom prosjektet med pilene. **Åpne** tar deg til ett dokument.
3. Velg **Forhåndsvisning** for å zoome og rulle på hver side for seg. **Kilde** viser den lagrede Markdown-teksten med metadata. Sidene ruller sammen. **Forrige** og **Neste** hopper mellom grupper av forskjeller. Et plusstegn viser at linjen bare finnes på den siden. Sammenligningen ser bort fra UTF-8-signaturen og forskjeller mellom linjeskiftene CRLF og LF. Når du går gjennom og bekrefter en teksterstatning, beholder Binder de opprinnelige linjeskiftene også i filer som bruker begge typer.
4. Etter en endring i Writer kan du lagre filen og oppdatere Binder (⌘R). Forsvinner en fil, velger du selv hvilken fil som skal erstatte den i sammenligningen. Velg **Bok** for å kontrollere hele publikasjonen.

Galleri og sammenligning viser lagrede filer. Avkryssingene for redigering og eksport beholdes. Første gang du går rett til **Sammenlign**, prioriterer Binder to avkryssede dokumenter. Ellers vises det aktive dokumentet og neste kapittel. Du kan gå tilbake til det samme paret eller velge **Bruk avkryssede filer** for å se et nytt par.

**Hvor endringer lagres** viser hvilken prosjektfil som inneholder felles innstillinger og leserekkefølge. **Egenskaper** viser hvilke Markdown-filer du redigerer. Åpne fillisten i gjennomgangen for å se nøyaktig hvilke filer som er klare til oppdatering. Uferdige skjemaer er lokale utkast. Når du lagrer både prosjekt- og filendringer, lagrer Binder prosjektet først. Kontroller resultatet for hvert kapittel.

## Kontroller endringer før lagring

I Egenskaper kan du åpne dokumentstruktur, topptekst og bunntekst hver for seg. Velg **Juster enkeltverdier** for å endre for eksempel venstre marg i flere kapitler. Hvert kapittel beholder de øvrige målene. Bruk **Fra stil** for å fjerne en lokal verdi. **Bruk** i et verktøy oppdaterer utkastet. **Avbryt** går tilbake til de tidligere valgene. Se gjennom endringene før du skriver til kapitlene.

Når du endrer prosjektinnstillingene, kan du gå ut av feltet for å kontrollere verdien. Du ser eventuelle feil ved knappene nederst i vinduet. Klikk på en forkortet melding for å lese hele teksten.

Velg **Sett inn sider…** og **Vis nyeste fil** for å kontrollere innhold og plassering. Se de første åtte sidene og velg **Bruk nyeste fil** ved en endret kobling. Kontroller hele boka før eksport. I bokvisningen kan du åpne kapitlet som styrer pagineringen i Writer. I eksportvinduet kan du bygge navn og kontrollere manglende felt og like filnavn.

## Kontroller en bok før publisering

1. Kontroller dokumentlisten i **Prosjektinnstillinger**. Filtre endrer hva du ser. En fast dokumentliste bestemmer hvilke filer som hører til prosjektet.
2. Velg **Bok** for å se prosjektet i leserekkefølge. Ved eksport av et utvalg kontrollerer du filene og antallet i **Samlet PDF**. Se på første kapittel, innholdsfortegnelsen og siden etter hvert innslag.
3. Bruk **Egenskaper** for unntak. Lagre prosjektets standardvalg separat fra gjennomgåtte kapittelendringer. Bruker du dokumentstyring, bør du sjekke endrede koblinger og godkjenninger før publisering.
4. Flytt den skjulte prosjektfilen, kapitlene, lokale bilder, innlagte filer og tilhørende `.ark.json`-filer sammen. Åpne mappen på den nye maskinen og kontroller boka på nytt.

## Velg arbeidsmåte

Velg **Nytt prosjekt…** (⌘N), skriv inn prosjektnavnet og velg hvor mappen skal ligge. Behold **Fast dokumentliste** for å oppdage manglende kapitler når du åpner prosjektet igjen. Velg **Følg mappen** for å ta med nye filer automatisk ved oppdatering. Velg **Opprett prosjekt**. Binder oppretter mappen og lagrer **.linje-binder.md** med én gang, også før du har skrevet det første kapitlet.

Har du allerede kapitler, velger du **Opprett prosjekt fra mappe…**. Kontroller navnet og filene som er krysset av under **Generelt**. Velg **Lagre prosjekt** og bekreft sammendraget hvis det vises. Når du bare lagrer prosjektet, forblir kapittelfilene uendret.

Velg **Åpne prosjekt…** (⌘O) for et lagret prosjekt eller en vanlig mappe. **Arkiv → Ny mappe…** lager en tom mappe. Statuslinjen viser om prosjektet er lagret, og hvordan Binder holder oversikt over dokumentene. I en vanlig mappe kan du velge **Opprett prosjekt…** nederst. Lagring av kategorier eller leserekkefølge kan også opprette prosjektfilen. Du kan også slippe en mappe i vinduet. Åpning endrer ikke originalene. Velg **Hjelp → Opprett eksempelmappe…** for å lage fire dokumenter du kan prøve funksjonene på.

Bruk **Rediger flere filer** eller **Eksporter flere filer** for en engangsjobb uten prosjekt. Legg til filer og mapper fra ulike steder. Undermapper tas med. Denne listen holdes utenfor prosjektbiblioteket.

## Mine prosjekter

Klikk på prosjektnavnet for å vise mappen eller velg **Lukk prosjekt og vis bibliotek** for å bytte prosjekt. Biblioteket husker snarveier på denne maskinen. Søk på navn eller sti i valgt fane (⌘F). Stjernen fester et prosjekt øverst blant aktive prosjekter. Du ser når prosjektet sist ble åpnet og antall dokumenter og varsler fra siste sjekk. Åpne prosjektet for å oppdatere tallene.

- Velg **… → Arkiver** for å flytte snarveien til **Arkiverte**. Velg **Flytt til aktive** for å hente den tilbake.
- Flytter du prosjektet, tar du med hele mappen med **.linje-binder.md**. Velg **… → Finn prosjekt…** og bekreft den nye plasseringen. Ved frakoblet disk kobler du den til igjen og klikker på snarveien.
- **Fjern fra biblioteket** fjerner bare snarveien. Filene blir liggende.

## Velg dokumentene i prosjektet

Under **Prosjektinnstillinger → Generelt → Dokumenter** tar **Følg mappen** automatisk med nye dokumenter. Eksisterende prosjekter beholder valgene sine. Eldre prosjekter uten dokumentliste følger mappen. Binder husker filer som forsvinner mens mappen er åpen.

For en bok eller et prosedyrearkiv kan du velge **Bruk fast dokumentliste**. Se gjennom hele mappen, også stier fra tidligere leserekkefølge og kategorier. Avklar lesefeil, kryss av dokumentene og lagre. Listen kan være tom. Lagre listen før du gjennomgår endringer i dokumentene. Binder kan bare oppdage tidligere slettede filer som har etterlatt en kjent sti.

Klikk på den røde meldingen nederst til venstre eller antallet over dokumentlisten for å åpne **Prosjektdokumenter**. Meldingen vises også når et filter skjuler en manglende fil.

- Merk filer under **Andre filer i mappen** og velg **Legg til i prosjektet**. Du kan også legge til et **Nytt dokument** ved oppretting. Hvis lagring av listen feiler, blir filen liggende på disken. Oppdater for å finne den igjen.
- Ved lesefeil eller frakoblet disk gjenoppretter du tilgangen og velger **Prøv igjen**. Ved flytting velger du **Finn fil…** eller **Finn mappe…** innenfor prosjektet. Kontroller stier, treff, konflikter, bilder og lenker før du bekrefter. Velg **Erstatt…** for å bruke et annet dokument. Binder beholder plassen og valgt kategori, beregner mappekategorien på nytt og sjekker filens egne opplysninger og godkjenning. Bekreft koblingen hvis en fil kommer tilbake med endret eller ukjent innhold.
- Hvis du har slettet en fil med vilje, velger du **Fjern fra prosjektet** ved den manglende filen. Kontroller stien og velg **Bekreft**. Binder fjerner varselet, plasseringen i leserekkefølgen og kategoritildelingen. Ingen filer slettes.
- Med **Følg mappen** kommer filen automatisk med igjen hvis den dukker opp på nytt. For å holde filer utenfor selv om de ligger i mappen, bruk fast dokumentliste. Da kan du også velge **I prosjektet → Fjern fra prosjektet** for en fil som fortsatt finnes.

Sjekk antallet før oppdatering og eksport. Ved mangler i **Samlet PDF** og **Prosjektpakke** er **Gå tilbake** standardvalget. Velger du å eksportere tilgjengelige filer som utvalg, merkes rapporten og eventuell pakkeindeks som ufullstendig. **Prosjektoversikt** kan vise stier og status for det som mangler. Ett tilgjengelig kapittel kan eksporteres alene.

Ta med den skjulte **.linje-binder.md**, dokumenter og bilder ved deling. Bruk Binder **0.27.0 eller nyere** med fast liste. Binder 0.26.0 kan ta med filer utenfor listen. Historikken blir på maskinen. Gjenopprett en manglende prosjektfil før du fortsetter. På en annen maskin kan en mappe uten prosjektfil se ut som en vanlig mappe.

## Utseende

Under **Innstillinger → Utseende** kan du velge **System** for å følge maskinens innstilling, eller velge **Lys** eller **Mørk**. **Høy kontrast** gir hvit tekst på svart bakgrunn og gule markeringer. **Midnatt** gir mørkeblå paneler. **Kontor** gir lyse paneler med blå detaljer.

Bytt mellom **Dokument** og **Bok** for å se sidene med temaet du har valgt. Begge forhåndsvisningene beholder hvitt papir og dokumentets egne farger. Binder lagrer temaet på denne maskinen. Prosjektet, kapittelfilene og eksporterte PDF-er forblir uendret.

## Innstillinger

Åpne **Innstillinger** (⌘,) for å velge visningsspråk og datoformat. Hvert Linje-program husker sine egne innstillinger.

Slå av **Husk prosjekter i biblioteket** for å slutte å legge til prosjekter. **Tøm prosjektbiblioteket…** fjerner alle snarveier, også favoritter og arkiverte prosjekter. Filene blir liggende.

**Følg språk** gir 18.12.2026 på norsk og 12/18/2026 på engelsk. Du kan også velge norsk, amerikansk eller ISO (2026-12-18) fast. **I dag** og eksemplene i datofeltene følger valget. I filnavn brukes bindestrek i stedet for skråstrek.

Bruk fire sifre i årstallet. Punktum gir dag først, skråstrek gir måned først og ISO starter med år. Binder lagrer sorterbare datofelt i ISO-format. Valg av visningsspråk endrer ikke filene på disken. Hvis en eldre dato som 03/04/2026 mangler en entydig ISO-verdi, beholdes teksten. Skriv inn riktig dato med år først for å avklare den.

Velg **Prosjektinnstillinger → Språk og datoer** for å angi dokumentspråk og datoformat. Under **Egenskaper → Språk og datoer** kan du velge egne verdier for ett eller flere dokumenter. Velg alternativet med **Prosjekt** for å følge prosjektet igjen. Etiketter og statusnavn du har lagret, beholder ordlyden. Dokumentspråket styrer nye standardtekster og formatet på nye datoer hvis du ikke har valgt et eget datoformat. **Tilbakestill** under **Statusnavn** fjerner prosjektets navnevalg. Hvert dokument bruker da sine lagrede navn eller standardnavnene på sitt eget språk. Et valgt datoformat gjelder også for gjenkjennelige datoer i tabellene og automatiske felt i PDF-en.

Merknadstitlene i forhåndsvisning og PDF følger språket i hvert dokument, også i en samlet PDF. Hvis verken dokumentet eller prosjektet har et språkvalg i Binder, bruker Binder språket som er lagret i Linje Writer. Uten et lagret språkvalg følger titlene visningsspråket. Kodene i Markdown forblir på engelsk.

**Lagre prosjekt** i prosjektinnstillingene lagrer valgene i prosjektmappen. **Oppdater filer** skriver de gjennomgåtte verdiene til dokumentene. Flytter du en fil ut av prosjektet, bruker Binder de sist lagrede dokumentverdiene. Linje Writer viser tabellene og teksten i filen. Linjes felt for dagens dato følger innstillingene i Linje Writer.

## Finn, velg og les

Åpne opplysningslinjen under tittelen for å lese avkortet tekst. Kontroller antallet filer og eventuelle mangler før eksport. Aktiv fil, avkryssede filer og synlige kapitler kan være forskjellige utvalg.

Trykk ⌘F og skriv et ord eller en frase. **Alle** søker i alle prosjektdokumentene, også utenfor aktive filtre. **Gjeldende** søker i dokumentet som var markert da du åpnet søket. For å søke i **Valgte** krysser du av filene før du åpner søket.

Hvis dokumentet som var markert da du åpnet søket, er med i utvalget og har et teksttreff, viser Binder det treffet først. Ellers vises det første teksttreffet i listen.

Binder teller treff i lagret Markdown uten å skille mellom store og små bokstaver. Listen viser antall treff per fil. **Opplysninger** betyr at bare filnavnet, stien eller dokumentopplysningene ga treff. Disse treffene telles separat. Klikk på et resultat eller bruk ↑ og ↓, ⌘G eller ⇧⌘G. Utdraget viser søkeordet, og forhåndsvisningen markerer linjen når den finnes. Trykk Escape eller velg **Tilbake til listen** for å gjenopprette utvalget. Er søket tomt, kan du også klikke utenfor søkepanelet.

Velg **Erstatt…** for å endre tekst i søkeområdet. Kryss av for **Skill mellom store og små bokstaver** om det er viktig. Et tomt erstatningsfelt sletter treffene. Kontroller endringene før du oppdaterer filene. Beskyttede tabellverdier endres under **Dokumentstyring** eller **Endringslogg**.

Filtrer på status, frist for gjennomgang eller felter som mangler. Tøm søk og filtre for å se alle dokumentene.

Velg et dokument i **Dokumenter** for å se sidene i midten av vinduet. Velg **Dokument** for å se foreslåtte endringer. I prosjekter med flere kapitler viser **Bok** alle lagrede kapitler i leserekkefølge, uavhengig av filtre. Velg **Rediger i Linje Writer** og lagre kapittelet for å oppdatere boken. Zoom inn eller ut for å beholde samme prosent når du endrer vindusstørrelsen. Klikk på zoomteksten for fast 100 % eller på tilpassingsknappen for å følge vinduet. Bruk **Dokumenter** øverst til venstre og **Egenskaper** ved siden av **Eksporter** for å vise eller skjule sidepanelene. Du finner også **Vis egenskaper** (⌘U) og **Fullskjerm** i **Vis**-menyen.

Statuslinjen viser antall dokumenter og hvor mange du har valgt. I forhåndsvisningen viser den også antall sider og lar deg zoome eller tilpasse siden til vinduet.

Klikk på meldingen eller antall advarsler i statuslinjen, eller trykk ⌘4 for å åpne **Advarsler i forhåndsvisningen**. Listen følger dokumentet eller boken du forhåndsviser. Bruk **Kopier** for én advarsel, **Kopier alt** for hele listen eller **Lagre rapport…** for en egen tekstfil.

Klikk på et dokument for å lese det. Merk av for dokumentene du vil behandle sammen. Kontroller antall og utvalg før du gjør endringer eller eksporterer. Over dokumentet finner du **Nytt dokument** og **Rediger i Linje Writer**. I smale vinduer ligger begge i **Linje Writer**-menyen. Redigering åpner dokumentet som vises, også når flere filer er krysset av. Binder følger med på det valgte dokumentet og oppdaterer visningen etter lagring i Linje Writer, også ved autolagring. Oppdateringen venter mens du redigerer et skjema eller kjører en jobb. Bruk ⌘R for å oppdatere hele mappen.

Dialogvinduer åpnes i én av to størrelser, avhengig av innholdet. Dra i tittelen for å flytte vinduet eller i nedre høyre hjørne for å endre størrelsen. Du kan rulle i lange skjemaer mens knappene nederst står i ro.

Hvis Binder ikke finner Linje Writer, kan du velge **Vis i Finder** på Mac eller **Vis i Filutforsker** på Windows. Da kan du åpne den lagrede filen i en annen teksteditor. Ved **Nytt dokument** åpnes prosjektmappen. Hvis du avbryter før du velger et filnavn, opprettes ingen fil. På Windows kan du velge **Finn programmet…** og peke på **Linje Writer.exe**.

Velg **Leserekkefølge** for å dra dokumenter til ny plass i prosjektet. Andre sorteringer endrer bare visningen. Grupper etter mappe eller opprett **Kategorier**. En overordnet kategori inkluderer underkategoriene. Kategorier flytter ingen filer på disken.

## Prosjektinnstillinger

Prosjektinnstillingene gjelder hele prosjektet, uavhengig av filtre og avkryssing. Legg inn prosjektnavn, firma, forfatter, kunde og nettsted. Velg felles sideoppsett, topptekst, bunntekst, etiketter, statusnavn og terminologi. Innstillingene lagres i den skjulte filen .linje-binder.md i prosjektmappen. Ta den med ved flytting.

Lagre bare prosjektet for å oppdatere forhåndsvisning og eksport. Velg skriving til dokumentene hvis Markdown-filene også skal oppdateres. Egne dokumentvalg beholdes med mindre du uttrykkelig erstatter dem. Kontroller forslagene før lagring. Endringer i godkjente versjoner kan kreve ny godkjenning.

## Egenskaper og redigering per fil

Åpne **Egenskaper** (⌘U) for ett eller flere dokumenter. Utvalget angis i vinduet. Felles endringer lagres som egne valg i hvert dokument. **Varierer** betyr at dokumentene har ulike verdier. Hvert dokument beholder sin verdi til du velger en ny. Trykk ⌘Z for å angre siste endring, også valg, innliming og utfylling. Et punkt viser hvilke deler av panelet du har endret. Velg **Avbryt** for å forkaste alle endringene i skjemaet.

**Sideoppsett** er åpent første gang du viser **Egenskaper**. Her finner du stil, papir, dokumentstruktur, topptekst og bunntekst. Når du åpner en annen gruppe, lukkes sideoppsettet. **Marger og avstand** viser om dokumentene bruker **Standard for stilen** eller egne verdier. Velg **Bruk standard for stilen** for å fjerne egne mål. **Følg prosjektets oppsett og struktur** fjerner dokumentets egne valg for sideoppsett og struktur.

Bruk **Rediger per fil** til å angi ulike numre, revisjoner, metadata, statuser og datoer. Enkeltceller går foran felles verdier. Enter flytter nedover. Innliming fra regneark hopper over tomme celler. Bruk **Fyll nedover** for å gjenta en verdi. Velg et startnummer og **Nummerserie** for å øke en siffergruppe. Velg **Fyll tomme felt med filnavn** for å nummerere dokumenter som mangler nummer. For ett dokument kan du høyreklikke i nummerfeltet og velge **Bruk filnavn**. Filtypen utelates.

Søk og erstatt kan også endre kode, lenker og formler. Foretrukne uttrykk gjelder hele uttrykk i overskrifter og avsnitt med samme bruk av store og små bokstaver. Kontroller hvert treff.

## Dokumentstyring og endringslogg

Under **Prosjektinnstillinger → Dokumentstyring** velger du om dokumentstyringstabellen skal vises og hvor endringsloggen skal stå. Nye tabeller bruker prosjektets etiketter hvis de er angitt. Ellers brukes dokumentets språk når det er angitt. Under **Rader uten revisjon og dato** kan du velge hva som skal stå i første kolonne når oppføringen bare har en beskrivelse. **Tilbakestill** henter standardtekstene på valgt språk og beholder radvalgene. En prikk ved feltet viser at teksten er endret. Hold pekeren over feltet for å se den forrige teksten. Et språkbytte alene endrer ikke lagrede etiketter.

Åpne **Dokumentstyring** i **Egenskaper** for å redigere dokumentnavn, nummer, revisjon, datoer, forfatter, eier og status. Feltene for navn og dato vises når du velger **Godkjent**. Under **Rader og etiketter…** nederst i seksjonen kan du krysse av for **Skrevet av** for å vise forfatteren i tabellen. Hvis forfatterfeltet er tomt, brukes prosjektets forfatter. Du kan angi ulike navn under **Rediger per fil → Detaljer**. Skriv **Stikkord** adskilt med komma nederst i **Egenskaper**.

Velg **Endringslogg → Plassering** for å vise loggen i starten eller på slutten av dokumentet, eller skjule den. Skjulte oppføringer beholdes i filen.

Åpne **Endringslogg → Rediger oppføringer…**. Radene står i samme rekkefølge som i dokumentet. Rett en oppføring direkte på raden, eller velg **Fjern**. Hvis de valgte dokumentene har ulike logger, kan du utvide hvert filnavn for å se oppføringene. Velg ett dokument for å rette i loggen.

- Velg **Ny revisjon** under listen. Binder foreslår neste nummer og dagens dato. Du kan skrive over begge. Den siste nye raden oppdaterer også dokumentets revisjonsnummer og dato. Velg flere dokumenter for å legge til samme beskrivelse i alle. Verdier fra **Rediger per fil** har prioritet.
- Velg **Legg til tidligere revisjon** over listen for å sette inn en rad øverst. Dokumentets revisjonsnummer og dato beholdes.
- Lim inn tidligere oppføringer med ⌘V. Kopier én beskrivelse per linje eller to eller tre tabulatordelte kolonner uten overskrifter. Bruk revisjon, eventuell dato og beskrivelse.

Bruk hvert revisjonsnummer bare én gang i samme dokument. Kontroller resultatet i forhåndsvisningen før du oppdaterer filene.

## Topptekst, bunntekst og filnavn

Velg **Egenskaper → Sideoppsett** og deretter **Rediger…** ved toppteksten eller bunnteksten. Velg **Egen tekst** og tøm feltene for å skjule prosjektets tekst i dette dokumentet. Velg **Følg prosjektet** for å hente den tilbake. Ved masseendring kan du velge mellom å endre bare utfylte felt og å erstatte alle felt, også tomme.

Bruk **Sett inn felt** for å kombinere fast tekst med prosjekt- og dokumentverdier. Sjekk margene i forhåndsvisningen. I filnavn kan du for eksempel bruke `{document_number} - {title}`. Binder legger til filtypen. Hvert filnavn må være gyldig og ledig.

Hvis en felles verdi mangler, velger du **Prosjektinnstillinger** når du redigerer toppteksten eller bunnteksten, eller i **Se gjennom endringer**. Du kan også bruke tannhjulet mens du redigerer **Egenskaper**. Under **Generelt** fyller du inn prosjektnavn, firma, forfatter, kunde eller nettsted. Velg **Lagre prosjekt** og la valgfrie filendringer stå umerket. Binder går tilbake til utkastet. Se gjennom dokumentendringene på nytt før du oppdaterer filene.

Bruk **Egenskaper → Dokumentstyring** for å angi forfatter, dokumentnavn, revisjon eller datoer per dokument. Dokumentets forfatter har forrang over prosjektets forfatter. Velg **Rediger per fil → Numre** for å angi dokumentnummer for flere filer. Midlertidige filvalg har ingen felles prosjektinnstillinger. Skriv inn manglende prosjektverdier som fritekst eller åpne prosjektmappen.

## PDF-metadata og kontroll

I Linje Writer kan topptekst og bunntekst inneholde både fritekst og PDF-felt som `{pdf.number}` og `{pdf.revision}`. Binder henter verdiene for hvert kapittel fra gjeldende dokumentkontroll, inkludert gjenkjente kontrolltabeller. Eksporten lar feltene i kildefilen stå urørt. Bruk `{pdf.revision}` for å følge PDF-verdien med lokal revisjon som reserve, eller malfeltet `{revision}` i Binder for å bruke bare styringsverdien. Se etter gjentakelser hvis de samme opplysningene allerede står i en synlig tabell.

Enkeltfiler bruker dokumentets PDF-felt. Binder fyller ut manglende tittel, forfatter, organisasjon og nøkkelord fra dokumentet og prosjektet. Ved dokumentkontroll får utfylt dokumentnavn, dokumentforfatter, dokumentnummer og revisjon forrang foran tilsvarende PDF-felt. Når en koblet **Skrevet av**-rad bruker prosjektets forfatter, får PDF-en samme forfatter. Ellers fyller prosjektverdiene ut tomme felt. Binder hopper over automatisk plassering av forfatter eller organisasjon når et PDF-felt i toppteksten eller bunnteksten allerede viser verdien. Egne prosjektmaler gjelder fortsatt. Velg **PDF-metadata** i innstillingene for samlet PDF for å angi egne felt for boka. Den bruker prosjektets standardverdier uavhengig av kapittelfeltene. Sjekk disse offentlige opplysningene før deling. Feltene lagres i PDF-egenskapene og XMP.

Før lagring åpner Linje den ferdige PDF-en på nytt i minnet og kontrollerer sidetall, sideformat, metadata og innebygde skrifttyper, også i innlagte sider. Ved feil stopper eksporten og en eventuell tidligere fil beholdes. Kontrollen sertifiserer ikke PDF/A, PDF/UA eller PDF/X. Det lokale MCP-verktøyet **inspect_pdf** viser metadata, språk, om XMP finnes, skrifttyper, antall lenker og om en lagret PDF har bokmerker.

Revisjonen i PDF-egenskapene er uavhengig av versjonsnummeret du skriver på siden. Kontroller begge før publisering. Hvis revisjonen er fylt ut, tar arkivkopien med en beskrivelse av XMP-feltet. Opplysningene kan leses lokalt. Hold sensitive opplysninger utenfor disse offentlige feltene.

## Lag en arkivkopi

Velg **Fil → Eksporter PDF/A-2b…** for å lagre en arkivkopi av gjeldende dokument. For enkeltvise PDF-er eller en samlet bok velger du **PDF/A-2b** ved siden av eksportformatet. For oversikter og prosjektpakker velger du **PDF/A-2b**. Valget gjelder bare denne eksporten. Ta vare på den redigerbare originalen separat.

Linje bygger inn en sRGB-fargeprofil og kontrollerer arkivmetadata og ressurser før lagring. Bildekanter kan se litt annerledes ut fordi PDF/A slår av interpolering av bilder. Krever arkivet dokumentasjon på samsvar, kan du validere den ferdige filen med PDF/A-2b-profilen i veraPDF.

## Lag en trykkopi

Velg **Fil → Eksporter PDF/X-4…**. For enkeltfiler, samlet bok, prosjektoversikt eller prosjektpakke velger du **PDF/X-4** i eksportvinduet. Velg trykkeriets CMYK-profil for riktig papir og trykkmetode (.icc eller .icm), og lagre en egen PDF. Linje bygger inn profilen og beholder fargestyrt RGB-innhold for konvertering hos trykkeriet.

Sideformatet blir ferdig beskåret størrelse. Linje legger ikke til utfall eller skjæremerker. Lenketekst er synlig, men lenkene er ikke aktive i trykkopien. Be trykkeriet kontrollere filen før trykk, særlig hvis de krever utfall eller bare CMYK.

Fargene kan se annerledes ut når PDF-leseren simulerer trykk, særlig der gjennomsiktige lag overlapper. Kontroller den lagrede trykkopien med trykkeriets profil. Be om prøvetrykk når fargene er avgjørende.

Les **Trykkontroll for PDF/X-4** før du lagrer. Sjekk ferdigformat, trykkprofil, registrerte fargerom og innebygde skrifttyper. Se over sidene med gjennomsiktighet eller ufullstendig kontroll. Linje måler hvert bilde i størrelsen det får på trykk. Under 300 ppi kan du vurdere et bilde med flere piksler eller gjøre bildet mindre i dokumentet. Følg trykkeriets råd om oppløsning.

Du kan fortsette etter et råd eller avbryte før PDF-en skrives. Feil i blant annet trykkprofil eller innebygging av skrifttyper stopper eksporten. Ved eksport av flere PDF-er kan du hoppe over én fil eller stoppe. Ferdige filer beholdes.

Hvis Linje avviser profilen, be trykkeriet om en komplett CMYK-trykkprofil i ICC v2- eller v4-format. Med det lokale verktøyet **inspect_pdf** kan du sjekke **pdf_details.print** i den lagrede kopien. Sammenlign **profile.sha256** med kontrollsummen til profilen fra trykkeriet. I en trykkopi fra Linje skal **trim_matches_media_pages** være lik antall sider.

## Leserekkefølge i PDF

Eksporterte PDF-er er ennå ikke testet manuelt med VoiceOver på macOS eller NVDA på Windows. Automatiske kontroller undersøker dokumentstrukturen. Hvordan skjermleserne leser opp innholdet og håndterer navigering, er fortsatt uavklart.

Ved eksport får overskrifter og avsnitt automatisk PDF-tagger for skjermlesere. Den samlede PDF-en har ett overskriftshierarki i bokas leserekkefølge. En overskrift får nivået rett under nærmeste foregående overordnede overskrift, også på tvers av sideskift. Start hvert selvstendige kapittel med # eller bruk valget for å legge til manglende kapitteltitler. Titlene på forsiden og i innholdsfortegnelsen står utenfor kapittelhierarkiet. Taggene endrer verken synlig tekst eller oppsett. Gjentatte topp- og bunntekster holdes utenfor leserekkefølgen. PDF-forsider og faste innlagte sider beholder ikke taggene fra originalfilene. Kontroller disse sidene separat.

Lister i kapitlene beholder nivåene sine. Tabeller fra Markdown og Linje Solve har egne tagger for kolonneoverskrifter og dataceller. PDF-en merker aktive lenker, også mellom kapitler og fra innholdsfortegnelsen.

PDF-en gir støttede formler på egne linjer en tekstversjon. Brøker, røtter og andre uttrykk skrives på én linje i tekstversjonen. Forklar kompliserte formler i teksten rundt. Skjermlesere kan uttale symbolene forskjellig.

Beskriv bilder som formidler informasjon i hakeparentesene, for eksempel `![Vannet stiger ved brygga](brygge.png)`. PDF-en bruker beskrivelsen som alternativ tekst. La hakeparentesene stå tomme bare for dekorative bilder. En egen bildetekst blir med i leserekkefølgen. Forklar viktige sammenhenger i diagrammer i teksten rundt.

Linje legger til Unicode-tabeller for MacRoman og støttede asiatiske tegnsett når skriften mangler en slik tabell. På macOS bruker Linje også teksten bak enkelttegn til å fylle hull i Unicode-tabellene for enkelte TrueType-skrifter. Linje hopper over tvetydige tilfeller. Dette hjelper PDF-lesere med søk og kopiering. I **inspect_pdf** viser **fonts_without_to_unicode** hvilke skrifter som mangler en eksplisitt tabell. Test søk og kopiering også på innlagte sider.

Feltet **tagged** i **inspect_pdf** viser om PDF-en har en taggstruktur. Under **pdf_details.headings** viser **by_level** antall overskrifter på hvert nivå fra H1 til H6 i hele filen. **level_jumps** teller sprang over nivåer. **first_jump** viser hvor det første spranget er. Er **headings** null, mangler strukturen eller kan ikke leses. Kontroller leserekkefølgen med en skjermleser før deling.

## Eksport og utskrift

Eksporter gjeldende PDF med ⌘E eller skriv ut med ⌘P. Velg enkeltvise PDF-er eller kopier av Markdown for flere filer. Behold relative bilder og lenker sammen med kopiene. Eksterne bilder er blokkert til du tillater lasting. Kontroller adressene og se etter manglende bilder, beregningsfeil og margvarsler.

Enkeltfiler beholder Linjes markører for tittelside og innhold. I samlet PDF bruker Binder bokens felles innstillinger og utelater automatiske kapittelforsider og `<!-- linje:contents -->` fra kapitlene. Et sideskift rett før og rett etter en slik innholdsfortegnelse utelates sammen med listen. Nummererte tittelsider og `<!-- linje:contents local -->` beholdes. Hver fil har egne tittelnumre og PDF-lenker. Lokale lister stopper ved kapittelgrensen og viser bokens sidetall.

I en samlet PDF bruker Binder valget **Sideskift før overskrift 1** fra det første kapitlet i Linje Writer. **Alltid ny side** gjelder også når en fil inneholder flere kapitler. Filgrenser og manuelle sideskift gir ingen ekstra blank side. Enkeltvise PDF-er følger valget i hver fil.

Får du andre sideskift i boka enn i en enkeltvis PDF, sjekker du første kapittel i leserekkefølgen. Åpne det i Writer og sammenlign **Avanserte innstillinger → Paginering** og **Avanserte innstillinger → Bokstavavstand** med kapitlet du undersøker. Etter en endring lagrer du kapitlet i Writer, oppdaterer dokumentlisten i Binder og kontrollerer **Bok** på nytt.

I kapitler med én spalte sammenligner Binder sideskift over flere sider. Se særlig på spørsmål og svar, innledninger til lister og korte konklusjoner i samlet forhåndsvisning. Fra **Standard** og oppover kan automatisk linjeavstand og størrelsen på bilder med automatisk bredde endres litt. Angi en felles linjeavstand for å låse den. Angi bildebredden i Writer for å beholde bildets størrelse.

En samlet PDF bruker justeringene for sidefylling og bokstavavstand fra det første kapitlet. Enkeltvise PDF-er bruker verdiene fra hvert dokument. Binder beregner automatisk finjustering på nytt for det samlede oppsettet med innstillingen fra første kapittel. Når du velger et trinn mot Fyll siden i Writer, sammenligner Binder sidetall og tomrom i hele boka, også i spalter og over fotnoter. Kontroller avsnittsslutt og notenumre i den samlede forhåndsvisningen. Hvis nummerering eller plassering av noter ikke kan bekreftes, stopper PDF-eksporten. Begge eksportmåtene beholder lokal bokstavavstand for avsnitt og overskrifter, også en uttrykkelig verdi på 0 %. Binder respekterer manuelt valgt avsnittsavstand også med Fyll siden. For å la et avsnitt følge dokumentet igjen fjerner du krysset for **Egen bokstavavstand** i Writer og lagrer kapitlet. Endrer du marger eller skriftstørrelse i Binder, beholder dokumentene disse justeringene fra Writer.

Under **Prosjektinnstillinger → Samlet PDF** velger du felles forside, innholdsfortegnelse og kapitteloverskrifter for hele samlingen. **Forhåndsvis sider** viser alle kapitlene i leserekkefølge før du lagrer. Dokumentenes egne forsider og innholdsfortegnelser beholdes i enkeltfilene. Velg plassering av noter i Linje Writer for hver fil. I samlet PDF er hver fil ett kapittel. Første fil bestemmer hvordan notene nummereres i boken. Fotnoter bruker 1, 2, 3 og sluttnoter bruker i, ii, iii.

Slå på **Forside** og velg **Bruk PDF-forside…** for å erstatte den genererte forsiden. Den teller som side én før innholdsfortegnelsen og vises uten topptekst og bunntekst. **Bruk generert tittelside** henter tilbake teksten. Du kan også velge en forside bare for denne eksporten under **Eksporter → Samlet PDF**.

Velg en lokal, ukryptert PDF fra et hvilket som helst program. Filen må ha én side med samme papirstørrelse og retning som dokumentet. Bruk PDF 1.7 eller eldre, maks 32 MiB, med hele arket synlig. Gjør skjemaer og kommentarer om til vanlig sideinnhold og fjern vedlegg først. Lenker på forsiden blir inaktive. Komplekse filer kan bli avvist. Kontroller formatet på nytt ved endring av kapittelrekkefølgen.

Velg **Lag i Linje Layout…** for å åpne en redigerbar forside med samme stil, papirstørrelse og retning som dokumentet. For en samlet PDF brukes stilen til første kapittel hvis du ikke overstyrer den. Lagre den redigerbare .layout-filen separat. I Linje Layout velger du **Save & Insert in Linje Binder…** og lagrer PDF-en i dokumentmappen. Binder setter forsiden inn i det åpne skjemaet. Kontroller den før du tar endringen i bruk. Har du byttet visning, går du tilbake til det opprinnelige utvalget og velger **Sett inn** med filnavnet.

Hvis programmet ikke finner Linje Layout, kan du velge **Velg PDF…** eller **Avbryt**. Avbryt beholder tittelsiden og det du har skrevet. På Windows kan du bruke **Finn programmet…** for å velge **Linje Layout.exe**. **Utgivelser på GitHub** åpner prosjektets utgivelsesside i nettleseren.

Behold PDF-en sammen med dokumentet. Hvis du bekrefter overskriving av en eksisterende PDF, må du velge den på nytt i andre dokumenter som bruker den. **Export PDF Only** lagrer en PDF uten å sette den inn.

For enkeltfiler velger du **Egenskaper → Sideoppsett → Dokumentstruktur → Bruk PDF-forside…** og ser gjennom endringene før du oppdaterer filene. En felles forside må passe til hvert dokument. Endret forside krever ny godkjenning for godkjente dokumenter. Ta med PDF-filene når du flytter prosjektet. Binder lagrer filsti og kontrollsum. Hvis PDF-en mangler, er endret eller ikke passer, stopper eksporten av den aktuelle PDF-en. Velg filen på nytt og kontroller forhåndsvisningen.

Mangler et kapittel overskrift på nivå 1, kan Binder sette inn dokumentnavnet som overskrift i PDF-en. Hvis navnet er tomt, brukes tittelen på dokumentets egen forside og deretter filnavnet uten filtype. Åpne **Nye kapitteloverskrifter** i forhåndsvisningen for å se resultatet.

Velg **Eksporter → Samlet PDF** for å kontrollere et utvalg eller endre rekkefølge og oppsett bare for denne eksporten. Klikk på et eksportert filnavn i resultatlisten for å vise filen i mappen. **Kopier rapport** tar med hele filstien.

Bruk **Prosjektoversikt…** for en egen PDF med dokumentliste. Velg utvalg, gruppering, overskrifter og felter. Kontroller eksemplene og forhåndsvisningen.

## Lenker mellom kapitler

Skriv `[Se metoden](Metode.md#utvalg-og-data)` for å gå til **Utvalg og data** i et annet kapittel. Bruk `[Vedlegg](Notater/Vedlegg.md)` for å gå til starten av en fil, også når den mangler overskrift. Skriv mellomrom i filnavn som `%20`. I lenker til overskrifter bruker du små bokstaver og bindestrek for mellomrom. Ved like overskrifter i samme fil legger du til `-1` for den andre, `-2` for den tredje og så videre.

Både forhåndsvisningen og den samlede PDF-en følger leserekkefølgen. En lenke som `[Detaljer](#detaljer)` søker først i eget kapittel og deretter blant bokas eksisterende overskriftslenker. Hvis en lenke til en Markdown-fil viser til et utelatt kapittel eller en ukjent overskrift i filen, varsler Binder før eksport. Sjekk filstien og overskriften, eller ta med kapittelet. Fortsetter du, blir lenken inaktiv. Markdown-filene forblir uendret.

## Sett inn sider

Velg **Eksporter → Sett inn sider** eller **Samlet PDF** i prosjektinnstillingene. Klikk på antall innlegg over dokumentlisten for å komme tilbake. Lagre filene i prosjektmappen. Velg en fil fra Linje Solve eller Linje Layout, eller en ferdig PDF. Plasser den før et kapittel eller bakerst. En valgfri tittel vises i innholdsfortegnelsen. Nye innholdsfortegnelser tar med de to øverste nivåene. Du kan velge fra ett til seks.

Linje Solve følger bokens stil og sidenummerering. Sider fra Linje Layout og PDF teller med i boken og beholder hele sideflaten. Velg **Tilpass til bokens marger** for å gi plass til topptekst og bunntekst. Bruk samme papirformat og retning som boken. Installer Linje Layout ved siden av Binder for å bruke redigerbare Linje Layout-filer. Boken må ha minst ett Markdown-kapittel.

Velg **Sjekk koblede filer** for å se endringer. Behold filene som slutter på .ark.json sammen med dokumentene. Se gjennom endrede innlegg og velg **Bruk nyeste fil** før ny eksport. Kontroller alltid forhåndsvisningen.

## Godkjenn og publiser

Velg **Godkjent** i Egenskaper. Oppgi navn og godkjenningsdato, gjennomgå de ferdige sidene og bekreft. Endringer etter godkjenning kan kreve ny godkjenning. Standardnavnene følger visningsspråket. Egne navn under **Prosjektinnstillinger → Statusnavn** beholdes ved språkbytte og endrer ikke reglene for godkjenning.

Nye godkjenninger kontrollerer innholdet i tilknyttede bilder. Last inn eksterne bilder før godkjenning. Binder kontrollerer bildepunktene du har tillatt å laste inn i denne økten. Åpne mappen på nytt og last inn bildene igjen for å sjekke serveren på nytt. Manglende eller endrede bilder krever gjennomgang. Eldre godkjenninger beholder sitt opprinnelige omfang til du godkjenner på nytt.

Velg **Prosjektpakke…** (⇧⌘E) for en datert mappe med PDF-er og en lenket indeks i leserekkefølge. Velg om utkast og dokumenter til gjennomgang skal tas med. Arkiverte dokumenter og versjoner som krever ny godkjenning utelates.

## Utkast og filhistorikk

En prikk (•) foran vindustittelen betyr at du har endringer i et skjema. Binder lagrer utkast lokalt på denne maskinen. Åpner du **Prosjektinnstillinger** mens du redigerer **Egenskaper**, har hvert skjema sitt eget utkast. Prikken vises så lenge ett av skjemaene har endringer. For å oppdatere kapitlene går du tilbake til **Egenskaper**, velger **Se gjennom endringer** og bekrefter oppdateringen.

- Se hvilket skjema Binder spør om når du avslutter programmet. Velg **Lagre utkast og avslutt** for å fortsette senere på samme maskin, **Forkast og avslutt** for å slette utkastet til dette skjemaet eller **Fortsett å redigere** for å gå tilbake. Dokumentfilene forblir uendret.
- Hvis lagringen mislykkes, blir Binder stående åpent. Sjekk ledig diskplass og skrivetilgang til mappen. Velg deretter **Lagre utkast og avslutt** på nytt. Ser du **Utkastet ble ikke lagret** mens du redigerer, velger du **Prøv igjen** når problemet er løst.
- Ved neste oppstart kan du velge **Fortsett** for å åpne skjemaet eller **Senere** for å beholde utkastet. Binder leser filene på nytt. Kontroller verdiene og bekreft før oppdatering. Godkjenning og eksport må startes på nytt.

Hvis en handling er uleselig, kan du åpne historikkmappen. Kopier .copy-filene til en annen mappe og sammenlign med dagens dokumenter før bruk. Ved skadet kvittering kan du lagre en kontrollert kopi. Direkte gjenoppretting er da sperret. Hvis størrelsen er ukjent, må mappetilgangen kontrolleres før neste oppdatering.

Ved flytting kopierer du prosjektmappen med den skjulte filen .linje-binder.md og lokale bilder. Behold relative stier, sjekk bilder utenfor mappen og kontroller dokumentlisten og samlet visning i kopien. Privat historikk og utkast blir igjen på den opprinnelige maskinen.

Lagre og lukk filer i andre programmer før oppdatering. Binder kontrollerer og lagrer originalen lokalt før en eksisterende fil erstattes. **Avbryt** stopper etter gjeldende fil. Se rapporten for feil og filer som ble hoppet over. **Gjenopprett originaler…** reverserer fullførte dokumentendringer når både kopien og dagens fil stemmer. Gjenoppretting lagrer også versjonen den erstatter.

Åpne **Arkiv → Filhistorikk…** også etter omstart eller uten åpent prosjekt. Velg en handling, sjekk datoen og velg **Sammenlign**. Merk ett, flere eller alle dokumenter som kan gjenopprettes. Prosjektfilen er et eget valg som kan endre innstillinger, kategorier, leserekkefølge, dokumentliste og godkjenningsstatus. Kontroller prosjektet før publisering.

Ved senere redigering, flytting eller avbrudd uten sikker kvittering kan du sammenligne og velge **Lagre som kopi…**. Mangler filen, velg **Opprett fra kopi…**. Bruk et ledig navn. Kopien kan være eldre enn siste endring. Binder fortsetter aldri avbrutte skrivejobber automatisk.

**Innstillinger → Filhistorikk** viser plassbruk og utløp. Utgangspunktet er 30 dager og 1 GB per bruker. Binder rydder utløpte handlinger ved oppstart og før skriving og spør før nyere handlinger må vike. Øk grensen eller velg færre filer ved behov. Ved plassmangel må du sjekke rapporten og historikken før du prøver igjen. Aktive og uavklarte handlinger er beskyttet. Du kan rydde fullført historikk for én eller alle mapper.

Private kopier i Studios **History**-mappe kan inneholde fortrolig materiale også etter sletting av originalen. Ta egen sikkerhetskopi av prosjektet. Historikken er lokal og erstatter ingen formell revisjonslogg.

Binder lar eldre .bak-filer ligge. Velg **Gjennomgå eldre kopier…**, velg mappe, sammenlign og importer ønskede kopier. Kontroller opphavet først. Importerte kopier kan bare hentes ut som nye filer. Flytting av kontrollerte, uendrede kopier til papirkurven krever egen bekreftelse.

## Arbeid med Codex

Be for eksempel om «Bruk Linje Binder via MCP til å kontrollere leserekkefølgen og eksportere kapitlene som én PDF.» Binder arbeider med lagrede kapitler. Bruk Linje Writer til å skrive en enkelt rapport eller endre selve kapittelteksten. Codex kan opprette et prosjekt og foreslå endringer i innstillinger, leserekkefølge, forside og dokumentopplysninger. Se gjennom forslaget før lagring. Godkjenning skjer i Binder.

Ved opprettelse med create_project foreslår Binder en fast liste over dagens kapitler. Bruk order for å angi bestemte kapitler. For å ta med fremtidige filer automatisk utelater du order og setter follow_folder til true. Åpne den lagrede mappen i Binder for å legge prosjektet i biblioteket.

### Legg til kapitler i et lagret prosjekt

1. Begynner du med en tom bok, bruker du Linje Writer til å lagre første kapittel i prosjektmappen. Kall `inspect_project` i Binder. Se leserekkefølgen i `documents` og andre lagrede Markdown-filer i `membership.outside`. Rapporten skiller mellom manglende filer (`missing`) og filer Binder ikke kan kontrollere (`unavailable`).
2. Be Binder legge til kapittelet. Kall for eksempel `set_membership` med `{"folder":"Håndbok","mode":"fixed","add":["Del 1/Velkommen.md"]}`. Bruk nøyaktige stier fra prosjektmappen med vanlig skråstrek. Bruk `remove` med stien for å ta et kapittel ut av listen. Du kan legge til og fjerne kapitler i samme forslag.
3. Gjennomgå `proposal.membership` og de foreslåtte innstillingene. Etter bekreftelse gjentar du kallet med samme argumenter, `apply=true`, `snapshot` og `review`. Hvis et kapittel er endret, må du gjennomgå forslaget på nytt. Binder lagrer prosjektfilen med filhistorikk. Når du fjerner et kapittel, mister det plassen i leserekkefølgen og kategorien. Markdown-filen blir liggende. Flytt først eventuelle innstikk som er knyttet til kapittelet. Har filen fått nytt navn, kan du koble den til igjen under **Prosjektdokumenter** i Binder for å beholde plasseringen.
4. Sjekk `documents` i svaret. Bruk `set_reading_order` for å endre rekkefølgen på alle kapitlene. Valider og forhåndsvis boken.

Hvis et innstikk står foran et manglende kapittel, bruker du `set_inserts` med hele listen over innstikk. Velg et tilgjengelig kapittel i `before` eller utelat feltet for å flytte innstikket bakerst. Gjennomgå og lagre denne endringen først. Gjennomgå deretter et nytt forslag fra `set_membership` for å fjerne det manglende kapittelet. Rett eventuelle lesefeil før du gjør disse endringene.

Bruk `mode="follow_folder"` uten add eller remove for å ta med alle lesbare kapitler nå og ved senere oppdateringer. Sjekk hvilke filer som kommer med, og hvilke manglende stier Binder slutter å følge. Bytt tilbake med `mode="fixed"` for å beholde dagens kapitler. Du kan utelate filer med `remove` i samme forslag.

Velg **Del prosjektvalget via MCP** i innstillingene for å dele hvilket kapittel som er valgt og hvilke kapitler som er merket. Slå av valget for å koble fra.

### Publiseringsfelt og pakker

Åpne **Generelt** i prosjektinnstillingene og utvid **Publiseringsfelt**. Legg inn felles revisjon, eier, nummer eller datoer. Bruk {project.revision} for felles revisjon i topp- eller bunntekst. {revision} viser fortsatt kapittelets revisjon. Be Codex eksportere feltene og fylle ut en kopi av en mal i Linje Layout, Linje Writer eller Linje Solve.

Be Codex kontrollere prosjektet og lage en publiseringspakke i en ny mappe. Pakken inneholder PDF, register, manifest og tekstkopier for sammenligning. Behold prosjektet med bilder og lenkede filer for redigering. Be om en gjennomgangskopi med Draft.pdf dersom kapitler fortsatt er utkast. Ved neste revisjon kan du sammenligne prosjektet med forrige pakke og inkludere endringene i den nye.

Codex kan lage et redigerbart ZIP-arkiv med archive_project. Kontroller fillisten og ta med eventuelle ekstra originaler før du godkjenner. Pakk ut i en ny mappe.

## Kontroller en lagret PDF med Codex

Be om sideantall, papirformat og tekst med inspect_pdf. Første side har nummer 1. Bruk preview_pdf for å se den lagrede siden. På Windows kan en importert side mangle tekst som kan hentes ut. Kontroller derfor bildet av siden. På Windows bruker MCP prosessoren til å tegne PDF-sidene. Ved import av komplekse sider bør du også kontrollere skrifter og gjennomsiktighet i PDF-leseren mottakeren bruker.

## Versjon og lisenser

Åpne **Om Linje Binder** for å se versjonsnummeret, **Lisens** og **Tredjepartslisenser**. Velg **Standardbiblioteket i Rust** i listen og trykk på **Åpne lisensmerknader for Rust…**.
