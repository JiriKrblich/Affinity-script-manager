# Script Manager for Affinity · plán přechodu na Tauri 2 a Rust

Výchozí stav je commit `c53c18d` na větvi `v2.0.0_tauri`. Pořadí níže počítá se zachováním funkcí i vzhledu aplikace. První milník je funkční cesta od otevření místního skriptu přes úpravu po spuštění v Affinity. Referenční verze Electronu je dostupná v historii Gitu.

## Stav po přechodu na Tauri

### Kontrola běhu a náhledu přes MCP

Prošlo všech 35 testů `asm-affinity` včetně živého čtení zdroje a náhledu aktivního dokumentu na macOS. Test `run_then_preview_never_installs_or_replays_the_user_script` kontroluje i argumenty volání, přenos identifikátoru relace do `render_spread` a index první dvojstrany. Při výpadku renderu se skript neopakuje. Bez dokumentu se render přeskočí. Zápis při instalaci se ověřuje na simulovaném serveru. Živé stažení a export pokrývá `live_download_and_export`, konzolový výstup po úpravě skriptu ověřil `edit_save_run_preview_reopen`.

### Viditelnost kategorií přes MCP (#40)

V Affinity 3.3.4.5118 na macOS zpřístupnilo MCP pouze první kategorii. Po oříznutí okrajových mezer odpovídalo všech 118 názvů z kategorie `Scripts`. Z 24 skriptů v kategorii `Examples` se nezobrazil žádný. Ani přímé čtení podle názvu s příponou `.js` a bez ní žádný z těchto skriptů nenašlo. Kontrola proběhla bez zápisu do knihovny.

Chybějící položka proto zůstává neověřená. Před ruční instalací je potřeba zkontrolovat i další kategorie v panelu Scripts. Přímý dotaz pomáhá s variantami názvu v první kategorii, další kategorie nezpřístupní.

### Kontrola přejmenovaných skriptů po sestavení balíčků (#40)

Ruční ověření a instalace sdílejí kontrolu titulku a názvu souboru s příponou i bez ní. Stejný dotaz se neposílá dvakrát. Další varianta se zkusí jen po odpovědi `Script not found`. Kladná shoda zabrání zápisu a jiná chyba instalaci přeruší. Automatický zápis zůstává vypnutý.

Před opravou test `hidden_filename_blocks_install_after_metadata_rename` zachytil pokus o zápis na testovacím serveru. Po opravě prošlo 244 testů, Clippy pro nativní kód i WASM a sestavení Trunk. Živý test v Affinity 3.3.4.5118 po nenalezeném umělém titulku přečetl skript pod známým názvem bez zápisu. Opravu obsahují lokální balíčky revize `d015aa4`.

### Lokální sestavení z revize `9e5fd8e`

- macOS ARM64, x64 a Universal. Kontrola obrazu, místního podpisu, spuštění a převzetí skriptů i samostatných předvoleb. Intel běžel přes Rosettu. Developer ID a notarizace zůstávají otevřené.
- Linux ARM64. Na Ubuntu 24.04 prošel test AppImage při rozbalení a přes FUSE. Ověřen editor, přetažení souborů, motivy, opětovné připojení MCP v izolované síti, obnova pěti obrazovek a automatická migrace.
- Linux x64. Lokální křížový překlad Rustu pro GNU s knihovnami Ubuntu 24.04 x64. Experimentální AppImage vychází z rozložení AppDir pro ARM64 s nahrazenými binárkami, relativními cestami procesů WebKitu a runtime x86_64. Po rozbalení prošla kontrola architektury všech 205 ELF souborů. QEMU 10.2.1 spustilo obraz v režimu rozbalení, otevřelo editor a ověřilo obnovu pěti obrazovek, zachování nastavení a import skriptů po restartu. Nativní x64 a FUSE pro x64 dosud neověřeny. Pro standardní sestavení použít nativní linuxový runner.
- WebKitGTK na obou architekturách hlásil v Xvfb nedostupné DRI3 a prvek GStreamer appsink. Testy neověřují přehrávání médií.
- Windows x64 a ARM64. Křížový překlad na Linuxu, rozbalení NSIS, ověření PE architektury programu i WebView2Loader.dll. DLL se shodují s výstupem sestavení a v EXE se liší pouze tři bajty značky NSIS. Zavaděč ARM64 byl přibalen postupem ze `scripts/windows-arm64-cross.sh`. Nativní instalace, běh a podepisování ve Windows zůstávají otevřené.

| Soubor | SHA-256 |
| --- | --- |
| `Script-Manager-2.0.0-alpha.1-Linux-arm64.AppImage` | `165fce5d9f836756821a3c421b1f5f73ed7e9aa25f28dad6e588b4ff134520df` |
| `Script-Manager-2.0.0-alpha.1-Linux-x64.AppImage` | `0a70b88ab0f423374fed2e5c8c9377e03d2c9beb8547adb4a02ed2fcb68787a0` |
| `Script-Manager-2.0.0-alpha.1-Windows-arm64.exe` | `b413566858b8e9bc5b341ac10eb796320ff9a666269b521e2778a149f6d8805d` |
| `Script-Manager-2.0.0-alpha.1-Windows-x64.exe` | `576ecda853854bd1ea707b2b0196e7be58f3c906a4b9781ca753d8809a6215cd` |
| `Script-Manager-2.0.0-alpha.1-macOS-arm64.dmg` | `e2199a7a5bc91156bf71b03f849db5186dedfc1c13cfc4bb60eadd232940fbf7` |
| `Script-Manager-2.0.0-alpha.1-macOS-universal.dmg` | `86beb74381dfb740ca83a9376627df5ce618c7887dac47dcf9c11278fcc639c3` |
| `Script-Manager-2.0.0-alpha.1-macOS-x64.dmg` | `51149a87774c32f7b07590180a246cb59b3fecd7b38a24a3b56e98f00e3741b1` |

### Předchozí kontrola jediné knihovny

Od revize `b93c0b3` se používá jediný pracovní prostor. Při prvním spuštění Rust automaticky převezme jednu knihovnu, včetně nastavení složek. Bez lokálních skriptů a složek má přednost zdroj s oblíbenými položkami či přidanými repozitáři před samotnými předvolbami. Starší výběr se zachová. Ruční přepínání v UI i IPC bylo odstraněno. Popisy přepínání níže platí pro historické verze.

Univerzální sestavení pro macOS má 42,97 MiB a DMG 19,61 MiB. Na ARM64 a x86_64 přes Rosettu se ověřilo spuštění, automatický import skriptů i samostatné převzetí předvoleb bez místních skriptů. Na dočasné kopii prošla aktualizace z Electronu 1.4.2 a návrat zpět. Prošlo 243 testů, formátování a Clippy. Nové scénáře pro Linux a Windows zatím nebyly spuštěny. SHA-256 univerzálního DMG je `86beb74381dfb740ca83a9376627df5ce618c7887dac47dcf9c11278fcc639c3`.

Aplikace a testy používají Rust, rozhraní Leptos a WASM. CI kontroluje celý checkout včetně zákazu zdrojových souborů JS a manifestů npm. Generovaný zavaděč WASM a tři dotazy spouštěné uvnitř Affinity zůstávají výjimkami. Kód pro převzetí dat ze starší instalace je součástí Rustu.

