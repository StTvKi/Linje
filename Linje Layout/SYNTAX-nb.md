# Linje Layout-syntaks

Kopier én linje eller et helt eksempel med Command-C og lim inn med Command-V. På Mac kan du søke i dette vinduet med Finn. Kommandoer, egenskaper og verdier i koden skrives likt på begge språk.

## Tekstboks

Rykk egenskapene inn to mellomrom. La det stå en tom linje før teksten. Etter End Box får vanlig Markdown standardinnstillingene igjen. En ny Box eller en gruppegrense avslutter også boksen.

```folio
Box
  fill: mint
  pad: 5

## A short note
Write **bold** or *italic* text.

End Box
```

## Side og standardvalg

Bruk Defaults én gang øverst. Bare Defaults godtar paper, orientation og mode. Avstander måles i millimeter, skriftstørrelser i punkter og vinkler i grader.

Nye dokumenter har allerede innstillinger for Contemporary. Erstatt den eksisterende Defaults-delen når du prøver hele eksempelet nedenfor, eller endre bare egenskapene du trenger. Du kan fortsatt velge en annen skrift eller overskriftsstørrelse i en enkelt boks.

```folio
Defaults
  paper: A4
  orientation: portrait
  mode: flow
  margin: 18
  space: 6
  gap: 5
  font: 11

# A fresh page
```

Velg A0, A1, A2, A3, A4, A5, A6, B5, Letter, Legal eller Tabloid. Egendefinert bredde og høyde kan være fra 40 til 1000 mm. Langsiden kan være høyst fire ganger så lang som kortsiden.

```folio
Defaults
  paper: 150, 210
  orientation: landscape
  mode: single

One wide page
```

Utgangspunktet er A4, portrait og single. Bruk flow for å legge til sider ved behov. margin angir yttermarg, space gir avstand mellom grupper og gap mellom spalter eller bokser på en rad.

Velg automatisk høyde og loddrett plassering for tekst som skal fortsette over flere sider. Ha overskriften i samme boks som teksten under. Rader, laggrupper, bilder, figurer og bokser med fast høyde holdes samlet. Del en gruppe som blir større enn en side.

## Lag og dekkevne

Bruk Layers for å la bokser overlappe. Første Box ligger bakerst. Skriv End Layers for å fortsette under gruppen. Hver gruppe må få plass på én side. Du kan ikke legge Row eller Layers inni hverandre.

```folio
Layers
  Box
    fill: navy
    pad: 10

    **Open studio**

  Box
    anchor: middle right
    width: 30%
    offset: -4, 0
    opacity: 80%
    fill: gold
    align: center
    pad: 4

    **Friday**

End Layers
```

Standardverdien for anchor er top left. Andre valg er top center, top right, middle left, center, middle right, bottom left, bottom center og bottom right. offset angir to avstander i mm. Positive tall flytter mot høyre og ned. Angi begge på bokser i Layers.

Boksen fyller som standard gruppens bredde. Angi bredde i mm eller prosent. Høyden følger innholdet hvis du ikke låser den. Loddrett forskyvning kan øke automatisk høyde. Hold boksene innenfor gruppens bredde og eventuell fast høyde.

opacity gjelder hele boksen, også tekst og bilder. Velg 0% til 100% i Defaults, Row, Layers, Style eller Box. Standard er 100%. Legg teksten i en egen boks over en gjennomsiktig bakgrunn for å beholde full dekkevne på teksten.

## Rader og andeler

Bruk Row for uavhengige tekster. Rykk hver Box inn to mellomrom og egenskapene og innholdet fire. Avslutt med End Row. Utelat widths for å dele bredden likt.

```folio
Row
  gap: 5
  pad: 4
  valign: middle

  Box
    weight: 2
    fill: mist

    Two shares

  Box
    fill: sand

    One share

End Row
```

