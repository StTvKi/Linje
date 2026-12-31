# Hurtigguide for Markdown

Kopier et eksempel til Linje Writer og velg **Delt** for å se resultatet på siden.

## Overskrifter og avsnitt

Bruk én til seks firkanter etterfulgt av mellomrom. Skill avsnitt med en tom linje. To mellomrom før linjeskift gir nytt linjeskift i samme avsnitt.

```text
# Tittel
## Del
### Underavsnitt

**Fet** og *kursiv* med `kode`.
~~Gjennomstreket~~
```

Slå på **Nummerer overskrifter** under **Oppsett og eksport → Dokumentstil**. Avslutt en overskrift med `{-}` for å hoppe over den i nummereringen. Underoverskriftene telles fortsatt. Bruk `{-toc}` for å utelate én overskrift fra innholdsfortegnelsene. Du kan bruke begge i valgfri rekkefølge. Overskriften beholdes i **Oversikt** og PDF-bokmerkene.

```text
# Forord {-}
# Innledning
## Notater {-toc}
# Referanser {-} {-toc}
```

## Lister, sitater og merknader

```text
- Første punkt
- Andre punkt
  - Underpunkt

1. Start
2. Fullfør

- [x] Utført
- [ ] Gjenstår

> Sitat

> [!TIP]
> Et nyttig råd.
```

Bruk `[!NOTE]`, `[!TIP]`, `[!IMPORTANT]`, `[!WARNING]` eller `[!CAUTION]` på en egen sitatlinje. **Oppsett og eksport → Avanserte innstillinger → Dokumentspråk** styrer tittelen i forhåndsvisning og PDF. Dokumentstilen bestemmer hvor avrundet hjørnene er.

## Lenker, bilder, fotnoter og sluttnoter

```text
[Les mer](https://example.org)
[Resultater i samme dokument](#resultater)
[Utvalg i et annet Binder-kapittel](Metode.md#utvalg)
![Ferga legger til ved brygga {width=240}](bilder/ferge.png)

*Figur 1. Første ankomst ved daggry.*

![](bilder/skille.png)

En opplysning[^kilde]. En forklaring[^mer].

[^kilde]: Kilden til opplysningen.
[^mer]: Mer om **bakgrunnen**.
```

Bruk en overskrift som `## Resultater` som lenkemål. I en Binder-bok må målkapitlet være med. Flytt bildemappen sammen med Markdown-filen. Teksten i hakeparentesene er alternativ tekst. Uten egen bildetekst viser Linje Writer også beskrivelsen under bildet. Tomme hakeparenteser markerer dekor. **Bilder** lagrer maksimal bredde i punkter og bildetekst i anførselstegn, som i `![Ferga {width=240}](bilder/ferge.png "Figur 1. Ankomst")`.

**Noter** lager korte navn som `[^n1]`. Rediger noteteksten etter kolon. For å gi noten nytt navn setter du markøren i henvisningen eller definisjonen og klikker på blyanten på **Noter**. Skriv **Notenavn** uten klammer og velg **Oppdater**. Writer oppdaterer alle henvisningene og beholder plasseringen.

Skriv `\[^n1]` eller bruk kode for å vise `[^n1]` som vanlig tekst. Eksemplene blir stående når du gir noten nytt navn. Med to omvendte skråstreker gir `\\[^n1]` én synlig skråstrek etterfulgt av en aktiv henvisning.

Sett markøren i `[^mer]`, klikk på **Noter** og velg **Plassering → Dokumentslutt** og deretter **Oppdater** for å kombinere fotnoter og sluttnoter.

Med fortløpende nummerering og fotnoter nederst på siden som standard viser eksempelet nå **1** og **i**. Flytt en henvisning og se hvordan forhåndsvisningen oppdateres. En overskrift som `# Resultater` starter et nytt kapittel for kapittelnoter.

## Tabeller med beregninger

```text
| Vare | Antall | Pris | Sum |
| --- | ---: | ---: | ---: |
| Linje | 5 | 10 | =B1*C1 |
| Kort | 3 | 20 | =B2*C2 |
| Totalt | | | =SUM(D1:D2) |
```

Kolon til venstre, høyre eller på begge sider av bindestrekene styrer justeringen. Skriv en omvendt skråstrek foran loddrett strek i en celle.

## Formler og diagrammer

Velg **Matematikk → Brøk**, skriv `x+2`, trykk Tab og skriv `3`. Kontroller forhåndsvisningen og velg **Sett inn formel**. Writer legger til dollartegnene. Velg **Kilde** for å redigere uttrykket direkte. For å flytte en eksisterende formel åpner du den igjen, velger **I tekst** eller **Egen linje** og klikker på **Oppdater formel**. Sett markøren i en formel eller et diagram og klikk på verktøyet med blyanten for å åpne det igjen.