Na macOS byl při skutečném restartu Affinity ověřen výpadek spojení a opětovné připojení stejného klienta přes IPv6. Před restartem i po něm odpovídalo všech 118 názvů a po restartu šel přečíst zdroj. IPv4 pokrývá testovací server. Automatický přepis podle názvu zůstává vypnutý kvůli nejednoznačnosti kategorií (#40).

Čistý export indexu Gitu bez Node a npm prošel kontrolou formátování, oběma kontrolami Clippy s odmítnutím varování a všemi 242 testy včetně integračních. Z DMG pro Intel se přes Rosettu spustila aplikace s automaticky převzatým profilem Electronu 1.4.2 a prošel i návrat k původní aplikaci. Nativní Windows a notarizace zůstávají otevřené.

Níže uvedené záznamy jsou chronologické. Starší mezivýsledky popisují stav v době jednotlivých testů.

## Co znamená „bez JavaScriptu“

- Aplikační logika, UI i testy budou psané v Rustu. Navrhuji Tauri 2, Leptos v režimu CSR, WebAssembly a Trunk. Vývoj a sestavení poběží přes Cargo bez npm, Node.js, Electronu a JS editoru. CSS, SVG, překlady JSON a minimální HTML zůstanou.
- Standardní WebView varianta používá generovaný JavaScript pro načtení WASM a komunikaci s Tauri. Pokud podmínka zahrnuje i nulový JS v distribuovaném rozhraní, zastavit se u kroku 1 a vyhodnotit nativní Rust UI mimo standardní WebView Tauri. Pouhé přepsání backendu ani ruční přesunutí JS do řetězců podmínku nesplní.
- Uživatelské skripty zůstávají JavaScriptem pro Affinity. Manager je čte a předává jako data. Dnes i tři interní dotazy přes `execute_script` zjišťují verzi Affinity, oprávnění a UUID dokumentu. Ověřit přímé alternativy MCP. Kde chybí, evidovat tyto dotazy jako výjimku protokolu, oddělit je a nikdy je nevyhodnocovat ve WebView.
- Odkazy pro první prototyp jsou [Tauri a Leptos](https://v2.tauri.app/start/frontend/leptos/), [architektura Tauri](https://v2.tauri.app/concept/architecture/) a [konfigurace oken](https://v2.tauri.app/reference/config/).

## 0. Zafixovat výchozí chování

- [x] Inventura sledovaných souborů. 12 aplikačních JS souborů, 8 testovacích souborů, 58 příchozích IPC kanálů, 4 odchozí události a 8 jazyků. Výchozí `node --test` prošel 21/21.
- [x] Spustit referenci přes `npm run start`. Uložit snímky všech obrazovek v obou motivech při 960 × 640 a 1320 × 860. Změřit na stejném stroji čas do použitelné knihovny, přepnutí záložek, paměť včetně podprocesů a velikost balíčku. Oddělit studený a teplý start.
- [x] Připravit anonymní testovací profil, archiv jednotlivého skriptu i kolekce, offline odpovědi katalogu a MCP, duplicitní názvy a změny souborů. Žádné zápisy do živé knihovny při automatických testech.
- [x] Ke každé položce v příloze zaznamenat vstupy, úspěch, chyby a vedlejší účinky podle `preload.js` a `main.js`. Stávající testy převádět se službou, kterou pokrývají.

## 1. Ověřit proveditelnost před přepisem

- [x] Založit Cargo workspace. `core` pro pravidla a datové typy, `src-tauri` pro systémové operace a příkazy, `ui` pro Leptos. Sdílet serializovatelné typy bez vazby na OS. Ověřit `cargo tauri dev` i sestavení na čistém stroji bez Node.
- [ ] V jednom okně vykreslit horní lištu, seznam, vlastní dialog a detail s původním CSS. Ověřit Tauri příkaz i událost z Rustu, přetahování okna na macOS, průhlednost, klávesnici a drag & drop na všech třech OS. Ověřit provoz bez ručně psaného JS.
- [x] Otestovat Rust klienta proti skutečnému Affinity. Vyžadovat původní MCP přes SSE na `http://[::1]:6767/sse` a `http://127.0.0.1:6767/sse`. Zkusit seznam, čtení, neškodný běh, náhled a restart Affinity. Pokud knihovna zvládá jen Streamable HTTP, ověřit vlastní SSE adaptér před další prací.
- [x] Ověřit náhradu Ace. Vyzkoušet vstupní textovou plochu a synchronizovanou vrstvu zvýraznění v Rustu/WASM. Otestovat dlouhý soubor, Unicode, IME, označení, schránku, undo/redo, odsazení, zalamování, scroll, hledání a Cmd/Ctrl+S. Zaznamenat rozdíly oproti Ace.
- [ ] Sestavit testovací DMG, NSIS a AppImage. Ověřit závislosti WebView, dostupnost WASM a editoru offline. Zapsat rozhodnutí o výjimkách JS a výsledky prototypů. Při nefunkčním MCP nebo editoru nejdřív vyřešit blokátor.

## 2. Data, oprávnění a nastavení

- [x] Zavést typované příkazy a chyby, omezené Tauri capabilities a CSP. WebView dostane jen potřebné operace. Ověřovat cesty v Rustu včetně symlinků, omezit externí URL a zakázat spouštění vzdáleného obsahu v okně aplikace.
- [ ] Zjistit skutečný Electron `userData` pro každý OS. Migrovat `config.json`, `MyScripts`, `docs_versions` a `sdk_docs_snapshot.json`. Vlastní a sledované adresáře pouze odkázat. Zachovat repozitáře, oblíbené včetně starších klíčů, sidebar, jazyk a odsazení.
- [x] Vyřešit oddělené úložiště Electronu. Ještě před přechodem připravit export `workspace.*` a starého `sidebar-collapsed` z původní aplikace do verzovaného JSON. Otestovat i přímý přechod bez exportu a oznámit, které vizuální preference se obnovit nepodařilo.
- [x] Záloha, validace, atomický zápis, značka úspěšné migrace a návrat k původnímu profilu. Testovat dvojí spuštění, přerušenou migraci, chybějící disk a poškozený JSON. Dvě verze nesmějí současně synchronizovat stejnou složku.
  - Volba profilu patří běžící instanci. `active-profile.json` určuje profil pro další start. Na macOS test `second_process_cannot_redirect_an_open_editor` spustil druhý proces, který změnil volbu. První uložil změnu do svého souboru, stejně pojmenovaný skript druhého profilu zůstal původní. Při selhání zápisu volby po dokončení kopie zůstal aktivní původní profil. Po restartu bylo možné zvolit již dokončenou kopii bez opakovaného importu.
  - Na macOS prošlo 231 nativních testů včetně importu z obou místních profilů, zálohy po bajtech, přerušení procesu před zveřejněním, návratu disku a odmítnutí poškozených dat. Na Ubuntu ARM64 prošlo 23 testů profilů a ochrany před souběhem s Electronem. WebKitGTK ověřil obnovu po chybě JSON, přechod z Electronu, restart, změnu volby na disku za běhu, uložení stavu sidebaru i obsah editoru ve správném profilu a návrat k výchozímu profilu. Ověření umístění dat Electronu na Windows je součástí samostatného bodu výše.
  - Na macOS s rozbaleným Electronem z dist/mac-arm64, dočasným user-data-dir a zakázanou sítí držel Chromium zámek Local Storage. Rust v jiném procesu odmítl zápis i přípravu odeslání existujícího skriptu, rozpoznal sledovanou složku a nechal nesdílený adresář dostupný. Po ukončení procesu se zámek uvolnil. Síťový proces Electronu hlásil chyby sandboxu, jeho UI ani spojení s Affinity tento test neověřuje.
- [x] Přenést `language.js`, všech 8 slovníků, náhradní angličtinu a kontrolu parametrů překladů. Ověřit tmavý výchozí motiv a Liquid Glass zapnutý ve výchozím stavu jen na macOS.

## 3. Místní knihovna a import

- [x] Přepsat `script-index.js`, parsování hlaviček, názvy, verze, hledání duplicit, čtení, ukládání, přejmenování, mazání a export. Cachovat jen metadata. Pro editaci, instalaci a běh vždy načíst aktuální obsah.
- [x] Přenést výběr a otevření složek, plán přesunu, řešení každého konfliktu, návrat po chybě, výchozí adresář a sledované složky. Otestovat přesun mezi disky i neúplný přesun.
- [x] Přepsat `affinity-import.js` s kontrolou formátu, tabulky #FT4 a Zstandard. Limity 16 MiB vstup, 32 MiB výstup a 1 000 skriptů. Zachovat pořadí, názvy a popisy. Odmítnout moduly, poškozené soubory a nepodporované formáty.
- [x] Připojit dialog i přetažení více souborů `.js`, `.afscript`, `.afscripts`, výběr z kolekce, přeskočení existujících souborů a souhrn výsledků. Nejprve ověřit čistě lokální režim bez Affinity. Originály musí zůstat beze změn.

## 4. Affinity a první kompletní pracovní postup

- [x] Dokončit MCP klienta se sdílenou relací, timeouty, obnovou spojení a rozlišením chyb transportu a nástroje. Po nejistém výsledku automaticky neopakovat zápis ani spuštění. Testovat výpadek před odesláním i po něm.
- [x] Pokrýt seznam, čtení metadat a kódu, stažení, export, instalaci, běh bez instalace, konzoli a `render_spread`. Ošetřit chybějící dokument. Nevyvozovat z neúplného seznamu, že lze bezpečně znovu instalovat.
  - Těsně před odesláním `save_script_to_library` se po získání spojení znovu ověří cesta knihovny, registrace sledované složky, souběh s Electronem a obsah souboru. Platí také pro import, Community a historii verzí. Test `installation_rechecks_local_source_after_remote_lookup` simuluje úpravu po dotazu na vzdálenou knihovnu a kontroluje nulový počet zápisů i další čtení přes stejnou relaci. Kontrola nemůže odvolat požadavek již odeslaný do Affinity.
- [x] Přenést stav Affinity, verzi serveru, latenci, historii kontrol, oprávnění, kořenové složky a přístup k ploše. Odlišit oprávnění MCP od oprávnění uložených skriptů.
- [ ] Až poté zapnout sledování souborů. Sloučit opakované události, potlačit vlastní zápisy a zastavit staré watchery při změně složky. Automaticky posílat jen jednoznačně identifikované již instalované skripty. Ověřit, že uložení nové položky nic neinstaluje.
  - Test `same_stamp_body_edit_invalidates_review_but_touch_is_not_an_edit` ověřuje změnu těla při stejné velikosti i čase a odmítnutí zastaralého výběru. Při prvním načtení a po invalidaci index čte celý soubor pro SHA-256. Samotná změna času se za úpravu nepovažuje.
  - WebKitGTK v izolovaném Linuxu (`check_disk_comparisons`, ASM_TEST_DROP=1 a ASM_TEST_RECONNECT=1) ověřil dvě změny obsahu při stejné velikosti i čase, po každé jedno čtení z testovacího MCP. Přidání souboru, změna času ani zápis vedlejšího souboru další čtení nevyvolaly. Žádné automatické volání `save_script_to_library`. Obnovení knihovny Affinity výsledky porovnání zneplatní.
- [x] Propojit editor s knihovnou. Nový skript se šablonou, seznam, řazení, hledání, nastavení editoru, reload, ochrana neuložených změn, uložení a běh aktuálního bufferu. Ověřit otevření → úpravu → uložení → běh → náhled → restart.

## 5. Komunita a aktualizace skriptů

- [x] Převést `community-availability.js` a načítání výchozího i vlastních registrů, doporučené položky, obrázky, metadata, cachování, chyby jednotlivých zdrojů a obnovu. Zachovat sdílené oblíbené a porovnání verzí.
- [x] Převést `community-distribution.js` a `community-checksums.json`. Zachovat ověření zdroje, cesty, verze a obsahu, stahování přes release asset, povolenou shodnou raw kopii při výpadku a pravidla vlastních registrů. Procházení katalogu a statistiky nesmějí navyšovat stažení.
- [x] Ověřit celkové, týdenní a měsíční statistiky, řazení a nedostupná data na testovacích odpovědích. Zachovat obnovu statistik po 15 minutách. Neměnit komunitní repozitář.
- [x] Přenést stažení, uložení, instalaci i běh bez instalace. Jednotlivé a hromadné aktualizace musí rozlišit selhání stažení, místního zápisu a instalace v Affinity. Zachovat upozornění na ruční odstranění staré instalace, atomické nahrazení a zálohu `.bak`.
- [x] Ověřit posledních 10 revizí, uložení kopie, návrat ke starší verzi a sdílení místního i Affinity skriptu přes připravené GitHub issue a schránku bez tokenu.

## 6. Dokumentace a kompatibilita

- [x] Přepsat `sdk-docs.js` a načítání témat přes MCP. Zachovat průběh, vyhledávání, export Markdownu a poslední úplnou offline kopii i po přerušené aktualizaci. Nahradit Marked bezpečným vykreslením Markdownu v Rustu.
- [x] Přepsat `api-monitor.js`. Ověřit Rust parser JavaScriptu místo Acornu na skutečných JSLib souborech. Porovnat verzované snímky, změny pořadí argumentů a volitelný sken dotčených skriptů bez spouštění jejich obsahu.

## 7. Kontrola celého UI

Komponenty vznikají průběžně s příslušnou službou. Zde projít výslednou aplikaci proti referenci z kroku 0.

- [x] Moje skripty, sledované a pouze v Affinity, oblíbené, aktualizace, komunita, editor, stav Affinity, dokumentace, užitečné odkazy, hlášení problémů a nastavení. Zachovat startovní stránku, sidebar a detaily.
- [x] Hledání uprostřed, filtry v horní liště, řazení, seznam, kompaktní zobrazení a mřížka. Zkontrolovat hvězdičku, oranžovou aktualizaci na konci řádku, náhledy 16:9, carousel, historii, skeletony, chyby a prázdné stavy.
- [ ] Přenést Lucide SVG s licencí, oba motivy, barevné odstíny a volitelný skleněný efekt. Přepínače, barevná tlačítka a detaily zůstanou bez efektu. Prověřit WebKit, WebView2 a WebKitGTK včetně zvětšení, dlouhých překladů, klávesnice, fokusu a dialogů.
- [x] Při rychlém přepínání obrazovek rušit zastaralé požadavky a časovače. Porovnat odezvu s měřením z kroku 0.

## 8. Distribuce a odstranění Electronu

- [x] Přenést kontrolu vydání aplikace z GitHub Releases při startu i ručně, verzi a odkaz na stažení. Ověřit kompatibilitu názvů artefaktů. Jde o samostatný tok vedle aktualizací skriptů.
- [ ] Sladit `build.sh` a dosavadní cíle z `package.json`. Ověřit identifikátor aplikace, ikony, podpis, oprávnění, notarizaci macOS a DMG, Windows NSIS s volbou umístění a Linux AppImage. Ověřit x64, arm64 a univerzální macOS build podle původních cílů. Testovat aktualizaci přes existující instalaci i návrat zpět.
- [ ] Spustit `cargo fmt --check`, Clippy, testy jádra a integrační testy. Dohledat ekvivalent všech 21 původních testů. Projít matici IPC níže, skutečné Affinity na macOS a Windows a offline režim na Linuxu. Zapsat výsledky a známá omezení.
- [x] Teprve po ověření odstranit Electron, preload, původní renderer, JS moduly, JS testy a npm manifesty. Aktualizovat README, build a návody. Z čistého checkoutu bez Node sestavit, nainstalovat a spustit aplikaci. Zkontrolovat obsah balíčku proti schváleným výjimkám JS.

## Příloha · kontrolní seznam IPC

Čísla odkazují na pořadí registrací v původním `main.js`. Položku odškrtnout až po testu odpovídající funkce. Rust může původní kanály slučovat.


- [x] 01 `app-version-sync`
- [x] 02 `get-affinity-health`

- [x] 03 `get-script-folders`
- [x] 04 `open-script-folder`
- [x] 05 `choose-script-folder`
- [x] 06 `plan-script-folder-change`
- [x] 07 `apply-script-folder-change`
- [x] 08 `add-watched-folder`
- [x] 09 `remove-watched-folder`
- [x] 10 `list-watched-scripts`
- [x] 11 `push-watched-script`

- [x] 12 `list-local-scripts`
- [x] 13 `delete-local-script`
- [x] 14 `read-local-script`
- [x] 15 `save-local-script`
- [x] 16 `rename-local-script`
- [x] 17 `decode-affinity`
- [x] 18 `select-file`
- [x] 19 `export-to-disk`

- [x] 20 `push-to-mcp`
- [x] 21 `list-mcp-scripts`
- [x] 22 `execute-script`
- [x] 23 `run-community-script`
- [x] 24 `render-active-preview`
- [x] 25 `save-script`
- [x] 26 `download-from-mcp`
- [x] 27 `build-share-issue`
- [x] 28 `build-share-issue-mcp`
- [x] 29 `read-mcp-metadata`
- [x] 30 `export-mcp-to-disk`

- [x] 31 `get-repos`
- [x] 32 `add-repo`
- [x] 33 `remove-repo`
- [x] 34 `community-statistics`
- [x] 35 `list-community-scripts`
- [x] 36 `list-script-history`
- [x] 37 `save-script-revision`

- [x] 38 `get-favorites`
- [x] 39 `toggle-favorite`
- [x] 40 `get-sidebar-collapsed`
- [x] 41 `set-sidebar-collapsed`
- [x] 42 `get-editor-settings`
- [x] 43 `get-locale`
- [x] 44 `get-app-language`
- [x] 45 `set-app-language`
- [x] 46 `set-editor-settings`

- [x] 47 `download-community-script`
- [x] 48 `save-community-script`
- [x] 49 `open-external-repo`
- [x] 50 `open-url`

- [x] 51 `fetch-docs`
- [x] 52 `read-doc-topic`
- [x] 53 `search-docs`
- [x] 54 `export-docs`
- [x] 55 `get-api-monitor`
- [x] 56 `sync-api-monitor`
- [x] 57 `scan-api-compatibility`

- [x] 58 `check-updates`

### Události směrem do UI

- [x] `local-scripts-changed`
- [x] `repos-changed`
- [x] `sdk-docs-progress`
- [x] `update-available` přes signál Leptos

## Převod rozhraní Electronu do Tauri

Vstupy patří původnímu rozhraní z `preload.js`. Výsledek a dopady popisují převod funkcí z `main.js` do Rustu. Výběr cesty, identitu skriptu a schválení změn nově hlídá nativní část. Řádky popisují implementaci, stav ověření určuje kontrolní seznam výše.

| Č. | Původní kanál | Vstupy | Náhrada | Výsledek | Vedlejší účinky a chyby |
| --- | --- | --- | --- | --- | --- |
| 01 | `app-version-sync` | — | `CARGO_PKG_VERSION` | Verze aplikace | Konstanta sestavení |
| 02 | `get-affinity-health` | — | `affinity_health` | Verze MCP, odezva, oprávnění a kořeny | Čtení MCP, nedostupnost a chybná odpověď se liší |
| 03 | `get-script-folders` | — | `main_folder, watched_folders` | Hlavní cesta, příznak výchozí složky a sledované cesty | Chyba konfigurace nebo jednotlivé složky |
| 04 | `open-script-folder` | folder? | `open_target` | Otevření ve správci souborů | Neznámá nebo odpojená cesta se neotevře |
| 05 | `choose-script-folder` | — | `plan_folder, add_watched_folder` | Nativní výběr adresáře | Zrušení neprovede změnu, cesta zůstává pod kontrolou Rustu |
| 06 | `plan-script-folder-change` | target | `plan_folder` | Plán a konflikty | Kontrola cest, výchozí složka může vzniknout |
| 07 | `apply-script-folder-change` | target, move, choices | `apply_folder` | Nová hlavní složka a výsledek přesunu | Zápis konfigurace a volitelný přesun, prošlý plán se odmítne |
| 08 | `add-watched-folder` | folder | `add_watched_folder` | Složka zařazena | Zápis konfigurace, hlavní složka odmítnuta |
| 09 | `remove-watched-folder` | folder | `remove_watched_folder` | Složka vyřazena | Zápis konfigurace bez mazání skriptů |
| 10 | `list-watched-scripts` | — | `watched_folders` | Metadata seskupená podle složek | Nedostupná složka má vlastní chybu |
| 11 | `push-watched-script` | folder, filename | `install_script` | Stav instalace | Čtení registrovaného souboru, zápis MCP jen po kontrole názvu a duplicit |
| 12 | `list-local-scripts` | — | `local_files` | Seznam místních metadat | Čtení disku, problém s cestou nebo souborem |
| 13 | `delete-local-script` | filename | `trash_local` | Přesun do koše | Změněná položka či chyba koše zastaví operaci |
| 14 | `read-local-script` | filename | `local_read` | Aktuální kód | Chyba čtení nebo nepovolený název |
| 15 | `save-local-script` | filename, code, createOnly | `local_save` | Uložený soubor | Atomický zápis, kolize či změněný originál zápis zastaví |
| 16 | `rename-local-script` | filename, newName | `rename_local` | Nový název | Přejmenování a aktualizace oblíbených, konflikt cíle se odmítne |
| 17 | `decode-affinity` | bytes, collection | `pick_scripts` | Rozbalená metadata a identifikátor dávky | Kontrola formátu a limitů, bez spuštění kódu |
| 18 | `select-file` | — | `pick_scripts` | Vybrané soubory nebo zrušení | Nativní dialog, chyba při čtení |
| 19 | `export-to-disk` | filename | `export_script` | Příznak dokončení | Dialog a zápis JS, zrušení nic nezapíše |
| 20 | `push-to-mcp` | filename | `install_script` | Stav instalace | Čtení souboru, kontrola duplicit, zápis MCP může selhat |
| 21 | `list-mcp-scripts` | — | `library`, `verify_installation` | Seznam názvů nebo přímo ověřený název | Čtení MCP, neověřený stav, odpojení nebo chyba serveru |
| 22 | `execute-script` | code | `run` | Textový výstup | Běh v Affinity může změnit dokument, chyba se vrací bez automatického opakování |
| 23 | `run-community-script` | downloadUrl | `community_script, run` | Ověřený kód k revizi a po potvrzení výstup | Stažení může zvýšit počítadlo, žádná lokální instalace, chyba integrity zastaví běh |
| 24 | `render-active-preview` | — | `preview` | Náhled nebo prázdný výsledek | Render MCP, chyba připojení nebo chybějící dokument |
| 25 | `save-script` | title, description, code, install, native | `save_import, install_script` | Stav každého souboru a případné instalace | Zápis JS bez přepsání, chyba MCP ponechá místní kopii |
| 26 | `download-from-mcp` | mcpTitle, localName | `download_script` | Nový název nebo kolize | Čtení MCP, vytvoření místního souboru |
| 27 | `build-share-issue` | filename | `prepare_issue` | Připravený návrh | Čtení místního kódu, schránka a prohlížeč, chyba kopírování zastaví otevření |
| 28 | `build-share-issue-mcp` | mcpTitle | `prepare_issue` | Připravený návrh | Čtení MCP, schránka a prohlížeč, bez odeslání |
| 29 | `read-mcp-metadata` | mcpTitle | `remote_metadata` | Hlavička skriptu | Čtení MCP, chyba nedostupného skriptu |
| 30 | `export-mcp-to-disk` | mcpTitle | `export_script` | Příznak dokončení | Dialog, čtení MCP a zápis JS, zrušení bez zápisu |
| 31 | `get-repos` | — | `repositories` | Seznam zdrojů | Čtení konfigurace, neplatný JSON |
| 32 | `add-repo` | url | `change_repository` | Aktualizovaný seznam | Kontrola GitHub URL a uložení konfigurace |
| 33 | `remove-repo` | url | `change_repository` | Aktualizovaný seznam | Odstranění zdroje, výchozí nelze odebrat |
| 34 | `community-statistics` | — | `community_statistics` | Počty pro přesnou verzi | Obnova indexu, při výpadku poslední známá data nebo žádné počty |
| 35 | `list-community-scripts` | verifyFiles | `community_catalog` | Katalog a chyby zdrojů | Načtení registrů a kontrola dostupnosti, bez stahování vydaných skriptů |
| 36 | `list-script-history` | script | `script_history` | Nejvýše deset revizí | Čtení GitHub API, neznámý skript nebo chyba sítě |
| 37 | `save-script-revision` | script, sha, action, filename | `save_revision` | Stav kopie či návratu verze | Kontrola revize, zápis kopie nebo zálohy, případně instalace MCP |
| 38 | `get-favorites` | — | `favorites` | Klíče oblíbených | Čtení konfigurace, neplatná data |
| 39 | `toggle-favorite` | stem | `toggle_favorite` | Nový seznam oblíbených | Zápis konfigurace, chyba disku |
| 40 | `get-sidebar-collapsed` | — | `settings` | Sbalení lišty | Čtení profilu, chyba JSON |
| 41 | `set-sidebar-collapsed` | collapsed | `save_settings` | Uložený stav lišty | Atomický zápis, kontrola aktivního profilu |
| 42 | `get-editor-settings` | — | `settings` | Odsazení a předvolby editoru | Čtení profilu, neplatné hodnoty |
| 43 | `get-locale` | language | `Dictionary::new` | Vestavěný slovník | Neznámé prostředí použije angličtinu, žádný přístup k cestě z UI |
| 44 | `get-app-language` | — | `settings` | Jazyk profilu nebo systému | Čtení předvoleb, při neznámém jazyce angličtina |
| 45 | `set-app-language` | language | `save_settings` | Uložený jazyk | Kontrola jazyka a profilu, při chybě návrat k uloženým hodnotám |
| 46 | `set-editor-settings` | settings | `save_settings` | Uložené předvolby editoru | Kontrola rozsahů, atomický zápis |
| 47 | `download-community-script` | url, filename, metadata | `community_script` | Lokální kopie a výsledek instalace | Ověření vydání, zápis JS a MCP, dílčí chyby hlášeny odděleně |
| 48 | `save-community-script` | url, filename, metadata | `community_script` | Lokální kopie | Ověření vydání a zápis JS, kolize bez přepisu |
| 49 | `open-external-repo` | — | `prepare_issue` | Otevření šablony GitHubu | Prohlížeč, bez změny schránky, chyba systému |
| 50 | `open-url` | url | `open_target, author_link` | Otevření cíle | Pevně povolený cíl nebo ověřený kontakt autora, neplatné odkazy odmítnuty |
| 51 | `fetch-docs` | — | `docs_list` | Seznam témat SDK | Čtení MCP, při výpadku uložená kopie nebo chyba |
| 52 | `read-doc-topic` | filename | `docs_read` | Obsah tématu | Kontrola názvu, čtení MCP nebo kopie |
| 53 | `search-docs` | query | `docs_search` | Shody s čísly řádků | Příprava snímku, při chybě zůstane poslední úplná kopie |
| 54 | `export-docs` | — | `docs_export` | Verze a stav offline kopie | Dialog a zápis Markdownu, zrušení bez exportu |
| 55 | `get-api-monitor` | — | `api_status` | Stav verzí a rozdíly | Sdílená synchronizace, při chybě uložený stav a upozornění |
| 56 | `sync-api-monitor` | — | `api_status` | Aktualizovaný stav API | Čtení MCP a zápis snímku, při chybě zachování předchozího |
| 57 | `scan-api-compatibility` | — | `scan_compatibility` | Skripty s dotčenými voláními a počet chyb | Čtení a analýza bez spuštění, chyby jednotlivých skriptů |
| 58 | `check-updates` | — | `check_updates` | Novější verze nebo žádná | GitHub Releases, chyba sítě, bez instalace |

| Událost | Vstup a reakce | Omezení a chyby |
| --- | --- | --- |
| `local-scripts-changed` | Bez parametrů. `scripts_changed` spouští nové čtení knihovny. | Více změn se slučuje, výpadek oznámení řeší kontrolní sken. |
| `repos-changed` | Po úspěchu `change_repository` se znovu načte katalog. | Odpověď pro starou konfiguraci se zahodí. Chyba zápisu nemění katalog. |
| `sdk-docs-progress` | `docs_progress` vrací počet hotových témat a celkový počet. | Stav se čte během přípravy snímku. Chybu načtení hlásí původní operace. |
| `update-available` | Z verze a URL zůstala verze, UI nabídne otevření vydání. | Cíl je pevný. Chyba kontroly nezpůsobí instalaci. |

## Pokrytí původních 21 testů

Názvy odpovídají souborům v původním adresáři `test` bez přípony `.test.js`. Náhrady lze spustit přes `cargo test -p asm-core -p affinity-script-manager`. Test překladů kontroluje statická volání v Leptosu. Dostupnost a distribuce používají místní odpovědi a neovlivní počítadla na GitHubu.

| Původní soubor | Původní test | Testy v Rustu |
| --- | --- | --- |
| affinity-import | read UTF-8 fields as data, never evaluate the source | `unicode_source_is_data` |
| affinity-import | preserve category, titles and ordering of multiple script records | `ordered_collection`, `subset_order_and_duplicates` |
| affinity-import | reject truncated, wrong-type, corrupt, excessive and module archives | `reject_invalid` |
| api-monitor | detects reordered arguments without treating the method as removed | `parameter_order_and_call_sites` |
| community-availability | marks missing files and malformed registry entries without hiding valid scripts | `only_valid_custom_entries_are_probed_and_only_success_is_cached` |
| community-availability | a file becomes available on the next check and network errors do not disable it | `only_valid_custom_entries_are_probed_and_only_success_is_cached` |
| community-availability | validates malformed entries before the network checks | `validate_before_fetch_and_ignore_spoofed_source` |
| community-distribution | one index request, no release access until download | `concurrent_statistics_and_availability_share_one_index_until_download`, `integrity_and_provenance` |
| community-distribution | failed release transport permits only an identical raw copy | `fallback_only_on_transport_error` |
| community-distribution | reject stale versions, mismatched paths, ambiguous entries and injected tags | `integrity_and_provenance`, `malformed_index` |
| community-distribution | custom catalogs retain direct downloads | `custom_source_is_separate` |
| community-distribution | updates preserve the previous file and abort if the backup cannot be saved | `backup_failure_and_stale_selection_preserve_original` |
| community-distribution | availability uses a single catalog request and never probes release assets | `concurrent_statistics_and_availability_share_one_index_until_download`, `only_valid_custom_entries_are_probed_and_only_success_is_cached` |
| community-distribution | outages use pinned files only and never invent counts or override removals | `no_invented_stats_and_no_fallback_after_removal`, `removal_survives_outage` |
| language | selects supported first-run languages and falls back to English | `supported_languages` |
| locale | English dictionary covers referenced translation keys | `english_covers_ui_keys` |
| locale | topic count message has its interpolation placeholder | `translations_match` |
| locale | all shipped languages cover the English catalog and preserve placeholders | `translations_match` |
| script-index | reuse unchanged metadata, refresh edits and preserve input order across batches | `cache_in_order_refresh_and_disappear` |
| sdk-docs | parses SDK topic list and excludes the preamble | `topic_paths_and_errors` |
| sdk-docs | exports a versioned Markdown file and searches its topic contents | `search_limits_and_fences` |

## Záznam ověření

### Cesty a obnova importovaného profilu

Při novém importu se absolutní odkaz na vlastní `MyScripts` Electronu přesměruje na kopii v Tauri. Pokud Electron po změně hlavní složky sledoval svůj původní adresář, Tauri sleduje jeho kopii. Externí adresáře zůstávají na původních cestách. Již publikované profily se při opakovaném importu nepřepisují.

Na macOS prošlo 26 testů příkazem `cargo test -p asm-core -p affinity-script-manager profile`. Při úpravě přeneseného skriptu zůstal originál beze změny. Testy zahrnují nedostupný externí adresář, další import, poškozené i chybějící předvolby a návrat po jejich obnově.

### Kontrola tabulky původních testů po opravě filtrů

Na macOS prošlo na revizi `d058599` všech 21 původních testů přes `node --test test/*.test.js` a 213 nativních testů přes `cargo test --workspace --exclude asm-ui -- --include-ignored --test-threads=1` s lokálními vzorky a živým Affinity. V úspěšných výsledcích jsou všechny testy z 26 odkazů v tabulce výše. Některé řádky sdílejí stejný test.

Po rozšíření kontroly překladů na klíče v tabulkách a podmínkách prošly oba testy `cargo test -p asm-core --test ui_translations`, oba testy `cargo test -p asm-ui`, sestavení Trunk v režimu release, formátování a Clippy pro nativní část i Wasm. Ověření živého Affinity ve Windows zůstává otevřené.

- Revize `aae94b3`, zdrojový archiv bez manifestů npm a Electronu, sdílená mezipaměť Carga. `bash build.sh all` vytvořil pro macOS tři DMG verze 2.0.0-alpha.1. Intel 10 995 400 B, Apple Silicon 10 578 457 B, univerzální 19 858 668 B. Všechny prošly kontrolou obrazu, kopie aplikace, identifikátoru, verze, architektur, ikony, lokálního podpisu, hardened runtime a nepřítomnosti souborů Electronu. Kontrola odmítla balíček Intel předložený jako ARM64. Čtyři testy obsahu UI a oprávnění prošly s optimalizovaným výstupem Trunku.
- Test `.github/tests/macos-bundle.sh` s `ASM_PREVIOUS_MAC_APP` nahradil v dočasné složce kopii Electronu 1.4.2 a obnovil původní aplikaci. Porovnání souborů a symbolických odkazů prošlo pro všechny tři DMG. Původní Intel aplikace byla nepodepsaná, ARM64 měla místní podpis. Test nespouštěl aplikace ani neměnil uživatelský profil. Chybí ověření běhu po výměně, podpis Developer ID a notarizace.

- V izolovaném Ubuntu ARM64 bez připojení k Affinity předalo okno GTK přes X11 tři soubory do skutečného okna Tauri. Soubor JS s diakritikou a CRLF, samostatný archiv a kolekce nabídly čtyři položky. Po odebrání Hello hlásil dialog 2/3 a jednu duplicitu. Opakování po místní úpravě uložilo 1/4, ukázalo tři duplicity a zachovalo upravený skript. Všechny originály zůstaly shodné po bajtech. Při třetím přetažení ověřil AT-SPI skryté pozadí a XTest zavřel dialog klávesou Escape. Test pokračoval do editoru a pak teprve zapnul místní simulaci MCP. Spuštěno nad vývojovou binárkou. V CI se test spouští nad AppImage. Výběr přes nativní dialog byl ověřen na macOS, samostatný požadavek přetažení na všech třech OS zůstává otevřený.
- Na Ubuntu ARM64 prošlo všech 16 testů profilu včetně souběžného zápisu dvou procesů, restartu po pádu a zveřejnění importu bez přepsání existujícího adresáře.

- Na macOS ověřeno zveřejnění importu bez přepsání existujícího adresáře. Pokud mezitím jiná instance dokončí stejný import, zůstane zachovaná první publikovaná kopie včetně následných úprav. Samostatná kontrola typů ověřila volání MoveFileW pro x86_64-pc-windows-gnu. Běh na Windows zbývá.
- Před přejmenováním se kontroluje obsah skriptů, záloh, dokumentace, konfigurace a exportu předvoleb. Testy pokryly nový soubor, změnu při stejné délce a přerušení procesu až po zápisu značky do dočasného adresáře. Po pádu může zůstat pracovní kopie. Nový import ji ignoruje a čte aktuální zdroj.
- Změny oblíbených, repozitářů a sledovaných složek v Tauri sdílejí zámek `.config.lock` vedle `config.json`. Při souběhu dvou procesů se druhý zápis odmítne a lze jej opakovat. Zámek neřídí původní Electron.

- Obnova po poškození `active-profile.json` prošla v izolovaném WebKitGTK na Ubuntu ARM64 bez Zenity. Výběr původního profilu vyžádal potvrzení GTK, obnovil stránku My Scripts a nezměnil obsah předvoleb. Automatický test běží v `.github/tests/linux-webview.py` při `ASM_TEST_RESTART=1`. Nativní testy pokrývají také poškození značky importu, konfigurace a předvoleb. Změna oblíbených nesmí obnovit chybějící konfiguraci importu prázdnými daty.

- Všech 49 příkazů vracejících `Result` sdílí `CommandError`, dalších pět vrací přímo hodnotu nebo nic. Test `fallible_commands_use_shared_errors` čte signatury pomocí syn. Kontroly balíčku ověřily CSP a tři oprávnění hlavního okna. Testy navigace, pevných cílů, kontaktů autorů a přístupu ke sledovaným složkám prošly.
- Čtení zdrojů i hlaviček používá stejný otevřený soubor. Na macOS prošel test výměny adresáře za symbolický odkaz i test uvolnění zámku s duplikovaným deskriptorem. Větev pro Windows prošla samostatnou kontrolou typů pro x86_64-pc-windows-gnu. Běh na Windows zbývá ověřit.

- `migrated_duplicate_titles_stay_local_after_edit` propojuje migraci do dočasného adresáře, offline katalog a lokální SSE server. Změna jednoho ze dvou souborů Grid nevyvolá nabídku automatické instalace a původní soubor zůstává beze změny. Server přijal pouze čtení seznamu.
- Prošlo všech 21 testů v Node i všechny testy Rustu uvedené v tabulce. Kontrola balíčku přijala sestavené UI a odmítla kopii WASM s vloženým dotazem na verzi. Tři pevné dotazy vyhodnocuje Affinity přes MCP, viz `BUILDING.md`.

### Výchozí Electron na macOS arm64

- Referenční verze 1.4.2 se spustila přes `npm run start -- --user-data-dir=<dočasný adresář>`. Vytvořila oddělený profil a prázdnou knihovnu. Součet RSS hlavního procesu a tří pomocných procesů při jednom měření byl 421 220 KiB. RSS zahrnuje sdílené stránky. Samotný vývojový Electron.app měl 270 MiB. Jde o orientační hodnoty, měření distribuce a latence zbývá.
- V místním ignorovaném adresáři `.codex/baseline` je 22 referenčních snímků z poslední kontroly Electronu s českými testovacími daty v obou motivech. Úzká velikost pokrývá knihovnu a dialog. Ostatní úzké obrazovky je třeba doplnit.
- Vstupy bez osobních dat jsou v `core/tests/fixtures`. Doména example.invalid se používá pouze v testovacích datech.

### MCP přes Rust na macOS arm64

- `cargo test -p asm-affinity -- --include-ignored` ověřil proti spuštěnému Affinity 3 inicializaci SSE, načtení preamble, seznam knihovny a čtení verze přes execute_script v jedné relaci. Test nic neinstaluje. Spuštěný server při inicializaci vyžadoval protokol 2025-11-25. Samostatný test hlídá, že POST neopustí původní lokální server.
- Zbývá otestovat čtení zdroje, náhled dokumentu, obnovu relace a chování při výpadcích.

### Knihovna pravidel

- `cargo test -p asm-core` ověřuje volbu jazyka, shodu všech osmi slovníků, syntetický soubor i kolekci, neplatné rozsahy, zkrácené záznamy, CRC a nepodporované moduly. Test `ASM_SAMPLE_DIR=… cargo test -p asm-core original_exports -- --ignored` prošel také na obou původních uživatelských exportech. Původní soubory nejsou součástí repozitáře.
- Hotový je pouze dekodér. Napojení na výběr, drag & drop, ukládání a instalaci čeká na další kroky.

### První okno Tauri

- Na macOS arm64 funguje `cargo tauri dev --no-watch --no-dev-server` po instalaci `rustup target add wasm32-unknown-unknown`, `cargo install trunk --locked` a `cargo install tauri-cli --version '^2' --locked`. Trunk sestavuje UI před spuštěním. Při změnách UI příkaz spustit znovu.
- První okno vykreslilo 118 názvů ze skutečného Affinity přes Tauri IPC. Živý Rust test přečetl zdroj, získal náhled aktivního dokumentu a znovu připojil klienta po zahození relace. Skutečný restart Affinity, výpadek během běhu a alternativní OS zatím neověřeny.
- Zatím jde o vývojovou obrazovku. Editor má jen dočasný buffer. Nezapisuje do knihovny. Příkaz Run předá aktuální text do Affinity po potvrzení a může změnit otevřený dokument.

### Editor ve WebView

- Ověřený běh sestavení Trunk a Tauri na macOS arm64. Zobrazení skutečného zdroje z Affinity se zvýrazněním používá textové uzly a synchronizovanou textovou plochu. Testy pokrývají Unicode, nedopsané řetězce a komentáře i zdroj připomínající HTML.
- Zvýraznění je zatím lexikální. Nad 512 KiB nebo 5 000 barevnými úseky se zobrazuje prostý text. Chybí plná shoda s Ace, testy IME, hledání, nastavitelná tabulace a ukládání.

### Místní pracovní postup

- Vývojový profil používá `com.jirikrblich.affinityscriptmanager.dev/MyScripts`. Nepřebírá ani nemění původní knihovnu. Editor podporuje nový soubor, místní kopii, načtení, kontrolu neuložených změn při přepnutí, uložení a Cmd/Ctrl+S. Před přepsáním kontroluje, zda se obsah od otevření nezměnil.
- `ASM_SAMPLE_DIR=… cargo test --workspace --exclude asm-ui -- --include-ignored` prošel na macOS s Affinity a oběma exporty. 15 testů včetně vytvoření izolovaného souboru, otevření, úpravy, uložení, spuštění console.log přes skutečné MCP, požadavku na náhled a dalšího otevření souboru. Tento test volá Rust služby přímo. Interaktivní uložení z WebView je třeba ještě ověřit.
- UI se kontroluje odděleně přes `cargo clippy -p asm-ui --target wasm32-unknown-unknown -- -D warnings`. Před nativními testy v čistém checkoutu sestavit UI pomocí `(cd ui && trunk build)`.

### Profily, předvolby a převod rozhraní

- Kompatibilní Electron z commitu `d8c2b32` podporuje `npm run start -- --export-workspace`. Jednorázově vytvoří `workspace-v1.json` v userData. Test v odděleném profilu načetl ze stránky index.html dvě předvolby a vynechal nesouvisející klíč. Tento příkaz patří pouze k přechodné verzi Electronu. Do sestavení Tauri nevstupuje.
- Tauri používá oddělenou složku. Na macOS jsou v nastavení složek volby `Script Manager for Affinity` a `affinity-script-manager`, pokud existují. Při prvním přepnutí se původní data zkopírují do samostatného adresáře. Vlastní adresáře skriptů zůstávají propojené. Návrat přes volbu `Tauri` zachová obě knihovny. Druhý import nepřepisuje novější změny. Bez exportu platí výchozí vizuální předvolby.
- Testy na izolovaných profilech pokrývají opakované spuštění, chybu uprostřed přenosu, chybějící disk, vadný JSON a návrat k výchozímu profilu. Uživatelské profily se při testech nemigrovaly. Ověřit ještě rozlišení umístění profilů na Windows a Linuxu.
- Pro rozhraní zachovat původní strukturu a třídy z index.html, renderer.js a workspace.js. Leptos používá přímo styles.css, workspace.css, stávající Lucide cesty, obrázky a slovníky. Vizuálně ověřena knihovna v tmavém režimu a Užitečné odkazy v českém světlém režimu včetně všech čtyř karet. Vypnuté sekce čekají na implementaci. Dočasný editorový dialog není předlohou dalších obrazovek.
- Knihovna podporuje místní hromadné ukládání a otevření jednoho skriptu jako návrhu. Zbývá instalace do Affinity a úplná shoda s navigací a akcemi z Electronu.
- Knihovna Tauri používá index metadat a hledá v názvu, souboru, popisu i autorovi. Oblíbené místní skripty mají vlastní zobrazení a počítadlo. V českém testovacím profilu ověřeno načtení uložené hvězdičky a detailu. Test zápisu opakovaně čte konfiguraci z disku včetně odebrání staršího záznamu. Zbývá doplnit oblíbené položky z komunitního katalogu.
- Přeneseny samostatné filtry pro Moje skripty a Oblíbené, řazení, stavy prázdné knihovny v osmi jazycích a porovnání místních souborů s názvy v Affinity. V editoru zůstává celý vzdálený seznam. Testy pokrývají čtyři způsoby řazení, offline režim a obousměrné párování. V okně Tauri ověřeno výchozí pořadí se dvěma místními skripty a připojení ke 118 vzdáleným skriptům. Interaktivní změnu v nabídce ještě ověřit v balíčku .app. Sledované složky zatím do porovnání nevstupují.
- Sledované složky v Tauri lze přidat nativním výběrem a odebrat z konfigurace. Karta Sledované načítá seznam při otevření, hledá i podle cesty, zobrazuje chyby po složkách a započítává nalezené skripty do porovnání s Affinity. Testy pokryly dvě složky se stejným souborem, odpojený disk bez opětovného vytvoření adresáře, zachování souborů a oblíbených a rozlišení různých titulů při stejném jménu souboru. Zbývá interaktivní ověření, instalace, sledování změn na pozadí a synchronizace.
- Nastavení hlavní složky v Tauri nabízí výběr adresáře, návrat na výchozí cestu a dialog s rozhodnutím u každé duplicity. Nativní kód drží jednorázový plán, ověřuje obsah souborů před přesunem a zapisuje konfiguraci před úklidem zdroje. Přeskočené či změněné originály zůstanou ve sledované složce. Při chybě zápisu se obnoví předchozí cílové soubory. Testovaná chyba je simulovaná v běžícím procesu, obnova po násilném ukončení procesu dosud ověřena není.
- Na macOS prošlo 34 testů přes `ASM_SECOND_VOLUME="$PWD" ASM_SAMPLE_DIR="$HOME/Desktop/tmp" cargo test -p asm-core -p asm-affinity -- --include-ignored`. Proměnná ASM_SECOND_VOLUME musí ukazovat na jiný souborový systém než systémový dočasný adresář. Ověřen skutečný přesun do dočasného adresáře na Expansion1, chyby během přenosu, změna originálu a cíle, odpojení zdroje a návrat na výchozí cestu. Prošel Trunk a Clippy. Dialog zbývá ověřit interaktivně.
- Nativní výběr i událost přetažení předávají do rozhraní jen metadata a jednorázový identifikátor importu. Dialog má společný výběr, jednotlivé položky, lokální uložení a souhrn. Přes `ASM_SECOND_VOLUME="$PWD" ASM_SAMPLE_DIR="$HOME/Desktop/tmp" cargo test --workspace --exclude asm-ui -- --include-ignored` prošlo 39 testů. Oba původní archivy v izolované knihovně vytvořily 25 souborů, druhé načtení přeskočilo všech 25 a originály zůstaly shodné. Prošel Trunk i Clippy. Ruční přetažení a výběr v okně ještě ověřit. Import nevolá žádný zápis do Affinity.
- MCP transport má explicitně vypnuté HTTP retry. Jen seznam knihovny, čtení skriptu a čtení tématu SDK mohou po ztrátě dříve otevřené relace automaticky navázat novou a čtení jednou zopakovat. Zápis a spuštění se neopakují. Rozlišená je chyba připojení před odesláním, ztráta transportu, nepotvrzená operace, odmítnutí RPC a chyba nástroje. Přes `cargo test -p asm-affinity -- --include-ignored` prošlo 10 testů včetně živé kontroly bez zápisu do knihovny. Lokální HTTP/SSE server ověřil počty požadavků, přerušené spojení, timeout, vadnou odpověď, zrušení požadavku, sdílení relace a rozlišení chyb. Restart samotné aplikace Affinity ještě otestovat samostatně.
- Ruční instalace je v knihovně, detailu, sledovaných složkách a dialogu hromadného importu. Po upozornění na duplicity se znovu načte zdroj, ověří titul a porovná seznam MCP i přímý dotaz. Živý server na chybějící titul vrátil přesně `Script not found`. Jiné chyby čtení zápis zastaví. Ani tento dotaz nevylučuje skrytou kategorii (#40), proto nelze stejnou logiku použít pro automatickou instalaci. Při chybě dávka zastaví zápisy do Affinity a zachová lokální soubory.
- 51 testů nativního projektu včetně obou exportů, přesunu mezi disky, čtení z živého MCP a simulovaných instalací prošlo. Mock ověřil stejný titul mimo seznam, chybu čtení, obsah odeslaného skriptu i jediný pokus po ztrátě odpovědi. Prošel Trunk a Clippy. Zápis do živé knihovny testy neprováděly. Interaktivní tok a skutečné chování druhé kategorie ještě ověřit.
- Karta Jen v Affinity nabízí dialog stažení s vlastním názvem a náhledem souboru. Existující soubor se při stažení nepřepíše. Export místních i vzdálených skriptů používá nativní dialog a atomický zápis. Detail vzdáleného skriptu čte metadata na vyžádání. Popisy ostatních vzdálených řádků a interaktivní kontrola dialogů ještě zbývají.
- Prošlo 54 testů včetně stažení jednoho skriptu z živé knihovny Affinity do izolované složky a exportu do druhé. Ověřena shoda bajtů, zachování BOM a CRLF, ochrana proti kolizím, symbolickým odkazům a přepsání souboru při automatickém doplnění přípony. Trunk a Clippy prošly.
- V detailu místního skriptu je přejmenování s náhledem a potvrzený přesun do systémového koše. Změny na disku se před operací porovnávají s metadaty výběru. Přejmenování zachovává oblíbené a aktualizuje odkaz editoru. Přesun do koše je vypnutý při neuložených úpravách daného souboru. Odebrání lokální kopie nemaže společnou oblíbenou položku ani instalaci v Affinity. macOS používá NSFileManager bez automatizace Finderu.
- Prošlo 57 nativních testů včetně kolize názvů, selhání konfigurace, změny souboru, selhání koše a testovacího přesunu do izolované složky. Prošel Trunk a Clippy. Skutečný systémový koš, dialog a editaci po přejmenování zbývá interaktivně ověřit.
- Sdílený dialog spuštění pro místní knihovnu, sledované soubory, skripty v Affinity a editor ukazuje zdroj, konzoli a náhled aktivního dokumentu. Před spuštěním souboru porovnává aktuální obsah se zobrazeným kódem a po změně vyžaduje nové potvrzení. Editor používá aktuální buffer. Nové texty jsou ve všech osmi jazycích.
- Prošlo 60 nativních testů včetně změny souboru po zobrazení, chybějícího dokumentu a selhání renderu bez opakovaného běhu. Trunk a Clippy prošly. Izolovaný macOS debug balíček ASM Run Check.app se sestavil a proces se spustil, ale nástroj pro ovládání okna vrátil cgWindowNotFound. Interaktivní tok ještě není ověřený.
- Rust načítá registry GitHubu, doporučení a distribuční index se samostatnou dobou platnosti. Nastavení podporuje přidání a odebrání repozitáře. U vlastních zdrojů kontrolujeme dostupnost předem jen na raw.githubusercontent.com. Procházení nevyžaduje žádný release asset.
- Test real_snapshot používá ASM_CATALOG_DIR nastavený na sousední Affinity-Community-Scripts a ASM_DISTRIBUTION_INDEX nastavený na výstup příkazu `git -C ../Affinity-Community-Scripts show origin/distribution:distribution.json`. Ověřeno 202 položek, 4 doporučené, 200 souborů se shodným SHA-256. Dva záznamy bez odpovídající verze nelze stáhnout. Ověřeno zachování oblíbených a odebrání verze při výpadku indexu. Samostatný test live_catalog zatím končí timeoutem při spojení z Rustu, curl vrací HTTP 200.
- Community v Leptosu používá původní CSS, karty, skeletony, náhledy z raw.githubusercontent.com, filtry v horní liště, tři režimy zobrazení, statistiky a sdílené oblíbené. Stav knihovny zatím vychází z místních souborů. Zbývá propojení s Affinity, carousel, detail a akce skriptu, vizuální a interaktivní kontrola.
- Trunk, Clippy pro Wasm i nativní část a 70 testů prošlo při vynechání live_catalog. Po sjednocení názvů souborů s mezerami samostatně znovu prošel test filtrů a řazení.
- Karty nabízejí stažení, potvrzenou instalaci a kontrolu kódu před spuštěním bez instalace. Rust vybírá adresu podle zdroje, ID a verze v katalogu. Oficiální skripty kontroluje před úpravou hlavičky, vlastní zdroje nyní podporují přímé adresy raw.githubusercontent.com. Instalace dostává shodný obsah s místním zápisem. Zvlášť se hlásí neúspěšná instalace po uložení.
- Simulované odpovědi pokryly nedostupné vydání, náhradní stažení, pozměněná data bez opakovaného pokusu, chybějící ověření, vlastní repozitáře a bezpečné vložení metadat. Živé stažení vydání ani instalace do uživatelské knihovny se neprováděly.
- Karta Community nabízí u novější verze uložení aktualizace nebo aktualizaci s instalací. Kontroluje shodu názvu a souboru, vynechá sledované složky a blokuje neuložené úpravy. Při potvrzení upozorňuje na ruční odebrání předchozí instalace v Affinity. Před zápisem ověřuje původní obsah a provede atomickou výměnu zálohy .bak. Otestovány chyby zálohy, odkazy, změna na disku a nesprávná identita skriptu. Samostatná stránka Updates, hromadná akce přes zobrazené položky a vizuální ověření zbývají.
- Prošlo 76 nativních testů včetně lokálního snímku katalogu a testů s Affinity, vynechán live_catalog po předchozím timeoutu. Původních 21 testů Electronu prošlo.
- Aktualizace používají původní tabulku knihovny, oddělený filtr a režim zobrazení, počet v navigaci a oranžovou akci na konci řádku. Dialog s původní ilustrací pro jednu i více položek rozlišuje uložení a instalaci. Hromadný výběr vychází z viditelných řádků a nevybírá podle pořadí při střetu dvou zdrojů. Výsledek každého souboru odděluje chyby přenosu, zápisu a instalace. Chyba registru se liší od prázdného seznamu.
- Prošlo 79 nativních testů včetně výběru podle dotazu a stavu, kolize zdrojů a staged_updates_from_snapshot. V izolované knihovně se dvě verze aktualizovaly z místního snímku, zálohy odpovídaly původním souborům, nevybraná položka se nezměnila a počet aktualizací po novém skenu klesl o dvě. Prošel Trunk a Clippy pro Wasm. Samostatný live_catalog znovu skončil timeoutem a není v počtu zahrnutý. Interakci s dialogem a dávkovou instalaci v Affinity zbývá ověřit.
- Nastavení opět obsahují výběr úvodní stránky. Tři testy předvoleb včetně přenosu všech pěti výchozích stránek přes export a načtení prošly, stejně jako sestavení Trunk a Clippy pro Wasm.
- Community používá původní detail, odkazy na autora, statistiky a doporučený výběr s šestisekundovým posunem, šipkami a tečkami. Při hledání, filtrování nebo vypnutí doporučení se výběr skryje. Detail otevírá historii posledních deseti změn souboru s datem, verzí, identifikátorem a zprávou. Texty doplněny v osmi jazycích.
- Historie znovu ověřuje vybraný commit oproti konkrétní cestě. Uložení kopie nepřepisuje soubory, instalace vytváří novou položku, návrat ke starší verzi zachová původní zdroj v samostatném skriptu se značkou backup. Testy pokryly kolize jmen, nesoulad původního obsahu, opakované uložení stejné revize a zachování její verze.
- Prošlo 84 nativních testů, Trunk, formátování a Clippy pro nativní část i Wasm. Test github_snapshot čte ASM_HISTORY_RESPONSE (odpověď API commits pro scripts/markdown_import_to_text_frame.js) a ASM_REVISION_SOURCE (zdroj z prvního commitu odpovědi). Přes curl získaná revize 5be0dc4 měla shodných 10 612 bajtů s místním katalogem. Rust ověřil její uložení do izolované knihovny bez spuštění. Test live_catalog je nadále vynechaný. Přímé síťové načtení z Rustu a vizuální kontrola dialogu a doporučení zbývají.
- Sdílení z řádků místních skriptů a Jen v Affinity připraví po potvrzení šablonu ve schránce. Do URL posílá pouze název issue. Komunita nabízí samostatnou prázdnou šablonu, zdroj, repozitáře a obnovu v původním menu. Filtr stavu a řazení jsou opět v rozbalovací nabídce a kategorie má vlastní šipku.
- Dva testy šablony ověřily dlouhý kód, oddělovače Markdownu a speciální znaky v názvu. Tři testy se simulovanou schránkou a prohlížečem ověřily pořadí, selhání a ochranu obsahu schránky při otevření prázdné šablony. Skutečná schránka zůstala nedotčená a žádné issue se nevytvořilo.
- Dokumentace v Rustu a Leptosu načítá seznam a témata z MCP, podporuje Enter ve vyhledávání, průběh přípravy snímku, export Markdownu a offline kopii. Snímek se zveřejní až po ověření témat a shody verze před a po stažení. Souběžné žádosti sdílí připravený snímek. Čtečka zobrazuje zdrojový kód jako text, u Markdownu filtruje HTML a externí obsah.
- Živé Affinity 3.3.4.5118 poskytlo 108 témat. Test live_complete_sdk v izolované složce ověřil opětovné načtení, hledání a shodu Markdownu (1 276 344 bajtů). Test legacy_snapshot s ASM_LEGACY_SDK_ROOT ukazujícím na původní Electron profil pouze přečetl 138 témat verze 3.3.1.4940. Další testy pokryly neúplný přenos, neplatná jména, limity hledání, text a Markdown. Trunk a Clippy prošly. Vizuální ověření a monitor změn API ještě zbývají.
- Monitor API používá nativní Rust parser Oxc. Na 27 modulech ze tří uložených verzí Affinity se shodlo všech 8 949 záznamů metod s výsledky Acornu. Test acorn_parity používá ASM_API_ROOT (docs_versions v původním profilu) a ASM_ACORN_BASELINE (JSON verzí, modulů a map metod získaných z původní funkce signatures). Test legacy_diffs porovnal všech 142 a 22 změn včetně pořadí argumentů. Snímky jsou omezené na tři verze, neúplné a syntakticky chybné snímky se nezveřejní.
- Test live_version_comparison v izolovaném profilu načetl devět modulů z Affinity 3.3.4.5118, porovnal s 3.3.3.5004 a ověřil všech 22 změn po opakovaném načtení. Simulovaný transport při volitelném skenu zaznamenal jediný výpis a čtyři čtení, žádné zápisy ani spuštění. Komentáře a řetězce se ignorují, výpadek čtení i chyba parseru se započítají mezi nezkontrolované položky. Statická kontrola neřeší dynamické odkazy ani aliasy.
- V celé nativní sadě prošlo 106 testů s jedinou výjimkou vynechanou pomocí `--skip live_catalog`. U položek 51–57 toto ověření pokrývá funkce SDK a monitoru. Vizuální a interaktivní kontrola obrazovky zůstává součástí fáze 7.
- Sestavení Trunk a Clippy pro Wasm i nativní část prošly. V původní aplikaci prošlo všech 21 testů Node.
- Kontrola vydání běží při startu a po kliknutí na číslo verze v patičce. Nabídka v původní horní liště otevírá pevnou stránku vydání projektu. Test porovnání verzí pokrývá přechod z alpha na stabilní vydání. Živý dotaz na GitHub po prvním timeoutu prošel, stejně jako všech 109 nativních testů včetně live_catalog (202 položek, 200 s počty), Clippy pro Wasm a Trunk. Vzhled nabídky při dostupné nové verzi ještě zbývá ověřit.
- Sledování změn používá systémové události notify a kontrolu po připojení složky. Leptos kontroluje příznak změn po 500 ms a tiše obnoví seznamy. Test na macOS v dočasných složkách ověřil sérii zápisů, smazání, ignorování TXT a odpojení předchozího profilu. Prošlo 110 nativních testů po opakování dvou síťových timeoutů GitHubu, oba běhy Clippy a Trunk. Zbývá interaktivní kontrola UI, odpojený svazek a bezpečné odesílání změn do Affinity.
- Živý test live_library_capabilities přes tools/list potvrdil pouze save_script_to_library s title, description a code. Rozhraní neinzeruje nahrazení konkrétní položky podle ID ani kategorii. Vzhledem k riziku duplicit (#40) zatím zůstává automatický zápis nevyřešený. Při změně již známého souboru porovnáváme jedinečný titul a aktuální obsah přes MCP. Nabídka v místní i sledované knihovně vyžaduje ruční odstranění staré kopie a explicitní potvrzení nové instalace. Srovnání po restartu nemá historii úprav. Mock ověřil nulové zápisy i při chybě čtení. Prošlo 115 nativních testů včetně živých dotazů, 21 původních testů, oba běhy Clippy a Trunk. Zbývá interaktivní ověření této nabídky.
- Editor opět načítá původní místní soubor i po přepnutí seznamu na Affinity a před zahozením úprav žádá potvrzení. Cmd/Ctrl+F v textové ploše otevře hledání, Enter a Shift+Enter přecházejí mezi výskyty, Escape vybere nalezený text. Tab a Shift+Tab pracují s více řádky. Testy pokryly UTF-16 výběry, emoji, diakritiku, 150 000 výsledků a hranice řádků. Prošlo 118 nativních testů, Clippy a sestavení Tauri. Vývojový proces se spustil, ale nástroj pro vizuální kontrolu neidentifikoval jeho okno. Ovládání v samotném WebView včetně undo, IME a posuvu zůstává k ověření.
- Na macOS vznikly univerzální .app a DMG přes build.sh. Lipo ověřilo x86_64 i arm64, codesign místní ad hoc podpis a hardened runtime, hdiutil platný kontrolní součet. Připojení prvního DMG jen pro čtení ověřilo aplikaci, odkaz /Applications a původní pozadí. Další sestavení z čistého exportu zdrojů 35ef07d bez Electronu a bez node či npm v PATH prošlo včetně dvou testů obsahu WebView a kontroly DMG. Tento balíček předchází opravě dialogů. Vývoj má oddělený identifikátor, pro balíčky zůstal com.example.affinityscriptmanager. Distribuční podpis, notarizace, upgrade, návrat, Windows a Linux dosud neověřeny. Ruční workflow na GitHubu zatím nespouštěno.
- Samostatná aplikace ASM Editor Check otevřela Grid.js a přes Cmd+F a Enter zvýraznila druhý ze dvou výskytů. Na macOS se při reloadu nezobrazil window.confirm. ASM Dialog Check po opravě ukázala nativní potvrzení, Escape zachoval dočasnou úpravu a Return obnovil původní soubor. Vložení více řádků s českými znaky a emoji fungovalo. Cmd+Z po vložení neobnovilo text ani po omezení programových zápisů do textarea. Zbývá ověřit undo/redo a IME. Clippy prošlo na obou cílech. Z celkem 120 nativních testů původně selhaly dvě integrace (MCP preamble a časový limit watcheru), opakovaný celý běh prošel.
- Oprava výsledku kontroly editoru. Testovací nástroj na české QWERTZ posílal při pokusu o Cmd+Z znak Y. Po zohlednění fyzického rozložení se v ASM Undo Check po vložení češtiny a emoji vrátil obsah, redo jej obnovilo a druhé undo odstranilo značku změn. Cmd+S uložilo další úpravu do Check.js. Kontrola bajtů potvrdila UTF-8 a všech pět CRLF. Stav úprav se odvozuje od uloženého jména a textu, včetně původního vzdáleného zdroje, který nemá právo přepsat lokální soubor.
- Podklady pro kontrolní seznam IPC. Verze, stav Affinity, výpis, čtení a zápis byly viditelné v testovacích aplikacích. Plánování a změnu složky pokrývají all_choices_and_partial_move a cross_volume. Přidání, výpis a odebrání sledovaných složek pokrývá offline_duplicate_and_remove. Další ověření poskytují rename_preserves_content_and_favorite, original_exports a original_batch. Pro čtení MCP, běh, náhled a stažení s exportem prošly live_read_only, edit_save_run_preview_reopen a live_download_and_export. Repozitáře, oblíbené, statistiky a historii ověřují persist_sources_without_losing_favorites, removal_survives_outage, live_catalog, github_snapshot a copies_restore_and_conflicts. Funkční testy v dočasných složkách neprokazují průchod všemi nativními dialogy.
- V ASM Close Check červené tlačítko zobrazilo dotaz, ale výchozí Cmd+Q obešlo událost Tauri. V ASM Quit Check po změně položky menu zobrazilo Cmd+Q i Cmd+W potvrzení. Escape zachoval šablonu a potvrzení ukončilo pouze testovací aplikaci. Ukončení přes Dock a odhlášení z macOS nejsou ověřené.
- V otevřeném editoru ASM Undo Check se po externím vytvoření dočasného skriptu změnil počet z jedné na dvě položky a po smazání zpět na jednu. Obsah Check.js zůstal otevřený. Po dřívějším timeoutu nativního watcheru přibylo porovnání názvů při změně času složky. Oba testy včetně vypnutí watcheru prošly v celé sadě i ve třech dalších bězích. Prošlo všech 123 testů včetně živých dotazů při --test-threads=1 a obě kontroly Clippy.
- Přímý přechod bez workspace-v1.json ověřuje direct_import_preserves_native_settings_then_round_trips_all_views včetně zachování původního profilu. Hlášení profiles.noExport vypisuje skupiny neobnovených předvoleb ve všech osmi jazycích. Cargo test -p asm-core prošlo 68 testů, 7 integračních testů bylo vynecháno.
- ASM Prefs Check na macOS, samostatný profil se soubory A.js (Zebra) a B.js (Art). Po prvním Cmd+Q a spuštění se otevřel editor seřazený podle názvu Art, Zebra. Liquid Glass a detaily zůstaly vypnuté. Po změně řazení na velikost a druhém restartu editor zobrazil Zebra, Art. Moje skripty se otevřely v kompaktním režimu bez detailů. Světlý motiv byl uložen v preferences.json.
- ASM Prefs Check po třetím ukončení a restartu na macOS obnovil češtinu, sbalený sidebar, tabulátory a vypnuté zalamování. Čeština se projevila i bez restartu. Test failed_preference_writes_preserve_existing_data_and_clean_up ověřil chybu validace i selhání posledního přejmenování.
- ASM Import Check, macOS, samostatný český profil. V nativním dialogu vybrány společně kopie Examples.afscripts a Export JPEG with File Size Limit.afscript. Prázdný výběr zakázal uložení. Výběr Add Guides a Export JPEG uložil 2/2. Opakování celé dávky uložilo 23/25 a vypsalo obě přeskočené duplicity. V knihovně je 25 souborů JS. Kopie odpovídají originálům po bajtech, kontrolní součty originálů beze změny. Bez instalace do Affinity. Ověřeny české popisky lišty, názvu souboru, připojování a počtu skriptů. Ruční přetažení zbývá ověřit.
- Test native_drop_is_bound_to_its_notification_and_keeps_the_open_batch vytváří události Tauri DragDropEvent pro JS a kolekci, simuluje zpožděné oznámení, ověřuje jednorázové převzetí cest a zachování otevřené dávky. Prošel spolu s kontrolou Clippy pro Wasm. Nezahrnuje fyzické přetažení z Finderu.
- ASM Import Check, macOS. Uložit jako přes nativní dialog zachovalo UTF-8 a CRLF (cmp). Zrušení přesunu do koše zachovalo testovací skript, potvrzení přes NSFileManager vrátilo úspěch a knihovna klesla z 26 na 25 souborů. macOS nepovolil nezávislé čtení koše. Následně přesunuto načtení exportu za dialog. Všechny čtyři transfer::tests včetně čtení živého Affinity, aktuálního obsahu, odpojeného zdroje a ochrany symlinků prošly.
- Šest testů community::download včetně staged_updates_from_snapshot a Clippy pro nativní aplikaci prošlo. Save lokálně zapisuje ověřený obsah s metadaty bez volání Affinity. Run vrací původní kód k revizi i bez místní knihovny. Při offline knihovně Save nestahuje asset, změna složky v průběhu přenosu zastaví zápis. Simulovaná chyba instalace ponechala uložený soubor. Při těchto testech nebyly stahovány skutečné release assety ani instalovány komunitní skripty do Affinity.
- Otevřený panel Community kontroluje samostatně distribution.json po 900 sekundách. Při zavření panelu se časovač ruší. Testy simulují okamžik těsně před expirací a při ní, výpadek, neplatný zdroj, verzi a URL, dostupné a chybějící údaje a řazení podle celku a týdne. Měsíc je jako v Electronu v souhrnu. Prošlo všech 27 testů community:: včetně živého katalogu a místních snímků a Clippy pro Wasm. Uplynutí 15 minut v otevřeném okně nebylo ručně měřeno.
- Odkazy a sdílení. only_known_destinations_can_be_requested a author_links_only_accept_https_and_single_addresses ověřují pevné cíle a kontakty autorů. Šest testů share:: a nativní Clippy prošly. U místního souboru a simulovaného čtení z Affinity obsahuje URL pouze titulek, tělo s kódem jde do simulované schránky. Obecná šablona odpovídá souboru contribute-script.md v komunitním repozitáři. Testy neotevřely prohlížeč, neměnily systémovou schránku a nic neodeslaly.
- ASM Folder Check na macOS. Nativní výběr přidal Watched a přepnul výchozí MyScripts na Primary bez přesunu. Náhled správně uvedl 0 a 1 skript. Po načtení byl jeden skript v každé záložce. Finder zobrazil PrimaryProbe.js po otevření hlavní složky a FolderProbe.js po otevření sledované složky z nastavení i řádku. Konfigurace i oba soubory odpovídaly výběru. Všech pět testů relocation včetně reálného druhého disku prošlo. Po vizuální kontrole upraveny rozestupy sloupců a tlačítek, Clippy pro Wasm prošlo.
- ASM Narrow Check a ASM Inspector Check v nativním okně 960 × 640. U dlouhé cesty jsou akce Otevřít a Odebrat spolu. Po opravě zalamování dlouhý název ve sledované knihovně nepřekrývá další sloupce. Syntetická lokální verze Bento Box Generator 1.1 zobrazila náhledy 16:9, autora, kategorii a stav. Tlačítko detailu otevřelo potvrzení změny na 1.3 s upozorněním na ruční odstranění staré instalace. Dialog zrušen bez zápisu. Následně opraven styl tlačítka v řádku, kontrola Clippy pro Wasm prošla.

### Kontrola Oblíbených a aktualizací na macOS

- Izolovaný profil, čeština, světlý motiv, 960 × 640, otevřené podrobnosti. Dvě hvězdičky zobrazily jednu místní a jednu komunitní položku. Kliknutí na Markdown import to text frame otevřelo odpovídající výsledek v Komunitě. Ověřeno také oddělení komunitní sekce v mřížce.
- Ze tří aktualizací hledání Bento vybralo jednu. Dialog správně zobrazil v0.1 → v1.3 a upozornění pro nainstalovaný skript. Zavřeno bez instalace. Po úpravě rozložení se v kompaktním režimu vešly všechny tři názvy na jeden řádek a obnovení nepřekrývalo hledání. Filtr bez výsledků zobrazil „Výběru neodpovídá žádný skript.“

### Editor na macOS v okně 960 × 640

- Syntetický soubor Long.js (684 048 bajtů, CRLF, 12 002 řádků). Cmd+F a dotaz „PŘÍLIŠ žluťoučký 🐈“ našel jediný výskyt na konci. Zobrazení se posunulo na správný řádek a po Escape nativní výběr přesně pokryl nalezený text. Nad 512 KiB zůstává syntaxe jednobarevná, hledání dál zvýrazňuje aktuální shodu.
- Samostatný profil s dlouhým jménem a českými znaky. Záhlaví po úpravě zkracuje název výpustkou a přesouvá ovládání na další řádek. Plný název zůstal v editovatelném poli.
- Při deseti souběžných spojeních testovacích aplikací s Affinity vypršely čtyři živé testy MCP. Po ukončení tří instancí prošlo všech 22 testů asm-affinity bez restartu Affinity. Není tím potvrzen pevný limit připojení.
- Nativní IME má při skládání textu přednost před zvýrazněním. Fyzické zadání přes IME zbývá ověřit.

### Životnost připojení MCP

Po 120 sekundách bez požadavků klient zahodí nečinné SSE spojení. Časovač čeká na dokončení aktivní operace a kontroluje identitu relace. Test živého Affinity se zkrácenou lhůtou ověřil opětovné načtení knihovny po uvolnění spojení. Simulovaný server ověřil obnovu lhůty, přechod na další adresu i zachování obou chyb. Celá nativní sada včetně volitelných testů prošla sériově (35 + 2 + 25 + 79 + 1).

### Metadata skriptů pouze v Affinity

Na macOS načteno 118 názvů z běžícího Affinity. V pohledu Jen v Affinity se řádek Custom Gradient Map shodoval s popisem v detailu, který navíc zobrazil autora a verzi. Ověřeno po filtrování i přepnutí do prázdné místní knihovny a zpět. Řádky žádají hlavičku až při vstupu do viditelné oblasti, detail sdílí stejný výsledek. Po vizuální kontrole upraveno odsazení popisu a stavu pro řádky bez hvězdičky.

### Jazyk při prvním spuštění

- Nový profil ukládá systémový jazyk při prvním načtení bez přepisu existujících předvoleb. Testy pokrývají změnu systémového prostředí, platné i neplatné hodnoty z Electronu, varianty čínštiny a anglickou náhradu pro jednotlivé chybějící klíče. Kontrola úplnosti všech osmi slovníků pracuje přímo s JSON.
- Čistý testovací profil na macOS, 960 × 640. Při startu angličtina a tmavý motiv se zapnutým Liquid Glass. Přepnutí na němčinu okamžitě změnilo nastavení, knihovnu i boční lištu a zůstalo po restartu. V německém pohledu Nur in Affinity ověřeno také zarovnání popisu a stavu s názvem řádku bez hvězdičky.

### Jednotlivý import a oprava názvu při kolizi

V dialogu macOS ověřen výběr kopie Export JPEG with File Size Limit.afscript a předvyplnění obou polí. Název Duplicate narazil na existující soubor, dialog zachoval vyplněný popis. Po opravě na JPEG test se v testovacím profilu objevil jpeg-test.js s českým popisem. Existující soubor a archiv zůstaly beze změny. Testy ověřily zachování původního těla afscript, licence, BOM, CRLF, autora a verze v JS, hromadný import a odmítnutí staré volby. Nativní sada 148/148. Uložení na disk a instalace jsou oddělené kroky, zápis do živého Affinity se při této kontrole neprováděl.

### Instalace místních a sledovaných skriptů

Před potvrzením se vybraný řádek ověří proti aktuálnímu souboru a vytvoří se SHA-256 obsahu. Po potvrzení aplikace znovu načte soubor, u sledovaných cest i registraci složky. Instalace při importu použije otisk uloženého skriptu. Změna obsahu nebo názvu zastaví instalaci před požadavkem na MCP. Záměna kódu při stejné délce a názvu, odebrání sledované složky, přesná shoda odeslaných dat a jediný zápis ověřeny na dočasných souborech a simulovaném HTTP/SSE serveru. Do živé knihovny se nezapisovalo. Nativní sada 151/151, oba běhy Clippy bez varování.

### Průběh načítání dokumentace

Test live_complete_sdk při čtení skutečného SDK vzorkoval stav během načítání, kontroloval neklesající počet hotových témat, shodu celkového počtu se snímkem i vynulování po dokončení. Test cancellation_releases_progress_before_next_snapshot ověřil vyčištění při zrušení budoucí úlohy. UI drží nejvýše jeden dotaz na průběh pro aktuální operaci a po ukončení ignoruje opožděnou odpověď.

### Komunitní přenos a stav knihovny

- macOS, 1320 × 860, čeština. Markdown import to text frame ve stejné místní verzi i Smart JPEG export ve sledované složce ukázaly stav V knihovně. Detail místního skriptu ponechal možnost běhu bez instalace. Bento Box Generator v0.1 nabídl aktualizaci na kartě i v doporučených skriptech.
- Deset testů přenosu včetně místní kopie katalogu prošlo. Ověřený obsah se pro kontrolu před spuštěním načítá jednou. Vadný kontrolní součet nepředá zdroj k revizi, zápisu ani instalaci. Existující soubor zabrání požadavku na vydání. Soubor vytvořený v průběhu přenosu zůstává zachován. Simulovaná instalace přijala stejný obsah jako místní soubor i s metadaty. Při chybě instalace zůstala místní kopie dostupná.
- Přenosy byly ověřeny s náhradou sítě a instalace, běh a náhled samostatně přes MCP. Žádný komunitní skript nebyl spuštěn v uživatelově dokumentu.

- V samostatném profilu na macOS se katalog obnovil po přidání i odebrání repozitáře bez restartu. Při chybě 404 druhého zdroje zůstaly dostupné skripty hlavního katalogu. Test `committed_repository_change_cancels_waiting_loads_only` ověřuje, že čekající načítání se zruší až po úspěšném zápisu změny zdrojů.
- V testovací aplikaci na macOS Enter uvnitř `{}` přesunul kurzor na odsazený řádek. Po vložení znaku a výběru celého bloku fungovaly Tab, Cmd+Z, Cmd+Shift+Z a Shift+Tab. Cmd+S uložilo přesně tři očekávané řádky včetně dvou mezer. Pokud WebView nepodporuje příkaz pro vložení textu, editor použije přímou náhradu výběru bez záruky historie změn.
- Při importu vzniká záloha ze stejných bajtů jako načtené nastavení. Před zveřejněním profilu se ověří, že se původní konfigurace nezměnila. Testy pokrývají přesný obsah zálohy, odmítnutí symlinků profilu a značky na macOS, záměnu zdroje, blokování zápisu a přepnutí zpět. Kontrola konfigurace nezamyká externí adresáře proti úpravám v Electronu.
- Souběžné zápisy dvou procesů Tauri chrání zámek složky po dobu ukládání, zálohování, přejmenování a přesunu do koše. Přesun knihovny zamyká zdroj i cíl. Na macOS prošel samostatný proces i test přes dva svazky. Windows používá soubor v dočasné složce uživatele a vyžaduje ověření. Původní Electron tento protokol nepoužívá a jeho automatické odesílání do Affinity je stále rizikem pro sdílené složky.
- Při zápisu do knihovny Tauri ověřuje aktivní zámky Chromium u obou známých profilů a porovnává hlavní i sledované složky. Na macOS test izolovaného Electronu spuštěného přes npm po otevření úložiště potvrdil odmítnutí zápisu do MyScripts a kontrolu sledované složky. Čtení a práce mimo sdílené složky zůstávají dostupné. Test se samostatným procesem ověřuje také uvolnění zámku.
- Omezení souběhu. Při pomalém startu Electronu ještě před otevřením úložiště zápis prošel. Electron zapíná sledování před načtením stránky. Detekce také nezahrnuje nestandardní userData a nenahrazuje společný zámek. Před změnami sdílené knihovny starší verzi ukončete. Windows a Linux dosud neověřeny.
- Doplnění k souběžnému startu. U složek sdílených podle konfigurace obou standardních profilů se před zápisem bez aktivního zámku kontroluje cesta běžícího procesu. Identifikace používá jméno aplikace a app.asar nebo lokální Electron s manifestem Script Manageru. Na macOS při npm run start v izolovaném profilu odmítl skutečný pokus o zápis do MyScripts ještě před vznikem obou souborů LOCK a poté znovu po otevření úložiště. Sledovaná složka byla také chráněná, nesdílená dostupná. Jde o kontrolu před zápisem, která nezachytí proces spuštěný až po ní. Nestandardní umístění profilů ani přejmenované binárky nelze spolehlivě zjistit.
- WebView používá explicitní pravidla pro navigaci a nová okna. Test only_embedded_document_and_fragment_navigation prověřuje místní adresy pro obě varianty Tauri a odmítnutí ostatních dokumentů. CSP zakazuje formulářové cíle, objekty, vložené rámce a změnu základní URL. V samostatném macOS balíčku 960 × 640 se otevřely knihovna, nastavení, editor a komunitní katalog se skutečnými položkami. Adresa zůstala tauri://localhost/ a Affinity vrátilo 118 skriptů.
- Ubuntu 24.04 ARM64 v QEMU na macOS, WebKitGTK 2.52.6 a Rust 1.100.1. Kompilace nativní části s CARGO_NET_OFFLINE=true a WASM sestaveným na macOS. Opraven výpadek detekce při shodných časech změny adresáře. Všechny tři testy sledování souborů prošly na Ubuntu i macOS.
- Na Ubuntu prošlo 146 běžných testů a obě kontroly obsahu ui/dist. Samostatnou debug aplikaci jsem spustil v odděleném síťovém prostoru bez síťových rozhraní kromě vypnuté smyčky. Xvfb a AT-SPI potvrdily odpojené Affinity a editovatelné pole JavaScript po přepnutí do editoru. Testovací aplikace se ukončila. Tento běh neověřuje AppImage ani grafickou akceleraci.
- Ubuntu 24.04 ARM64 v QEMU. Tauri CLI 2.13.1 vytvořilo testovací AppImage s identifikátorem com.example.affinityscriptmanager a předem sestaveným WASM. Oba způsoby spuštění bez sítě (rozbalení a FUSE) prošly testem odpojeného stavu a editovatelného pole. Ověřeno i přímo příkazem z workflow se změnou cesty na debug balíček. Po ukončení nezůstal připojený obraz ani aplikace. Xvfb nemá DRI3 a balíček hlásil chybějící GStreamer appsink. Přehrávání médií není součástí tohoto testu.
- Optimalizovaný AppImage ARM64 z Ubuntu prošel stejným offline testem při rozbalení i při připojení přes FUSE. Kontrolní součet po přenosu na hostitele odpovídá originálu (SHA-256 dd40eacb2ffbe4ae7a27083a2ffe00a2390e569468aeb744ee30b8fb0b8b1138). V obou sestaveních byl použit předem sestavený WASM z macOS, bez Node v Ubuntu. Zůstává ověření linuxového x64 a sestavení UI přímo na Linuxu.
- Čisté sestavení na Ubuntu 24.04 ARM64 z revize ecf1743. Archiv obsahoval Rust workspace, vstupní soubory rozhraní, témata, překlady, obrázky, kontrolní součty a build.sh. Před spuštěním neexistoval ui/dist a nebyl dostupný Node ani npm. Rust 1.100.1, Trunk 0.22.3 a Tauri CLI 2.13.1 přes bash build.sh native vytvořily WASM a release AppImage. Prošly oba testy packaging a přesný krok workflow včetně kontroly odpojeného stavu, editoru a FUSE bez sítě. SHA-256 po přenosu 698c48e654a5751cb2507d7f46d09ee5b7d67cd8775a0299d30f0445fc43bfe8. Zůstává Linux x64.
- Na Ubuntu ARM64 prošel cargo check --all-targets pro x86_64-pc-windows-gnu a aarch64-pc-windows-gnullvm bez asm-ui. Oba release instalátory NSIS prošly kontrolou 7z a extrakcí. x64 EXE se lišil od původní binárky pouze třemi bajty značky Tauri UNK → NSS. Oba programy vyžadují WebView2Loader.dll. Bundler 2.11.1 ji automaticky přidal jen pro GNU. Opravené balení LLVM-MinGW přes scripts/windows-arm64-cross.sh ověřilo přítomnost správné DLL a architekturu ARM64 obou souborů. Ověřené SHA-256 instalátorů x64 6f610a6259975669f8faeb28172615e46dcad65f914824e92fb7d6ce8331f520 a ARM64 246b00f5796fb68477dc9c8f9fb1eff525805cf54e81fb6faabc021385d512f8. Nepodepsané testovací sestavení. Kompilace MSVC na Ubuntu skončila na chybějícím lib.exe. Nativní instalace, běh WebView2 a spojení s Affinity na Windows dosud neověřeny.

- SDK. Při opuštění dokumentace se ruší příprava vyhledávání a exportu. Pozdní zrušení nesmí ovlivnit novější požadavek. Test live_complete_sdk na macOS přerušil stahování uprostřed čtení z reálného Affinity, ověřil zachování předchozí kopie v dočasném profilu a nulový průběh. Nový požadavek získal všech 108 témat, vyhledal nodes.js a vyexportoval 1 276 343 bajtů Markdownu. Šest testů jádra včetně starší offline kopie, tři testy služby a Clippy pro UI i aplikaci prošly.
- V samostatném profilu na macOS (960 × 640) jsem při průběhu 7/108 přepnul z dokumentace do My Scripts. Dialog se neotevřel. Po návratu a novém spuštění exportu obsahoval sdk_docs_snapshot.json všech 108 témat. Systém nabídl Affinity-SDK-3.3.4.5118.md a po zrušení dialogu bylo tlačítko exportu znovu aktivní.
- Aktualizace aplikace. UI a nativní balíček dědí verzi z workspace. Po sestavení macOS debug aplikace měl CFBundleShortVersionString hodnotu 2.0.0-alpha.1. Testy stable_upgrade_only, live_release a oba testy překladů prošly. Při startu i ručně se po zjištění vyšší stabilní verze zobrazí systémový dotaz. Po odmítnutí zůstává tlačítko v liště. Electron i Tauri odkazují na stránku vydání bez skládání názvu instalátoru. Na macOS v izolované kopii s verzí 0.0.1 nabídl GitHub při startu i ruční kontrole verzi 1.4.2. V obou případech jsem zvolil Cancel. Kontrola při 960 × 640 odhalila oříznutý text aktualizace. Po opravě jsem v My Scripts i Community ověřil kulatou ikonu a přístupný název „Update to v1.4.2“. Cílovou adresu ověřuje only_known_destinations_can_be_requested, instalaci nové verze jsem nespouštěl.
- Index místní knihovny a sledovaných složek. Oznámení zápisu zneplatní metadata i při stejné velikosti a stejných časových údajích. Přejmenování zahrne oba názvy. Při ztrátě přesného seznamu změn se po požadavku systému na nový průchod vyčistí oba indexy. Na macOS prošly dva testy indexu a čtyři testy sledování složek včetně simulace shodných časových údajů a přepnutí profilu. Pokud systém neoznámí zápis a zároveň se nezmění žádný sledovaný údaj souboru, index změnu stále nerozpozná.
- Výkon indexu. Test large_library_keeps_hot_metadata_across_scans při druhém průchodu stejnými 4 097 místními skripty naměřil před opravou 4 097 čtení obsahu a poté jedno. Kontrola údajů souborového systému probíhá dál pro každý soubor. Limit 4 096 záznamů na index zůstal zachovaný. Další test ověřil dvě sledované složky se stejným názvem souboru a uvolnění záznamu po odebrání jedné složky.
- Porovnání hlaviček. Na 204 souborech z Affinity-Community-Scripts/scripts se jméno, verze, autor a popis z původního úplného čtení v Electronu shodovaly s oběma režimy Rustu. Samostatné příklady odhalily a po opravě pokrývají hranici 4 096 jednotek UTF-16 pro místní soubory, úplné čtení sledovaných hlaviček, CR, U+2028, U+2029 a nejvýše jednu volitelnou hvězdičku před polem. Obě verze vybírají soubory s malou příponou .js.
- Nečitelný místní skript. V dočasné knihovně na macOS před opravou selhal celý výpis s PermissionDenied. Po opravě při chybě čtení hlavičky zůstane řádek s názvem odvozeným ze souboru bez zápisu do cache. Test ověřil čitelný sousední skript, odmítnutí instalace i mazání před předáním do koše, chybu při čtení sledovaného skriptu a obnovení názvu po vrácení oprávnění.
- Kontrola knihovny na macOS po změnách indexu. Dva průchody cargo test --workspace --exclude asm-ui -- --include-ignored --test-threads=1, každý se 176 úspěšnými testy bez vynechaných případů. Ve druhém běhu edit_save_run_preview_reopen načetl řádek přes local_listing, odmítl stejně dlouhý změněný obsah při prvním potvrzení a po druhém ověření spustil v Affinity pouze konzolový výpis. Po otevření knihovny znovu ověřil upravený kód. Test local_and_watched_installs_bind_to_the_confirmed_revision prošel s novým výpisem a simulovaným MCP bez zápisu do skutečné knihovny Affinity. Prošly také kontroly duplicit, hlaviček, přejmenování, kolizí, koše a exportu z aktuálního obsahu. Clippy nativního workspace prošlo.
- Smíšený import bez MCP. Test mixed_drop_saves_only_the_selection_and_preserves_existing_files_offline předal nativní události Tauri tři soubory (.js, .afscript, .afscripts). Ze čtyř položek vybral tři, dvě uložil a jednu shodnou přeskočil. Při opakování přeskočil i předem vytvořený soubor s jiným obsahem. Všechny vstupy zůstaly bajtově shodné. Událost byla vyvolána testem, fyzické přetažení z Finderu zbývá ověřit. Pět testů importu včetně obou originálních exportů prošlo po sjednocení zpracování řádků při úpravě názvu a popisu.
- Souhrn nového importu rozlišuje existenci workspace-v1.json od skutečně využitých nastavení. Test report_tracks_usable_workspace_values_even_when_they_match_defaults ověřil šest variant včetně prázdného exportu, samostatného sidebar-collapsed, nepoužitelných hodnot a platných hodnot shodných s výchozími. Ve všech případech zůstaly zachované čeština a tabulátory o šířce čtyři. Dříve uložené zprávy o migraci se nepřepisují.
- Editor v Rustu. Cmd/Ctrl + / přepíná řádkové komentáře. V izolovaném macOS profilu jsem ověřil dva řádky s emoji, českou diakritikou a různým odsazením. Funguje numerické lomítko i fyzická klávesa Slash na českém rozložení. Opakování zkratky obnovilo původní text a zrušilo příznak změny. Undo i Redo upravily celý blok jedním krokem. Po Redo WebKit ponechal pouze kurzor na posledním řádku, pro další úpravu celého bloku bylo nutné výběr obnovit.
- Editor a knihovna na macOS, samostatný profil. Po otevření CommentTest.js z detailu jsem vložil konzolový výpis přes schránku, uložil Cmd+S a upravil bez uložení. Dialog, konzole i editor ukázaly neuloženou variantu, Affinity vrátilo náhled aktivního dokumentu. Cmd+Q vyžádalo souhlas se zahozením úprav. Po restartu se otevřel uložený text. Druhý průchod po opravě ověřil zmizení potvrzení uložení při editaci, zachování posledního výstupu konzole po další úpravě a přesnou shodu bajtů uloženého skriptu po ukončení.
- Distribuce. Čtyři testy indexu a dvanáct testů přenosu prošly. Přesměrování na GitHub servery pro release soubory přijímá pouze oficiální release cesta. Při chybě přenosu lze použít raw kopii se stejným SHA-256. Neshoda obsahu při Update i UpdateInstall zastavila přenos před zápisem, zachovala původní soubor i existující zálohu a nevolala instalaci. Testy žádný veřejný release soubor nestahovaly. Místní snímek ověřil 200 z 202 položek, v distribučním indexu chyběly hangingcharsandprepositions a betterfilltext.
- Jednotlivé a hromadné aktualizace sdílejí apply_batch. Test šesti položek ověřil pořadí a výsledky pro neuložené změny, chybu stažení, nedostupný disk, výpadek Affinity, již instalovaný skript a úspěch. První tři soubory zůstaly původní bez nové zálohy, další tři měly novou verzi a přesnou původní koncovku v .bak. Test použil skutečný zápis do dočasné knihovny a simulované stažení a instalaci. Prošlo všech 13 testů přenosu včetně místního katalogu, Clippy i release sestavení UI. Posouvání ověřeno na macOS v okně 960 × 640.
- Dva vizuální průchody s 27 aktualizacemi v izolované knihovně. Po otevření dialogu byly testovací soubory přesunuty mimo knihovnu. Po opravě je upozornění vidět celé, název je v každém výsledku pouze jednou a poslední výsledek je čitelný nad pevným tlačítkem Hotovo. Test missing_update_target_never_starts_a_download potvrdil, že chybějící soubor nevyvolá stažení ani instalaci. Všech 14 testů přenosu a Clippy UI prošlo.
- Katalog s nedostupným zdrojem zůstává v paměti 30 sekund, aby každá další položka dávky neopakovala čekání na výpadek. Ruční obnova načte registry i index ihned a znovu prověří soubory vlastních zdrojů. Simulace dvou registrů ověřila zachování dostupného zdroje, opakované čtení bez síťových požadavků, odstranění chyby po obnově i nově chybějící soubor. Test live_catalog načetl skutečný GitHub vedle neplatného zdroje. Prošlo 7 testů služby, 16 komunitních testů jádra a Clippy nativního workspace.

### Historie a předání návrhu GitHub issue

- Na macOS prošlo 10 testů historie a sdílení včetně uložené odpovědi GitHubu, návratu ke starší verzi, zálohy, konfliktů a čtení skriptu z běžícího Affinity. Samostatně prošlo uložení kopií všech šesti dostupných revizí `gradient-tweak.js` z místního komunitního repozitáře. Pořadí a limit deseti položek ověřuje připravená odpověď s 12 revizemi a nedostupným třetím souborem.
- Místní i Affinity skript vytvářejí návrh bez tokenu. Test zachycuje URL s jediným parametrem `title` a tělo v paměti. Prohlížeč se neotvíral a žádné issue nevzniklo. V Ubuntu ARM64 přečetl samostatný proces GTK z privátní schránky Xvfb celý návrh s testovacím kódem včetně Unicode a konců řádků. Test `isolated_clipboard_handoff` spouští i linuxová část workflow pro balíčky.

### Editor na macOS

- V testovací aplikaci 960 × 640 prošlo otevření souboru o 1 502 řádcích, Cmd+F na poslední řádek, přepnutí na jiný soubor se shodným obsahem, návrat na začátek, vložení Unicode ze schránky a undo. Původní soubory zůstaly bajtově shodné. Nový skript dostal fokus do názvu a Cmd+S jej uložilo.
- Samostatná kontrola ve WKWebView s CSS aplikace ověřila 120 kombinací šířky, písma, tabulátorů, Unicode, zalamování a konce souboru. Podklad převzal oba posuny textového pole s odchylkou nejvýše 1 px. Bez zalamování měl podklad o 16 px delší vodorovný rozsah.
- Na rozdíl od Ace používá editor nativní textové pole s vrstvou zvýraznění. Nad 512 KiB nebo 5 000 tokenů zobrazí prostý text. Chybí číslování řádků a skládání bloků.
- Ověření kompozice v macOS WebKitu s českou klávesnicí. Samostatný háček byl vidět podtržený, před potvrzením neměnil stav souboru. Backspace jej zrušil, potvrzení ň zapnulo indikátor změny. Shift+šipka a následná kompozice nahradila ň za ž. Cmd+S zachovalo fokus a soubor obsahoval přesně `// čřšž` v UTF-8. V předchozím sestavení se při jednom sledu kláves objevil řídicí znak U+001C, při opakování včetně nového sestavení se jej nepodařilo reprodukovat. Test pokrývá nativní kompozici českých znaků, výběr kandidátů v asijských IME nebyl ověřen.

### Odpojení vlastní knihovny

- Test dočasně přejmenoval cílovou složku mezi výběrem cesty a uložením. Před opravou ji stahování znovu vytvořilo. Nyní se automaticky vytváří jen výchozí `MyScripts` v profilu. Ostatní operace otevírají existující knihovnu a po načtení z Affinity se znovu kontroluje cílová cesta.
- Import profilu s nedostupným vlastním adresářem zachoval jeho cestu. Test návratu složky ověřil obnovení sledování a načtení seznamu souborů. Další testy ověřily odmítnutí poškozeného nastavení a chybějící konfigurace importovaného profilu. Šlo o simulaci dostupnosti adresáře, fyzický disk zůstal připojený.
- Na macOS prošlo 44 testů profilů, přenosů, importu, sledování a komunity včetně čtení z běžícího Affinity do dočasného adresáře.

### Zapnutí sledování během zápisu

- Tauri po přípravě dočasného souboru znovu kontroluje, zda stejnou složku nesleduje stará verze. Při přesunu celé knihovny kontroluje zdroj i cíl po přípravě kopií a před uložením nové konfigurace.
- V testu se dvěma procesy držel rodič zámek odpovídající úložišti Chromium a cílová složka se objevila ve sledovaných adresářích až po nahrazení souborů. Před opravou přesun pokračoval, po opravě vrátil `WouldBlock`, obnovil původní obsah a nepřepnul profil. Prošlo 30 testů knihovny, přesunů, migrace a souběhu včetně dvou svazků na macOS.
- Starší vydání nesdílejí s Tauri zámek. Kontroly omezují časové okno pro souběh, spuštění po poslední kontrole ani případný přenos do Affinity provedený starou verzí nelze spolehlivě vyloučit nebo vzít zpět.

### Stav Affinity a historie kontrol

- Živý test `live_read_only` na macOS načetl verzi a oprávnění z Affinity. Test SSE rozlišuje odmítnutí nástroje, chybná data oprávnění a ztracené spojení. Testy jádra kontrolují příslušnost Plochy pod povolený kořen i vypnutý přístup k souborům.
- Na Ubuntu ARM64 v izolované síti přežil protokol návrat z editoru. Po zadání `warn` se zobrazila dvě varování ze dvou návštěv. Log v paměti okna uchovává nejvýše 20 událostí. Po spuštění místního SSE serveru a opakování kontroly WebKitGTK zobrazil verzi, odezvu, oprávnění, kořen, cestu Plochy i upozornění na jiná oprávnění uložených skriptů. V postranní liště se obnovil počet skriptů.
- Automatický test odpojení a následného připojení prošel v aktuálním linuxovém debug sestavení a na dříve sestaveném AppImage v režimech FUSE i rozbalení. Test používá lokální simulaci, skutečné Affinity v Linuxu neběželo. Vizuální ověření nového logu v macOS odloženo kvůli zamčené obrazovce.

### Obnova navigace po restartu

- Ubuntu ARM64, WebKitGTK. V samostatném profilu tlačítko sbalilo lištu a uložilo stav. Test mezi spuštěními měnil pouze hodnotu `start` v uložených předvolbách. Po pěti restartech seděl nadpis i rozměr sbalené navigace pro My Scripts, Favorites, Updates, Community a Code Editor. Ověřeno v aktuálním debug sestavení a v dříve sestaveném AppImage přes FUSE. Převod předvoleb z Electronu samostatně pokrývají testy Rustu.
- Na snímcích aktuálního sestavení se po najetí na Community a po Tab na My Scripts zobrazily popisky mimo sbalenou lištu bez vodorovného posuvníku. Kontrola vzhledu na macOS a Windows zbývá.

### Přepínání při čekání na náhled

- Na Ubuntu ARM64 v izolované síti test WebKitGTK zadrží odpověď MCP na dotaz na aktivní dokument. Otevře stav Affinity, vrátí se do editoru a vyžádá další náhled. První odpověď uvolní až po přijetí druhého dotazu. Každé spojení SSE má vlastní frontu.
- Se starším WASM bez rušení nový dotaz čekal na uvolnění první odpovědi po 20 s. Po čistém sestavení UI prošly oba běhy za 0,22 a 0,25 s od začátku přepnutí po opětovné povolení tlačítka včetně režie AT-SPI. Druhý běh zahrnoval i předchozí import přetažením. Jde o regresní test s místním serverem, srovnání latence s Electronem zůstává otevřené.
- Ubuntu ARM64, WebKitGTK v Xvfb 1600 × 1000, izolovaná síť a testovací MCP. Při samostatném zadržení seznamu témat, verze SDK a článku se po změně stránky požadavek na náhled pokaždé dostal na server před uvolněním odpovědi. Po návratu prošlo otevření článku i návrat na seznam. Kontrola obou nadpisů přes AT-SPI a snímek odhalily a po opravě ověřily skrytý název souboru i nadpis Markdownu. Stejný běh zahrnoval import přetažením.

### Srovnání s Electronem na Linuxu ARM64

Měření na zdrojích `d0181d6`, stejná virtuální Ubuntu 24.04 ARM64 se 4 CPU a 8 GiB paměti. Electron 1.4.2 byl sestaven z aktuálního rendereru přes `npm run build:linux:arm64` v čisté kopii bez Rustu. Tauri 2.0.0-alpha.1 přes `bash build.sh native`. Třetí varianta mění pouze volbu Trunku `data-no-demangle`, takže wasm-bindgen nerozepisuje dlouhé názvy funkcí. Velikost se týká komprimovaného AppImage. Časy jsou pro rozbalené balíčky přes AppRun, u Electronu se standardním pomocným programem chrome-sandbox. Nezahrnují připojení obrazu.

| Medián | Electron | Tauri před úpravou | Tauri s kratšími názvy |
| --- | ---: | ---: | ---: |
| AppImage v MiB | 132,22 | 84,09 | 84,27 |
| První start v ms | 8076 | 2783 | 1979 |
| Opakovaný start v ms | 352 | 1384 | 954 |
| Součet RSS po prvním startu v MiB | 644,6 | 695,1 | 648,2 |
| Součet RSS po opakovaném startu v MiB | 636,4 | 664,3 | 618,4 |
| První otevření editoru po opakovaném startu v ms | 11,5 | 68,5 | 63,0 |
| Další otevření editoru po opakovaném startu v ms | 17,3 | 39,5 | 41,4 |
| Zpět do knihovny po opakovaném startu v ms | 22,9 | 36,2 | 33,4 |

- Každá varianta absolvovala třikrát dvojici spuštění. První start s novým profilem a požadavkem POSIX_FADV_DONTNEED pro soubory rozbalené aplikace, druhý se stejným profilem a teplou mezipamětí. Hostitelská a systémová cache zůstala zachována. První start je jen aproximace studeného startu. Rozptyl byl značný, u Electronu 2242 až 9083 ms. Pořadí dvojic bylo Electron, Tauri, Tauri, Electron, Electron, Tauri a poté třikrát upravené Tauri.
- Oddělená síť bez Affinity, angličtina, výchozí motiv, jediný soubor PerfProbe.js. Xvfb 1600 × 1000 bez akcelerace, okno 1320 × 860. Od vytvoření procesu do vykreslení názvu v řádku knihovny. Po 1,5 s součet RSS procesu a všech jeho potomků, sdílené stránky se započítávají vícekrát.
- Čtyři přechody do editoru a zpět při každém spuštění. XTest vyslal kliknutí, GDK po 5 ms sledovalo název skriptu v knihovně nebo zelené tlačítko New Script. Jde o čas do viditelného prvku, nikoli do dokončení všech operací. Electron načetl první skript automaticky, Tauri při tomto měření otevřelo prázdný editor. Následná úprava editoru níže není zahrnuta v těchto časech.
- Upravený WASM má na Ubuntu 8 954 196 bajtů. Opakované spuštění a RSS se ve vzorku zlepšily, samotné přechody zůstaly pomalejší než v Electronu. Čísla nelze přenášet na macOS nebo Windows.

### Výchozí soubor editoru

- Při vstupu do prázdného editoru se načte první lokální soubor podle pořadí knihovny. Existující dokument, rozepsaný návrh a výběr z Affinity mají přednost. Pokud při spuštění stále běží čtení knihovny, editor počká na dokončení aktuálního požadavku.
- Ověřeno na Ubuntu ARM64 v izolovaném WebKitGTK s optimalizovaným WASM. Po importu tří souborů test porovnal název a obsah prvního souboru, napsal znak klávesnicí, přešel na Useful links a po návratu ověřil zachování změny i původního obsahu na disku. Po restartu s Code Editor jako výchozí stránkou se otevřel nově přidaný první soubor.

### Zrušení čtení při přepnutí stránky

- Zpožděný náhled, kontrola stavu, metadata skriptů, seznam SDK, kontrola verze i otevření článku v izolovaném WebKitGTK. Další náhled dosáhl testovacího MCP před uvolněním každé zadržené odpovědi. Prošel také návrat do rozepsaného editoru a spuštění z pěti uložených stránek. Porovnání časů s Electronem je v části o Linuxu ARM64 výše.
- Dočasné požadavky na historii a statistiky končí s panelem. Test Rustu na macOS i Ubuntu ověřil uvolnění zámku při zrušení historie a nezávislost ostatních panelů. Časovače statistik, carouselu a průběhu končí při zániku komponent. Editor slučuje posun při překreslení do jediné operace za snímek a po zavření ji přeskočí.
- Sledování souborů, knihovna a sdílený katalog zůstávají platné napříč stránkami. Přechod mezi stránkami nepřerušuje ukládání, instalaci ani provádění skriptu.

### Snímky pro porovnání s Electronem

- Místní galerie `.codex/baseline/linux-arm64/index.html` obsahuje 96 snímků PNG. Soubory zůstávají mimo Git jako předchozí reference. Každá verze má devět hlavních stránek a tři další panely nastavení v tmavém i světlém režimu při 960 × 640 a 1320 × 860. Hlášení problémů je externí odkaz bez vlastní stránky.
- Původní běh přes `npm run start` je popsaný výše. Pro srovnání v jednom prostředí byly použity Electron 1.4.2 ze zdrojů `d0181d6` a Tauri `289871b` s optimalizovaným WASM, oba v Xvfb na Ubuntu ARM64. Osm stejných místních skriptů, angličtina a odpojená síť. Komunita a dokumentace tedy ukazují chování bez serveru. Velikost je rozměr okna včetně linuxové nabídky Electronu. U všech 96 souborů byla ověřena jedinečnost, rozměry, motiv a aktivní stránka včetně panelu nastavení.
- Po vizuální kontrole byla polovina galerie s Tauri znovu pořízena nad `80dcce1`. Znovu prošla kontrola všech 96 obrázků. Při odpojení jsou v seznamu a detailu stejné stavové údaje a v širším okně je vidět i verze v řádku. Kliknutí na upozornění otevřelo stav Affinity. V komunitě se při výpadku zobrazí důvod a doporučený postup bez zavádějící informace o prázdné kategorii.

### Detaily a licence ikon

- Na macOS v izolovaném WKWebView se styly projektu se při přepnutí efektu ve světlém i tmavém motivu původně měnily čtyři prvky komunitního detailu. Po opravě prošlo 20 porovnání vypočteného pozadí, stínu a rozostření. Tlačítko mimo detail reagovalo na přepnutí, oba detaily, přepínač a barevná tlačítka zůstaly stejné. Šlo o kontrolu vzorku prvků bez otevření okna aplikace.
- Test balíčku kontroluje shodu licence Lucide a čtyř lokálních obrázků se zdrojovými soubory. Všechny čtyři testy balíčku prošly s výstupem Trunk v režimu release. Samostatný pokus s chybějící licencí selhal na kontrole její přítomnosti.

### Vývojové spuštění bez serveru

- Tauri CLI 2.13.1 při původním vývojovém příkazu spustilo HTTP server na portu 1430. Pravidla navigace dovolují jen lokální dokument aplikace. Proces zůstal běžet bez inicializace profilu. Příkaz `cargo tauri dev --no-watch --no-dev-server` načetl zabalené UI bez rozšíření oprávnění.
- Na macOS arm64 prošlo přechodné `npm start` i přímý příkaz Cargo ve zvláštním čistém sparse checkoutu revize `422ad8e` bez zdrojů Electronu a npm manifestů. Node a npm nebyly v PATH, Cargo používalo sdílenou mezipaměť. Skryté okno v novém profilu po načtení WebView vytvořilo knihovnu a předvolby s tmavým motivem a zapnutým sklem. Kontrola přes `.github/tests/macos-dev.py` prošla při druhém spuštění v dalším izolovaném profilu. Po testech nezůstal spuštěný vývojový proces.

### Výpadek a změna knihovny MCP

Na Ubuntu ARM64 s WebKitGTK prošly dvě varianty testu nativní debug aplikace s optimalizovaným WASM. V izolované síti se připojila k testovacímu SSE serveru na `127.0.0.1:6767`. Po jeho ukončení zobrazil panel Affinity Status odpojení. Po volbě Check again se klient připojil na `[::1]:6767`, patička i záložka zobrazily dvě položky a aplikace vyžádala metadata obou nových skriptů. V průchodu s importem zůstal rozepsaný text v editoru a obsah souboru na disku se nezměnil. Druhý průchod ověřil pět úvodních stránek a obnovu profilu. Restart skutečné aplikace Affinity je samostatný neověřený případ.

### Sledování při změně hlavní složky a odpojeném disku

Tři regresní testy na macOS před opravou selhaly. Po opravě prošlo všech osm testů `watch::tests` souběžně i jednotlivě. Opakované pokusy o připojení nedostupné složky zachovají frontu událostí z dostupné knihovny. Výměna rolí hlavní a sledované složky vyvolá nové načtení i při stejných cestách. Nahrazení adresáře na stejné cestě se na Unixu pozná podle zařízení a čísla inode. Windows porovnává číslo svazku a 128bitový identifikátor složky přes `FileIdInfo`. Pokud je nelze získat, použije čas vytvoření. V takovém případě může výměna složky při zachování času vytvoření uniknout. Na macOS prošel test přejmenování a opětovného použití cesty i osm testů sledování. Samostatný modul včetně testu s vynuceným shodným časem vytvoření prošel kontrolou typů a Clippy pro Windows x64 GNU. Spuštění na Windows zůstává otevřené. Automatický zápis do Affinity zůstává vypnutý kvůli nejednoznačné identifikaci položek v MCP.

### Návrat do knihovny a ovládání detailu

Každá ze čtyř knihoven si samostatně pamatuje výběr i zavřený detail. Před opravou se po návratu z Užitečných odkazů vybral první skript místo druhého. Dva průchody ve WebKitGTK se simulovaným MCP ověřily zachování druhého skriptu, návrat fokusu na řádek, otevření Enterem a zachování zavřeného panelu. Cíl odkazu pro hlášení problémů ověřil test only_known_destinations_can_be_requested.

### Komunitní katalog ve WebKitu

- V macOS WKWebView se sestavenými styly prošlo měření 45 náhledů ve třech režimech a pěti šířkách. Všech 15 dvojic načítacího a skutečného náhledu mělo stejnou velikost. U deseti řádků bez obrázku začínal text přímo u levého okraje obsahu.
- Na Ubuntu ARM64 v aktivním WebKitGTK s veřejným katalogem zobrazil fokus na Next obě šipky a zvýraznil pravou. Enter změnil kartu. Oblast nadpisu měla po sedmi sekundách stále stejný otisk. Po přesunu fokusu do navigace se do sedmi sekund změnila a šipky zmizely.
- Volitelný průchod `ASM_TEST_CATALOG=1` v `.github/tests/linux-webview.py` vyžaduje síť a alespoň dvě doporučené položky. Na Ubuntu prošlo přepnutí List, Compact a Grid vedle vyhledávání, otevření historie, návrat, kontrola nepřístupného pozadí, Escape a hledání bez výsledků. Samostatná vizuální kontrola potvrdila pět revizí Bento Box Generatoru, úsporné řádky po přepnutí mřížky a při vypnuté síti chybu hlavního repozitáře bez současné hlášky o prázdné kategorii.
- WKWebView s HTML vzorkem řádku knihovny ve třech režimech a dvou motivech potvrdil hvězdičku před názvem i pravý okraj aktualizace v barvě #f5a623. Řazení ověřují testy `filters_and_ranking` a `refreshing_categories_and_opening_favorites_preserve_sort`.

### Odstíny v nastavení

Na Ubuntu ARM64 reprodukoval test `check_appearance` na původním sestavení dostupný výběr odstínu i po přechodu na světlý motiv. Po opravě prošel v izolovaném WebKitGTK s `ASM_TEST_DROP=1`. Ověřil výchozí tmavý motiv Midnight bez skla, výběr Ink klávesnicí, zapnutí skla, skrytí odstínu ve světlém režimu a zachování Ink při návratu včetně hodnot uložených na disku.

V macOS WKWebView bylo na vzorku 64 řádků obecných nastavení v osmi jazycích při zvětšení 100, 125, 150 a 200 % ověřeno pět různých tmavých pozadí a jedno světlé, skrytí odstínu a šířka přepínačů. Žádný řádek nepřetékal. Test stylů přepínačů, barevných tlačítek a detailů se sklem a bez něj prošel ve dvou motivech. Kontrola WebView2 zůstává otevřená.

### První spuštění Electronu před vznikem zámku

Původní aplikace vytvoří MyScripts před zápisem konfigurace a při relativní cestě použije výchozí složku. Na macOS test `startup_before_storage_lock_protects_default_library` se samostatnou kopií testovacího procesu pod názvem staré aplikace před opravou dovolil zápis bez config.json. Po opravě rozpozná sdílenou výchozí složku i před vznikem zámku Chromium. Když je konfigurace rozepsaná a původní aplikace běží, dočasně odmítne i zápisy do neznámých složek. Jakmile je platná, blokuje jen sdílené cesty. Nejde o společný zámek obou aplikací. Spuštění staré verze mezi poslední kontrolou a zápisem zůstává možné.

Prošlo 120 testů asm-core včetně kontrol s původními archivy a druhým svazkem, dva testy překladů, formátování a Clippy pro asm-core.

### Stažení a export při změně cíle

Export načte stav cílového souboru po zavření dialogu před čtením zdroje. Během čekání na Affinity nedrží zámek knihovny. Před publikací znovu ověří identitu složky a pod zámkem porovná obsah cíle. Přenos nepřepíše mezitím změněný ani nově vytvořený skript a neobnoví smazaný soubor. Při stažení do knihovny a místním exportu kontroluje také identitu zdrojové nebo cílové knihovny.

Na macOS prošlo sedm testů `transfer::tests` včetně čtení z živého Affinity a porovnání exportu po bajtech v dočasné složce. Odpojení a výměnu složky simuloval test přejmenováním a vytvořením jiné složky na původní cestě. Prošlo formátování a Clippy pro nativní aplikaci.

### Přímý import obou místních profilů na macOS

Test `installed_profiles_round_trip_without_starting_electron` načetl obě skutečné složky v Library/Application Support a zapisoval pouze do dočasného adresáře. Profil Script Manager for Affinity měl konfiguraci bez skriptů a verzí dokumentace. U affinity-script-manager se po bajtech shodovalo všech 71 souborů MyScripts, tři soubory docs_versions, sdk_docs_snapshot.json a záloha config.json. Ani jeden profil neměl workspace-v1.json. Ověřen byl návrat na výchozí profil, nové otevření importované kopie se změněnou volbou skla a zachování původní konfigurace. Všech sedm testů profilů prošlo. Tento průchod neověřuje umístění dat na Windows.

### Přechod z linuxového Electronu

Na Ubuntu 24.04 ARM64 spustil test v izolovaném síťovém prostoru a Xvfb rozbalený AppImage Electronu 1.4.2 přes AppRun s parametrem z jeho desktopového souboru. Bez argumentu user-data-dir vytvořil v dočasném domovském adresáři `$XDG_CONFIG_HOME/affinity-script-manager/config.json` a MyScripts. Electron byl ukončen po vytvoření profilu. Běh hlásil chyby procesu GPU, neověřoval vykreslení staré aplikace.

Po doplnění testovacích dat prošlo přes nastavení Tauri přepnutí z nativního profilu, kontrola zálohy, starších klíčů oblíbených, repozitářů, nedostupné sledované složky, odsazení, sidebaru, původních bajtů skriptu i obou druhů dokumentace. Po úpravě původního skriptu a restartu se otevřela nezměněná kopie. Následoval návrat k výchozímu profilu. Kontrola proběhla také se samostatnou testovací konfigurací v aktuální debug aplikaci a v dříve sestaveném Tauri AppImage 2.0.0-alpha.1 přes FUSE. Po ukončení nezůstal připojený obraz. WebKitGTK hlásil nedostupné DRI3 a AppImage také chybějící GStreamer appsink. Čtyři testy ochrany proti souběžnému zápisu v modulu legacy prošly na Ubuntu.

### Příprava ověření dat na Windows

Do kroku Windows v tauri-packages.yml přibyl test se skutečným vydáním Electronu 1.4.2. Po kontrole SHA-256 a architektury spustí rozbalenou aplikaci bez parametru user-data-dir, najde vytvořenou konfiguraci v roamingovém profilu, přidá testovací skript a provede izolovaný import přes Rust. Poté znovu otevře původní aplikaci a porovná soubor. Nemění registraci staršího instalátoru.

Na macOS se u obou archivů z dist shodují otisky s údaji vydání. Rozbalení pomocí 7za x -t7z skončilo kódem 0 u x64 i ARM64, hlavičky PE odpovídají a oba obsahují resources/app.asar. Prošla syntaktická kontrola PowerShellu a YAML i přesný příkaz testu v Rustu na macOS. Ověření cesty userData, spuštění WebView2 a průchod na obou Windows čekají na nativní běh.

### Nejednoznačné názvy při kontrole změn

Sledování souborů i opakovaná kontrola MCP před čtením používají stejný index názvů. Při shodě podle názvu souboru bez přesné shody titulku nebo při druhé možné shodě se porovnání neprovede. Výpis pro UI zachovává pořadí a vynechá druhý výskyt stejného názvu. Před opravou simulovaný server s dvojicí Grid Tools a grid-tools.js vedl k porovnání nesprávně považovanému za jednoznačné. Po opravě všech šest nejednoznačných výpisů skončilo u list_library_scripts bez čtení či zápisu. Tím se neřeší položky, které MCP vynechá úplně (#40).

Prošlo 31 testů asm-affinity včetně živé kontroly schopností knihovny, 120 testů asm-core, dva testy překladů, Clippy pro obě knihovny a UI, formátování a sestavení UI přes Trunk.

### Samostatné sestavení AppImage bez zdrojů Electronu

Na Ubuntu 24.04 ARM64 prošlo sestavení z výběru souborů revize `05583e8` podle vzorů sparse checkout v `tauri-packages.yml`. V pracovním adresáři nebyly zdroje Electronu, npm manifesty ani předem připravený výstup Trunk. V PATH nebyly node, npm ani npx. Sestavení využilo dřívější mezipaměť Cargo. Výsledný AppImage měl SHA-256 `e67b9f809bb24b5b6fb5d5fc40106502a369231d11c4e4bd94930ebefa9b1648`. Po rozbalení odpovídala spustitelná aplikace souboru v AppDir. V obrazu nebyly nalezeny samostatné soubory JS, Electron, ASAR, node_modules ani npm manifesty.

Na stejném balíčku prošel místní běh linuxového kroku workflow v izolované síti. Ověřen start přes rozbalení i FUSE, přetažení souborů, editor, opětovné spojení s testovacím MCP, změna motivu, obnova pěti úvodních stránek, obnova po poškození JSON a migrace profilu včetně přepnutí zpět. Po prvním selhání změny odstínu čeká test před odesláním šipky na potvrzení fokusu ve WebKitu. Druhý průchod s vynucenou větví bez FUSE ověřil i opakované spouštění v režimu rozbalení. Po ukončení nezůstal připojený obraz. Xvfb neposkytuje DRI3 a při spuštění se objevilo upozornění na GStreamer appsink. GPU a přehrávání médií tím nejsou ověřeny.

Kontrola z `802f831` prošla na výstupech Trunk z Linuxu i macOS. Samostatně odmítla kopii s dodatečným řádkem JS a kopii bez stylů editoru. Kontrola porovnává výstup s HTML v témže sestavení. Neověřuje podpis původu. Původní zdroje Electronu jsou zatím v hlavním pracovním stromu kvůli zbývajícím ověřením přechodu.

### Spuštění z instalované kopie na macOS

Z archivu revize `7055eff` bez zdrojů Electronu, npm manifestů a Node v PATH vytvořil `bash build.sh all` tři obrazy DMG. Sdílená mezipaměť obsahovala staré nativní knihovny, proto byly po první chybě sestavení cíleně odstraněny výstupy asm-core a asm-affinity pro obě architektury. Potom se obě knihovny přeložily z aktuálního archivu. Prošly čtyři testy balíčku včetně kontroly integrity výstupu Trunk.

Pro každý obraz zkopíroval test do dočasného adresáře Electron 1.4.2 pro Apple Silicon, spustil jej s odděleným user-data-dir, po ukončení přidal kontrolní skript a nahradil aplikaci kopií z DMG. Po odpojení obrazu spustil instalovanou kopii s odděleným HOME. WebView vyvolal vytvoření MyScripts a zápis předvoleb s výchozím tmavým vzhledem a zapnutým sklem. Prošel ARM64, Intel přes Rosettu i obě architektury univerzálního balíčku. Po obnovení zálohy původní aplikace se shodoval obsah balíčku a Electron znovu otevřel testovací profil. Skript se nezměnil. Po testech nezůstaly připojené obrazy ani spuštěné kopie.

Kontrolní součty SHA-256 místních sestavení

- arm64 `723fb4d4ab0ae3123d075aeed90de5d50f7c80ed59d0bddd01a9fe2273713c38`
- x64 `0c5a4b9b6ba075465fe8c4f9513dcbf5cc7409e05901b4d691dbd86034cb4cf4`
- universal `16bf0f9667a5550cc63ba70cfd5659764a5706112ab8f9308108110a034c99e6`

Podpis je místní ad hoc. V klíčence nebyla dostupná platná identita Developer ID. Notarizace, Gatekeeper u staženého obrazu a fyzický Intel Mac nejsou tímto ověřené. Import profilu přes nastavení ověřují samostatné testy.

### Přímé ověření skriptu při neúplném výpisu (#40)

V detailu místního skriptu označeného jako Neověřeno lze příkazem `verify_installation` načíst skript podle titulku. Pokud Affinity odpoví přesně `Script not found`, následuje dotaz s opačnou variantou přípony .js. Jiná chyba nebo prázdný obsah kontrolu zastaví. Kladný výsledek platí do nejbližší obnovy knihovny nebo odpojení. Stejná kontrola před ruční instalací brání zápisu při shodě pod druhou variantou názvu. Při dvou záporných odpovědích stále nelze vyloučit skrytou kategorii. Všech osm překladů proto upozorňuje na kontrolu kategorií před instalací.

Před opravou test `hidden_title_with_another_extension_never_causes_an_install` zaznamenal pokus o zápis. Po opravě prošlo 234 nativních testů včetně dvou dotazů na chybějící titul ve skutečném Affinity a čtyři testy UI. Prošly Clippy a sestavení Trunk. WebKitGTK na Ubuntu ARM64 nad testovacím serverem ověřil tlačítko v detailu, dotaz na obě varianty, změnu počtu skriptů a nulový počet požadavků na instalaci. Skutečnou druhou kategorii je potřeba porovnat s panelem Skripty v Affinity.

### Příprava kontroly vzhledu na Windows

Test `.github/tests/windows-webview.ps1` ověřuje stav přepínače Liquid Glass přes UI Automation, před odesláním šipek čeká na fokus příslušného seznamu a po každé změně kontroluje uložené hodnoty. Přechází z Midnight na Ink a do světlého motivu. Po opravě NSIS a restartu kontroluje zapnuté sklo, obnovu odstínu a návrat k výchozím hodnotám.

Na macOS prošel rozbor PowerShellem 7.5.2 a tree-sitterem. Funkce Wait-Appearance načetla pět kombinací hodnot z dočasného JSON a odmítla řetězec místo logické hodnoty. Kontrola prostředí zastavila skript před instalací mimo dočasný runner GitHubu. Samotné UI Automation, NSIS a WebView2 na Windows zůstávají neověřené.

### Sdílená mezipaměť sestavení

`build.sh` a `scripts/windows-arm64-cross.sh` načítají `scripts/build-inputs.sh`. Vyžadují `sha256sum` nebo `shasum`. Cargo sleduje otisk zdrojů jádra a UI přes `ASM_CORE_INPUTS` a nativní části přes `ASM_NATIVE_INPUTS`. Při přímém volání Cargo nebo Trunk mimo tyto skripty použijte pro archivy se starým časem souborů vlastní čistý cílový adresář. Totéž platí při prvním přechodu z verzí, které otisky ještě nesledovaly.

Na macOS při opakovaném sestavení asm-core bez změn Cargo knihovnu znovu nepřekládalo. Změna překladu při zachování původního času souboru vyvolala nový překlad. Dvě sestavení Trunk v režimu release se společným CARGO_TARGET_DIR potvrdila přítomnost testovacího textu ve WASM z dočasné kopie a po návratu k pracovní verzi jeho nepřítomnost i obnovu původního textu.

### Přepnutí profilu přes WebView2

Test Windows po spuštění Electronu 1.4.2 a kontrole izolovaného importu znovu otevírá nainstalovaný Tauri build. Oba profily mají stejný název skriptu s diakritikou a odlišný obsah. Test vybírá profil v nastavení, potvrzuje pouze odpovídající dialog daného procesu, kontroluje výběr na disku a otisk kopie. Po restartu čte obsah z editoru a ověřuje zachování původních souborů obou profilů.

Na macOS prošel rozbor PowerShellu a lokální test funkce Assert-ProfileCopy pro obě jména profilu včetně odmítnutí nesprávného profilu a změněného obsahu. Ovládání WebView2, nativního dialogu a spuštění instalátoru zbývá ověřit na Windows.

### Živé ověření parametrů knihovny (#40)

`live_library_capabilities` kontroluje ve schématech MCP typy odesílaných argumentů a případné nové povinné parametry. Na běžícím Affinity na macOS výpis `list_library_scripts` neinzeroval žádný argument, `read_library_script` pouze povinný `title` a `save_script_to_library` pouze povinné `title`, `description` a `code`. Žádný z nich neinzeroval výběr kategorie ani ID konkrétního skriptu. Test schémat do knihovny nezapisuje a neprokazuje bezpečné nahrazení položky. Prošlo všech 34 testů asm-affinity včetně živých kontrol.

### Kontrola revize d29eb1f na macOS a sestavení pro Windows

V odděleném profilu na macOS při 960 × 640 prošel výběr kopie Export JPEG with File Size Limit.afscript v nativním dialogu, uložení pouze do My Scripts a zavření náhledu běhu přes Escape. Uložený soubor obsahoval 344 bajtů hlavičky a všech 4 864 původních bajtů kódu beze změny. Tato kontrola nedokládá přetažení z Finderu.

V Ubuntu ARM64 bez Node a npm proběhl z archivu zdrojů překlad pro x86_64-pc-windows-gnu a aarch64-pc-windows-gnullvm. V obou rozbalených instalátorech NSIS odpovídají architektury aplikace a WebView2Loader.dll. DLL se shodují po bajtech, v EXE je jediná změna značky __TAURI_BUNDLE_TYPE_VAR_UNK na __TAURI_BUNDLE_TYPE_VAR_NSS. Hash WASM je shodný a prošly čtyři testy packaging. Instalátory nejsou podepsané. Překlad neověřuje běh WebView2 ani instalaci na Windows.

| NSIS | SHA-256 |
| --- | --- |
| x64 | `fc3a4d45ba71acebbfbf59da509ea186df9981136f701c941ab10a9d7bc3ea7f` |
| ARM64 | `a1ecb8d724751a5989a4053199207f6590c1b3a639a5603e010cd04e6a06036e` |

### Automatická migrace při prvním spuštění

Prázdný profil Tauri hledá ve známých profilech Electronu skripty v MyScripts, potom nastavenou hlavní složku nebo sledované složky. Při shodě má přednost Script Manager for Affinity před affinity-script-manager. Explicitní výběr, vlastní skripty a uložená nastavení Tauri mají přednost před automatickým importem. Ostatní profily zůstávají dostupné v nastavení. Kopie výchozí knihovny zůstává oddělená, externí složky zůstávají propojené.

Na macOS nové testovací ID zobrazilo bez výběru profilu 71 místních skriptů a po připojení 118 položek v Affinity. Všech 71 souborů, tři dokumentační soubory a záloha config.json odpovídaly původním bajtům. Export workspace-v1.json chyběl, takže se pro vzhled použily výchozí hodnoty. Prošlo 11 testů profilu aplikace a 18 testů jádra. Na Ubuntu ARM64 prošel automatický import, zachování změny po restartu a přepnutí zpět. První kombinovaný běh vypršel při čekání na uložení sbaleného panelu. Samostatný i opakovaný kombinovaný běh prošly.

### Automatická migrace v testu Windows

Po ručním přepnutí spouští test nainstalovaný program s prázdným cílovým profilem a vlastní hlavní i odpojenou sledovanou složkou v konfiguraci Electronu. Mezi spuštěními mění obsah externího skriptu a v editoru hledá novou verzi. V obou bězích kontroluje i kopii původního MyScripts a zachování cest. Na macOS prošel rozbor PowerShellu a test souborových kontrol s dočasnými profily včetně odmítnutí nesprávné cesty a nově vytvořené odpojené složky. Samotné WebView2 zatím není ověřeno.

Na macOS nedoručilo automatizované tažení žádnou událost změny polohy ani na standardní systémové titulkové liště kontrolní aplikace. Test vlastní lišty proto zůstává neprůkazný.

### Aktualizace z Electronu přes univerzální DMG

Z čistého archivu zdrojů revize 4c47824 bez Node a npm vznikl univerzální DMG 2.0.0-alpha.1 s SHA-256 `81123fb0b46e2f49f9e38e47c117464c9aba2c6563ce21f8efc99bddbea9314e`. Při prvním použití staré sdílené mezipaměti před zavedením otisků bylo nutné přeložit znovu asm-core a asm-affinity pro obě architektury.

Na macOS ARM64 test spustil dočasnou kopii Electronu 1.4.2, nahradil ji aplikací z DMG a ověřil automatický přenos skriptu, původní konfigurace i cesty k nedostupné sledované složce. Po obnovení původní aplikace se Electron znovu otevřel s nezměněným skriptem. Na ARM64 a x86_64 přes Rosettu prošly také testy čistého startu a importu z připraveného profilu. Ověřen je místní podpis a hardened runtime, nikoli Developer ID ani notarizace.

### AppImage a NSIS po automatické migraci (4ad7b4d)

Na Ubuntu ARM64 prošel test AppImage z workflow včetně obnovy pěti obrazovek, poškozeného výběru profilu, automatického převzetí skriptů a cest, zachování změn po restartu a ručního přepnutí zpět. WebKitGTK při běhu bez grafické akcelerace hlásil nedostupné DRI3 a prvek GStreamer appsink. Testy rozhraní prošly, přehrávání médií se netestovalo.

Obě varianty NSIS byly sestaveny křížovým překladem bez Node a npm. Po rozbalení odpovídají architektury EXE a DLL, soubory odpovídají překladači kromě značky NSIS v EXE. Prošly čtyři testy webových prostředků. Windows runtime zůstává neověřený.

| Balíček | SHA-256 |
| --- | --- |
| AppImage ARM64 | `9c691b8ecabac124e91eabe472b41dc1f920458d2290deab0227fd47974309c6` |
| NSIS x64 | `82f91bbf4d2986870b394e8eab08f7f4de0e45ef0de6548b2981b088c65f75b7` |
| NSIS ARM64 | `60bad277666d795eb8b1941ad4470e1991f33d718c9986075edf0ca81f0cc7ed` |

### Finální ověření macOS po odstranění Electronu (f5d7f96)

Všechny tři DMG (Intel, Apple Silicon a univerzální) prošly kontrolou integrity, lokálního podpisu, architektury a obsahu balíčku. Na dočasné kopii Electronu 1.4.2 prošla výměna aplikace, automatická migrace profilu a návrat k původní verzi. Univerzální balíček prošel také čistým startem na ARM64. Intel běžel přes Rosettu. Sestavení používalo čistý export zdrojů bez Node a npm se sdílenou mezipamětí Cargo. Oproti commitu se změnil jen tento záznam. Balíčky mají lokální podpis bez notarizace.

SHA-256 univerzálního DMG je `403ad1fe51646a5e042005e2024be508ba68ec90654a38912f7d50adae3d7f5b`.