**Radoppsett** legger fordelingen på Row. **Bred venstre** med tre bokser gir «widths: 2, 1, 1». En egen width, weight eller size i en boks erstatter boksens andel. **Fellesverdier** legger utseende og tekstinnstillinger på Row eller Layers. Navngitte stiler og lokale verdier har fortsatt forrang.

Angi widths på Row med én verdi per boks. Bruk desimalpunktum i lister. Faste lengder og prosenter tar plass etter at mellomrommene er trukket fra. Vekter fordeler resten. auto er én andel.

```folio
Row
  widths: 35mm, 25%, 1.5, auto

  Box

    Fixed

  Box

    Quarter

  Box

    Larger

  Box

    Smaller

End Row
```

Angi width eller weight på en enkelt boks for å overstyre listeverdien. Bruk weight bare i rader.

```folio
Row
  Box
    width: 40%

    Left

  Box
    width: auto

    Right

End Row
```

## Spalter

Velg 1 til 6 spalter for sammenhengende tekst. Angi columns i Defaults eller Box. gap på en boks angir spalteavstanden.

```folio
Box
  columns: 2
  gap: 7

One story flows from the left column into the right. Add another paragraph to see the columns balance.
```

## Delte verdier

Definer en verdi på en innrykket linje i Defaults. Bruk navnet som hele verdien til en egenskap.

```folio
Defaults
  $brand: teal
  $inset: 6
  $title: 22
  gap: $inset

Style Note
  border: $brand
  pad: $inset
  h2: $title

Row
  Box Note
    ink: $brand

    ## Morning
    Meet at the pier.

  Box Note
    ink: navy

    ## Afternoon
    Walk the coast.

End Row
```

Endrer du $brand, oppdateres begge rammene og teksten i den første boksen. Den andre beholder sin lokale farge navy. En delt verdi kan brukes i flere stiler og lokale innstillinger.

Start med $ og en bokstav fra A til Z. Fortsett med bokstaver, sifre, bindestrek eller understrek. Store og små bokstaver behandles likt. Definer hvert navn én gang med en direkte verdi på én linje. Verdien må passe til alle egenskapene den brukes på.

Delte verdier kan brukes for Style-egenskaper og for margin, space, gap, columns, width, height og line style. Skriv bildestier, sidevalg og mållister direkte. Markdown, kode og eldre bokser på én linje forblir uendret.

## Navngitte stiler

Velg en boks og trykk på + Ny stil i Stiler for å gjenbruke utseendet. Velg Bruk for å gi en annen boks samme stil.

Definer stilene før første tekst eller gruppe. Start navnet med en stor bokstav og bruk bokstaver, sifre eller bindestreker. Skriv ett stilnavn etter Box. Innstillingene brukes i rekkefølgen Defaults, Row eller Layers, Style og til slutt Box.

```folio
Style Notice
  fill: navy
  ink: white
  pad: 5
  radius: 3

Box Notice
  align: center

Please arrive at noon.
```

Style kan angi typografi, justering, figur, farge, dekkevne, innvendig marg og kanter. Angi plassering, størrelse, spalter, bilder og sidevalg utenfor stilen.

## Skrift og justering

Velg skriftfamilie eller skriftsnitt med body og headings. På Mac brukes installerte skrifter. Windows bruker skriftkatalogen for utskrift. Blant annet brukes Arial for Helvetica Neue og Georgia for Baskerville. Kontroller linjeskiftene på maskinen som skal brukes. Skriv litt av navnet og trykk Tab. Bruk headings: auto for å følge brødteksten. En familie støtter fet og kursiv når de finnes. Et bestemt snitt som Avenir Next Demi Bold beholder utseendet.

Helvetica og Times er kortnavn for Helvetica Neue og Times New Roman. Bruk Helvetica Regular for familien Helvetica. Andre eksempler er Arial, Baskerville, Georgia, Menlo og Palatino. Start Linje Layout på nytt etter at du har endret installerte skrifter.

