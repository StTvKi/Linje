# Linje på Windows · omtest 27. desember 2026

Omtesten gjelder `fix/windows-compatibility` fra `develop` på `b1b8ee4`. Alle fire programmene ble bygget fra kildekoden på branchen med Cargo i utviklingsprofil på Windows 11 x64. Den første rapporten gjaldt en kildekopi uten kjent Git-revisjon og eldre programfiler.

## Funn fra første kjøring

| Funn | Resultat av omtesten |
|---|---|
| Writer endret bokstavelig `\[^n1]` ved omdøping | Rettelsen i `54d6da6` var allerede med i develop. Testen `note_pencil_renames_references_and_placement_in_one_undo` kontrollerer aktive referanser, kode, bokstavelig tekst, noteplassering, angre og gjør om. |
| Binder manglet Chapter.md i `dependencies.affected` | Windows kan gi samme fil ulikt stiprefiks i MCP og Markdown. Binder bruker MCPs stikontroll før sammenligning. Full MCP-test fant bare Chapter.md da kapittelet brukte utdaterte Bars.png. Listen ble tom igjen da referansen ble fjernet. |
| Testen fant ikke historikken | Testen fant `job-*/closed` i `%LOCALAPPDATA%\Ark\Linje Studio\History` i det isolerte testmiljøet. Ingen brukerdata er flyttet. |
| WinError 32 skjulte testfeil | En fremprovosert feil etter oppstart av Binder lot den opprinnelige feilen nå frem. Underprosessen var avsluttet og den midlertidige mappen slettet. |
| Tilgang nektet ved pakking | `Get-RustLicenseFiles` i Bygg.ps1 fikk tilgang nektet i sandkassen. Utenfor sandkassen kunne samme bruker lese COPYRIGHT-library.html og alle 12 lisensfilene. Ingen rettigheter ble endret. |

## Kontroller

| Cargo, hovedkjøring | Bestått | Feil | Ignorert |
|---|---:|---:|---:|
| ark-core | 16 | 0 | 0 |
| ark-desktop | 280 | 0 | 5 |
| Binder | 184 | 0 | 3 |
| Layout | 227 | 0 | 0 |
| Solve | 36 | 0 | 1 |
| Writer | 121 | 0 | 3 |
| **Totalt** | **864** | **0** | **12** |

Første kjøring hadde 862 bestått og én feil. Nå består fotnotetesten både isolert og i hovedkjøringen, og ark-desktop har én ekstra bestått test. Layouts underprosess er telt bare én gang.

Kort og full MCP-test bestod med de nybygde programmene i `target/debug`. Alle fire avsluttet med kode 0 og lagret PNG med mellomrom og Ø i filnavnet ved oppstart med `--screenshot`. PowerShell erstattet først Ø med et ugyldig tegn i testkommandoen. Omtesten brukte Unicode-verdien direkte i Python.

Binders språk- og datotest bestod separat. Den endrer språk for hele prosessen og er blant de 12 ignorerte i tabellen. Samlet bestod **865 av 876 tester**. De øvrige 11 ble ikke kjørt.

Alle 28 genererte DOCX-filer bestod strukturkontrollen. Dokumentasjon (5), revisjonsskript (4), utgivelsesverktøy (2), formatering og Clippy med advarsler som feil bestod.

## Slik gjentas kontrollene

Kjør fra prosjektroten i PowerShell med Rust og Python på PATH.

```powershell
$env:ARK_DOCX_SAMPLES = (New-Item -ItemType Directory -Path (Join-Path $env:TEMP ([guid]::NewGuid().ToString()))).FullName
cargo build --locked --workspace --all-features
cargo test --locked --workspace --all-features --no-fail-fast
cargo test --locked --all-features -p linje-binder language_and_date_formats -- --ignored
cargo clippy --locked --workspace --all-features --all-targets -- -D warnings
cargo fmt --all -- --check
rustfmt --edition 2024 --check packaging/notices.rs packaging/release.rs
rustc --edition=2024 --test packaging/release.rs -o target/check.exe
.\target\check.exe
python -X utf8 -B packaging/test_documentation.py
python -X utf8 -B packaging/test_audit.py
python -X utf8 -B packaging/test_docx.py $env:ARK_DOCX_SAMPLES
python -X utf8 -B packaging/test_mcp.py --smoke target/debug
python -X utf8 -B packaging/test_mcp.py target/debug
```

macOS, ferdige utgivelsespakker, installasjon, interaktiv bruk, utskrift og visning i Word er ikke verifisert. MCP-delen som krever installerte følgeprogrammer, kjøres bare uten argument for binærmappe. Selve avhengighetsrevisjonen er ikke kjørt.