```text
Hastigheten er $v = s/t$.

$$ \dfrac{\alpha+2}{\sqrt[3]{9}} $$

$$ \left(\frac{a+b}{c+d}\right)^2 $$

$$ \lim_{x\to 0}\frac{\sin x}{x}=1 $$

$$
\frac{a}{b} + \sqrt{x}
$$
```

Kopier hele eksemplet, inkludert linjene med tre gravistegn. Bruk et språknavn i stedet for mermaid for å vise kode.

````text
```mermaid
flowchart TD
A([Start]) --> B([Slutt])
```
````

Bruk `A([Start])` for et endepunkt, `B[Trinn]` for et rektangel, `C(Avrundet)` for avrundede hjørner, `D{Klar?}` for en beslutning og `E((1))` for en sirkel. Velg `-->` for en vanlig pil, `==>` for en tykk pil, `-.->` for en stiplet pil eller `---` for en linje.

Linje lagrer linjeføringen i en Mermaid-kommentar på linjen etter `flowchart` eller `graph`. Bruk `%% linje:routing rounded` for avrundede hjørner eller `%% linje:routing curved` for buer. Uten kommentaren får koblingene rette vinkler.

I et sekvensdiagram gir `actor` en strekmann med navnet under. `participant` plasserer navnet i en boks. Bruk `as` for å gi en kort ID et visningsnavn. Legg til `autonumber` for å nummerere meldingene.

````text
```mermaid
sequenceDiagram
actor L as Leser
participant W as Linje Writer
L->>W: Åpne et dokument
```
````

Linje Writer støtter også pie og gantt. Velg **Diagrammer → Sektordiagram** og skriv kategorier og verdier. Under **Visuell** oppdateres forhåndsvisningen mens du skriver. **Kilde** viser Mermaid uten kodegjerder. Datoformatet i en Gantt-kilde bestemmes av dateFormat.

### Linje- og stolpediagrammer

Velg **Diagrammer → Linje og stolpe** for å bruke rutenettet, eller skriv `xychart` eller `xychart-beta` i kilden. Dokumentstilen bestemmer fargene og formen på punktene. Tittelen på Y-aksen står ved verdiskalaen. Legg til `horizontal` etter diagramtypen for liggende stolper. Bruk opptil seks serier med 1–64 tall i hver serie. Hver serie må ha ett tall per kategori. Skriv desimaltall med punktum i Mermaid. Serienavn er valgfrie og vises i tegnforklaringen.

````text
```mermaid
xychart
    title "Månedlig salg"
    x-axis "Måned" ["Jan", "Feb", "Mar"]
    y-axis "Antall" 0 --> 60
    bar "Salg" [35, 58, 42]
    line "Mål" [40, 45, 50]
```
````

Utelat grensene for Y-aksen for automatisk skalering. Et tallintervall som `x-axis 0 --> 12` fordeler punktene jevnt. Rediger slike intervaller under **Kilde**. Velg **Lag diagram fra tabell…** for å koble diagrammet til tabellen rett over.

Til eksempelet over kan du bruke en tabell med overskriftene `Måned`, `Salg` og `Mål`. Sett `%% linje:table A B,C *` på en egen linje etter `xychart`. A gir kategorier, B og C gir seriene i rekkefølge, og `*` tar med alle dataradene. Bruk `2:3` for bare rad 2 og 3, eller `-` i stedet for A for å bruke radnumre. Bruk kolonneoverskriftene som navn på kategoriaksen og seriene. Behold de vanlige Mermaid-listene slik at andre programmer kan vise diagrammet. **Fast kopi** fjerner koblingen.

## Tittelsider og innhold

Gi hver tittelside og liste en egen linje. Klikk på linjen og deretter på blyanten på **Tittelside** eller **Innhold**. Bruk sideskift rundt listen for å gi den egen side. Gjenta samme tittelnummer for å bruke siden flere steder. Vanlig Markdown tar med to overskriftsnivåer som standard. Bruk `<!-- linje:contents 6 -->` for alle seks.

```text
<!-- linje:title 1 -->

<!-- linje:contents -->

<!-- linje:title 2 -->

<!-- linje:contents local -->
```

## Bokstavavstand

Sett kommentaren rett over ett avsnitt eller én overskrift, med høyst én tom linje imellom. Verdien erstatter dokumentets innstilling for denne teksten. Bruk −2 % til 3 % for avsnitt eller −5 % til 12 % for overskrifter, i trinn på 0,1 %. Fjern kommentaren for å følge dokumentet igjen.

```text
<!-- linje:tracking -0.5% -->

Dette avsnittet har litt tettere bokstaver.
```

## Sideskift

Skriv `# Kapitteltittel` og velg **Avanserte innstillinger → Paginering → Sideskift før overskrift 1** for kapitler. Writer lagrer `layout.heading1_break` som `prefer` eller `always` i dokumentinnstillingene. **Automatisk** trenger ingen innstilling.

Sett inn et manuelt sideskift slik

```text
<!-- linje:pagebreak -->
```