```folio
Box
  body: Georgia
  headings: Baskerville
  font: 11
  h1: 28
  h2: 18.5
  h3: 13
  h4: auto
  h5: auto
  h6: auto
  align: center
  valign: middle

# Title
Body text
```

Velg 5 til 120 punkter for font og h1 til h6. auto på en overskrift følger brødtekststørrelsen. Utelat innstillingen for å arve den.

Velg left, center eller right for align. Velg top, middle eller bottom for valign.

## Farge, hjørner og kanter

```folio
Box
  fill: mist
  ink: navy
  pad: 6
  radius: 4
  border: teal
  border style: dashed
  border width: 0.5
  accent: gold
  accent side: left
  accent width: 3

A framed note
```

Fargenavnene er navy, black, white, charcoal, slate, mist, blue, teal, mint, sand, gold og coral. Du kan også bruke seks heksadesimale sifre som 146A72 eller #146A72. Prosjektmaler kan bruke {{project.accent}}, {{project.ink}}, {{project.muted}} og {{project.rule}} fra Binder.

Åpne **Kant og aksent** for å redigere kantlinjen og aksentstripen sammen. Velg solid, dashed eller dotted for border style og left, right, top eller bottom for accent side. Faste bredder tar plass. auto tegner bak innholdet. none fjerner fargen. ink: auto gjenoppretter automatisk kontrast.

```folio
Box
  fill: none
  ink: auto
  pad: auto
  radius: 0
  border: none
  border width: auto
  accent: none
  accent width: auto

Plain edges
```

## Figurer og tekst

Velg rectangle, circle, ellipse, triangle, diamond, arrow eller star. Positiv rotasjon er med klokken. text rotation dreier teksten i tillegg. Bruk upright for å holde teksten vannrett eller 0 for å følge figuren.

```folio
Row
  Box
    shape: arrow
    rotation: -15
    text rotation: upright
    fill: teal

    Go

  Box
    shape: star
    fill: gold
    text rotation: 15

    Win

End Row
```

Velg horizontal eller vertical for text direction. **Innhold → Tekstretning → Loddrett** setter bokstavene under hverandre og lar begge rotasjonsvalgene stå uendret. Automatisk innvendig marg er 2 mm for figurer og roterte tekster og 0 for vanlige rektangler.

```folio
Box
  text direction: vertical
  fill: sand
  pad: 4

Linje Layout
```

## Lokale bilder

Bruk ett PNG-, JPEG- eller WebP-bilde på opptil 32 MB per Box. Lagre dokumentet først. Oppgi en relativ sti til samme mappe eller en undermappe. Symbolske lenker, overordnede mapper og nettadresser støttes ikke. contain viser hele bildet og cover beskjærer det. image height kan være auto.

Bruk `image alt`, `image decorative`, `image height` og `fit` bare i en Box der du har angitt en bildefil. Fjern alle bildeinnstillingene før du gjør boksen om til en vannrett linje.

```folio
Box
  image: photos/Pier.jpg
  image alt: Two fishing boats moored at the end of the pier
  image height: 42
  fit: cover
  align: center

The east pier
```

Skriv en beskrivelse på én linje på dokumentets språk med image alt. Bruk image decorative: yes bare når bildet ikke tilfører informasjon. Velg én av egenskapene i den aktuelle boksen. Utelat begge hvis du vil vente med valget. Eldre utgaver kan melde at egenskapene er ukjente.

```folio
Box
  image: photos/Texture.png
  image decorative: yes
  image height: 15
```

## Vannrette linjer

Bruk en tom Box alene eller i Layers. Velg solid, dashed eller dotted for line style. fill angir farge og height tykkelse i mm. Automatisk høyde er 0,5 mm. Automatisk bredde fyller plassen mellom margene eller hele laggruppen.

```folio
Box
  height: 0.5
  width: auto
  fill: black
  line style: solid
End Box
```

```folio
Box
  line style: dashed
  fill: teal
  size: auto, 1
End Box

Box
  line style: dotted
  fill: navy
  size: , 0.75
End Box
```

## Plassering og størrelse

Automatisk plassering følger forrige gruppe. Angi margin og space på Defaults, Row, Layers eller en frittstående Box. Bruk at, x og y bare på Row, Layers eller en frittstående Box. Mål fra øvre venstre hjørne.

```folio
Box
  at: 18, 24
  size: 90, 36

Fixed position and size
```

Angi bredde og deretter høyde for size. Bruk auto i ett eller begge felt, eller la ett felt stå tomt. Et tomt felt gir automatisk størrelse selv om Defaults angir en fast størrelse. På en rad gir automatisk bredde én andel.

```folio
Box
  size: auto, 50
  fill: mist

Full width and 50 mm high

End Box

Box
  size: 80, auto

Fixed width and flexible height

End Box
```

Kortformene er size: , 50 og size: 80, . Separate felt for width og height påvirker bare én dimensjon. Med fast høyde får du varsel hvis teksten ikke får plass.

```folio
Box
  x: 18
  y: 24
  width: 90
  height: auto

Flexible height
```

## Markdown

Bruk en tom linje for nytt avsnitt. To mellomrom sist på linjen gir linjeskift. Rykk et oppsettsord inn ett mellomrom for å bruke det som vanlig tekst. Bruk fire ekstra mellomrom eller tre tilder eller gravistegn rundt kodeblokker.

```folio
# Heading 1
## Heading 2
### Heading 3
#### Heading 4
##### Heading 5
###### Heading 6

**Bold** and *italic* and ***both***
Use `inline code` in a sentence.

- First bullet
- Second bullet

1. First step
2. Second step

~~~
Box
  fill: navy
~~~
```

## Eldre dokumenter

Du kan fortsatt skrive en frittstående boks på én linje. Angi x, y, bredde og høyde, deretter eventuelt par med egenskaper og verdier på ett ord.

```folio
Box at 18 24 size 90 36 fill mist pad 4
A fixed box
```

## Vektorgrafikk

Definer grafikken én gang i Style. Hver Box som bruker stilen er en egen forekomst som kan flyttes og skaleres.

```folio
Style Ridge
  gradient: navy teal
  path: mint M 0 90 L 45 15 L 100 90 Z; gold M 0 90 C 30 80 60 20 100 90 L 100 100 L 0 100 Z

Box Ridge
  size: 150, 55
  repeat: 3, 1

Box Ridge
  size: 55, 55
  shape: circle
  rotation: 15
```

gradient bruker to farger fra venstre mot høyre. path tar én eller flere fylte figurer skilt med semikolon. Start hver figur med en farge. Koordinatene går fra 0 til 100 relativt til boksen fra øvre venstre hjørne. M flytter til et punkt, L tegner en linje og C tegner en kubisk Bézier-kurve med to kontrollpunkter og et sluttpunkt. Z lukker figuren. repeat gjentar banene i 1 til 32 kolonner og rader.

## PDF-metadata

Disse valgfrie feltene hører til i Defaults. Skriv inn teksten uten anførselstegn. Velg en eller nb som språk. Uten egne valg brukes dokumentnavnet og visningsspråket.

```folio
Defaults
  pdf title: Winter in Tromsø
  pdf author: Liv Berg
  pdf organization: Nord
  pdf subject: Field notes
  pdf keywords: winter, snow
  pdf copyright: © 2026 Nord
  pdf number: FN-07
  pdf revision: 2
  pdf language: en

# Winter in Tromsø
```

Skriv én verdi per linje. En revisjon som `pdf revision: R2` er uavhengig av teksten som vises i boksene. Velg `pdf language: nb` for en norsk PDF selv med engelske menyer. Lagre den redigerbare filen separat fra eksporterte kopier.
