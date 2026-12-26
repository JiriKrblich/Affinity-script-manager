# Script Manager for Affinity

> Historický audit verze v Electronu. Aktuální aplikaci popisuje [README](README.md).

## Audit funkčnosti, rozhraní a návrh dalšího vývoje

**Hlavní doporučení** — Nejdřív zabezpečit ukládání a zpřístupnit skripty hned po otevření aplikace. Potom umožnit přímé spuštění z knihovny. Na těchto základech má smysl stavět rychlý panel nástrojů a automatizace inspirované Adobe Actions.

### Co se ověřovalo

| Prostředí | Rozsah kontroly |
|---|---|
| Spuštěná aplikace na macOS, okno 1200 × 820 | My Scripts, hledání „Bento“, seznam Code Editor, Community |
| Skutečná knihovna při kontrole | 70 lokálních skriptů, 0 ve sledovaných složkách, 62 pouze v Affinity, 23 dostupných aktualizací |
| Community | 202 skriptů z jednoho repozitáře |
| Oddělená testovací kopie | Okna 960 × 600 a 1200 × 820, import, nastavení, editor bez přístupu k CDN |
| Zdrojový kód projektu 1.4.2 | Čtení kódu, izolovaný test druhého uložení, 9 z 9 testů prošlo přes `node --test` |

Verze nainstalované aplikace nebyla porovnána s verzí projektu. V uživatelské knihovně se nic neinstalovalo, neaktualizovalo ani nespouštělo. Chování při zápisu do Affinity a návrhy závislé na SDK vyžadují samostatný test. Podpora `.afscript` je odložená.

## 1. Spolehlivost a ochrana práce

### P0 — Druhé uložení nového skriptu selže

**Ověřeno izolovaně.** Po prvním uložení se aktualizuje `state.editorFile`, ale funkce pro další uložení dál čte původní hodnotu `filename`. Test zaznamenal nejprve `test.js` a podruhé `null`. Sestavení cesty skončilo chybou. Druhý zápis se neprovedl.

- Oprava má používat aktuální název souboru při každém uložení. Ukládání tlačítkem a klávesovou zkratkou musí sdílet stejnou ochranu před souběžnými zápisy.
- Pokud uživatel během zápisu pokračuje v psaní, musí zůstat viditelný stav neuložených změn.
- **Ověření opravy:** vytvořit skript, třikrát změnit a uložit, zavřít a znovu otevřít. Na disku musí být poslední obsah v jediném souboru.

[Kód editoru](renderer.js#L3347) · [Zápis na disk](main.js#L1103)

### P0 — Kolize názvů při vytvoření nebo importu

**Zjištěno v kódu.** Zápis připouští přepsání existujícího cíle. Odlišné názvy jako „Můj skript“ a „Můj-skript“ mohou po úpravě názvu skončit ve stejném souboru. Riziko se týká i přetažení více souborů.

- Před uložením ukázat výsledný název a cílovou složku. Výchozí volbou při konfliktu má být **Uložit kopii**. Další možnosti jsou Přeskočit a Nahradit se zálohou.
- Vytvoření nového souboru musí selhat, pokud mezitím vznikl jiný soubor stejného jména. Při editaci rozpoznat změnu provedenou externím editorem.
- **Ověření opravy:** vyzkoušet kolize po převodu názvu, diakritiku, rozdíly ve velikosti písmen i dva stejné názvy v jedné dávce. Původní obsah musí být obnovitelný.

[Normalizace názvu](renderer.js#L510) · [Import](main.js#L1257) · [Přetažení](renderer.js#L394)

### P0 — Neuložené změny při ukončení

Při navigaci z editoru existuje výzva k potvrzení. V kontrolovaném kódu jsem nenašel obdobnou ochranu při zavření okna nebo ukončení aplikace. Riziko jsem nezkoušel na rozpracované práci uživatele.

Přidat volby **Uložit / Zahodit / Zrušit**. Koncept ukládat odděleně od sledované knihovny, aby rozepsaný kód neodeslal automatický synchronizační mechanismus do Affinity. Po pádu nabídnout obnovení s časem poslední změny.

### P1 — Práce offline a nezávislé načítání

V testovací kopii bez připojení k CDN se zobrazila chyba načtení Ace. Uživatel přitom stále viděl ovládání editoru. Ace, jeho režimy a motivy, knihovnu pro Markdown a potřebné fonty přibalit do aplikace. Pokud editor selže, zakázat nefunkční akce a nabídnout otevření souboru externě.

My Scripts čeká na společné dokončení lokálního čtení, sledovaných složek, MCP a Community. Zobrazit lokální soubory hned. Informace o instalaci a verzích doplnit průběžně. Odlišit „Ověřuji“, „Affinity nedostupné“ a „Nenainstalováno“. Při rychlém přepínání obrazovek ignorovat opožděné výsledky z předchozí obrazovky.

[Externí závislosti](index.html#L7) · [Načítání knihovny](renderer.js#L1219)

### P1 — Částečně úspěšná aktualizace

U jednotlivé aktualizace některé větve nekontrolují výsledek přenosu do Affinity. Hromadná aktualizace slučuje chyby stažení a instalace do jedné zprávy o dostupnosti repozitářů. Přetažení také nemusí oznámit všechny neúspěšné zápisy.

Pro každý skript zobrazit výsledek jednotlivých kroků. Například **„Verze 1.3 uložena · Affinity stále používá 1.1“** pouze tehdy, když lze obě verze ověřit. Jinak uvést **„Uloženo · Instalaci se nepodařilo potvrdit“**. Nabídnout opakování neúspěšného kroku bez nového stahování.

[Aktualizace](renderer.js#L729) · [Akce v řádku](renderer.js#L1641)

## 2. Vizuální audit a návrh rozhraní

### My Scripts

Při 23 aktualizacích zabral rozbalený oranžový panel zbytek viditelného okna. Bez posunu nebyl vidět ani první řádek vlastní knihovny. Po zadání „Bento“ se panel správně zúžil na jedinou aktualizaci a pod ním se objevilo několik podobně pojmenovaných souborů. Tři měly shodný zobrazovaný název Bento Box Generator. Zelená tečka sama nepomáhá rozhodnout, kterou variantu otevřít.

**Návrh výchozí obrazovky**

```text
Moje skripty                              Otevřít složku   + Přidat
[ Hledat podle názvu, souboru nebo popisu… ]   [Stav ▾]  [Řazení ▾]

Místní 70    Sledované 0    Jen v Affinity 62    Aktualizace 23

☆  Název a soubor                 Verze     Stav             Akce
☆  Bento Box Generator            1.1       V Affinity       Spustit  ✎  ⋯
   bento-box-generator.js                   Dostupná 1.3
```

Ukázka je návrh rozložení. Název souboru je ilustrativní.

- Aktualizace přesunout do vlastní záložky. V knihovně zachovat malý odznak u konkrétního skriptu. V záložce umožnit výběr více položek, porovnání změn a instalaci vybraných verzí.
- Kliknutí na řádek otevře detail. Instalace dostane popsané tlačítko. U již nainstalovaného skriptu bude hlavní akcí Spustit. Před spuštěním musí být jasné, zda jde o lokální kopii, nebo verzi z Affinity.
- V detailu ukázat soubor, cestu, zdroj, verzi, čas změny a dostupné akce. Při více kandidátech označit nejednoznačnou shodu a vyžádat výběr před synchronizací.
- Filtry pro oblíbené, stav instalace, aktualizace a zdroj. Po návratu z detailu zachovat filtr, výběr a pozici v seznamu.
- V užším okně přesunout velikost a čas změny do detailu. Současná mřížka vyžaduje alespoň 734 px včetně mezer a výplně. Při šířce okna 960 px zbývá s rozbalenou navigací přibližně 658 px. Pravé akce se mohou oříznout.

### Code Editor

V seznamu 70 skriptů chybí hledání. Několik podobných názvů je těžké rozlišit i podle popisu. Přidat rychlé hledání podle názvu a souboru, sekci Naposledy otevřené a řazení podle poslední změny. Sdílet data a vyhledávání s My Scripts.

V samotném editoru zobrazit název souboru, stav uložení a stav synchronizace zvlášť. Přidat panel výsledků s chybou a číslem řádku. Později nabídnout více záložek, historii lokálních verzí a porovnání s diskem. Při automatické synchronizaci má být před uložením jasné, že se změní také kopie v Affinity.

### Community

Katalog s 202 skripty se načetl. Při šířce 1200 px jsou vedle sebe dvě karty. Doporučený skript a filtry zabírají většinu první obrazovky. Řada kategorií má horizontální posuvník.

- Zachovat náhledy pro objevování. Přidat kompaktní seznam pro cílené hledání a zapamatovat poslední zobrazení.
- Při hledání skrýt doporučený skript, aby výsledky začínaly hned pod filtry. Méně používané kategorie přesunout pod „Další“.
- Rozlišit stažení do knihovny, instalaci, aktualizaci a spuštění. U spuštění bez instalace vysvětlit, že skript může upravit aktivní dokument.
- Opravit množné číslo u „202 scripts from 1 repositories“. Při chybě načítání nabídnout poslední známý katalog s časem aktualizace a tlačítkem Zkusit znovu.

### Import, navigace a přístupnost

V dialogu Přidat skript zobrazit vybraný soubor, výsledný název a umístění. Sjednotit volby s přetažením souboru — Uložit do knihovny a Uložit a instalovat. U dávky ukázat konflikty předem a na konci přehled výsledků.

Zachovat tmavé pozadí, zelený akcent, členění navigace a náhledy Community. Zvýšit kontrast šedých popisků a ikon. Stav vyjádřit také textem. Ponechat hlavní akce viditelné, méně časté přesunout do nabídky a odstranění vizuálně oddělit.

Sjednotit dialogy, lokalizovat zbývající anglické výzvy včetně chyb a prázdných stavů. Po zavření dialogu vrátit fokus na původní prvek. Ověřit ovládání klávesnicí, viditelný fokus, čtečku obrazovky a dlouhé překlady. Úspěšné akce potvrzovat nenápadně, chyby s možností nápravy ponechat viditelné.

## 3. Jak přiblížit práci v Affinity nástrojům Adobe

Největší přínos pro každodenní práci má možnost zůstat u dokumentu. První verze může využít oblíbené skripty, které už knihovna zná.

| Funkce | Příklad použití | První ověřitelný rozsah |
|---|---|---|
| Quick Tools | Spustit oblíbený nástroj vedle dokumentu | Samostatné kompaktní okno s oblíbenými skripty, stavem spojení a výsledkem |
| Paleta příkazů | Vyhledat nástroj bez procházení knihovny | Hledání skriptů a akcí z klávesnice. Vyřešit konflikt s dnešní zkratkou Cmd/Ctrl+K pro Community |
| Script Panels | Nastavit šířku, formát a zachování poměru stran | Formulář z deklarovaných parametrů, kontrola hodnot a uložené předvolby |
| Actions | Spojit změnu velikosti, vodoznak a export | Ručně sestavená sekvence kroků, změna pořadí a zastavení při chybě |
| Dávkové zpracování | Použít stejnou akci na složku | Fronta, výstup do nové složky, průběh, zrušení mezi soubory a protokol |
| Preflight | Zkontrolovat dokument před předáním | Pravidla pro dostupné vlastnosti dokumentu, seznam nálezů a označení neověřitelných položek |
| Správce souborů po vzoru Bridge | Třídit dokumenty a spouštět dávky nad výběrem | Kolekce, štítky a hromadné přejmenování s náhledem změn |
| Rozšířená Community | Spravovat sadu nástrojů jednoho autora | Profily, balíčky, podporované verze a historie změn. Hodnocení a účty až podle poptávky |

**Co je potřeba ověřit v SDK a MCP:** zda lze spolehlivě určit aktivní dokument, předat parametry, zjistit výsledek kroku, bezpečně otevřít a zavřít soubor, řídit export a získat potřebná data pro kontrolu tisku. Plovoucí okno Electronu lze navrhnout samostatně. Dokování přímo do Affinity, nahrávání uživatelských operací a vrácení celé sekvence jedním krokem zatím nejsou potvrzené.

### Pilotní scénář

Grafik si připne nástroj pro zmenšení obrázku, zvolí předvolbu 1920 px a spustí ji na zkušebním dokumentu. Panel ukáže cílový dokument a výsledek. Po ověření samostatného kroku přibude vodoznak, export do nové složky a nakonec dávka nad několika kopiemi. Při chybě musí být jasné, který krok proběhl a zda se dokument změnil. Předlohy se při pilotním testu nepřepisují.

## 4. Doporučené pořadí vydání

| Etapa | Obsah | Podmínka dokončení |
|---|---|---|
| 1. Spolehlivost | Ukládání, konflikty, ochrana konceptů, offline editor, hlášení chyb | Opakované uložení funguje, žádné tiché přepsání, obnova rozpracované práce |
| 2. Knihovna | Záložka Aktualizace, rozlišení kopií, hledání v editoru, pružné rozložení | I při 23 aktualizacích je vidět první skript. Při 960 px jsou dostupné všechny akce |
| 3. Rychlé používání | Spustit, oblíbené, Quick Tools, paleta příkazů | Z testovacího dokumentu lze vyvolat známý skript a poznat výsledek bez hledání v seznamu |
| 4. Automatizace | Parametrické panely, předvolby, Actions, následně dávky | Pilotní scénář projde na kopiích včetně řízeného selhání a přerušení |
| 5. Rozšíření | Preflight, správa souborů a rozšířená Community | Rozsah vychází z ověřených možností SDK a potřeb uživatelů |

### Testovací minimum před vydáním

- [ ] Nový i existující skript, opakované uložení, rychlé Cmd/Ctrl+S a editace během zápisu.
- [ ] Kolize při importu, souběžná externí změna, nedostupná složka a chyba zápisu.
- [ ] Zavření okna, ukončení aplikace, obnovení konceptu a odmítnutí zahození změn.
- [ ] Studený start bez internetu, bez Affinity a při pomalé Community.
- [ ] Aktualizace se zdaří lokálně, ale selže synchronizace. Opakování zachová lokální změny.
- [ ] Prázdná knihovna, 70 skriptů s podobnými názvy a větší sada se stovkami položek.
- [ ] Okna 960 × 600 a 1200 × 820, rozbalená i sbalená navigace, čeština a delší překlady.
- [ ] Vyhledávání, návrat z detailu, ovládání pouze klávesnicí a čitelnost stavů bez barvy.
- [ ] Samostatně prověřit Windows a Linux. Vizuální kontrola proběhla na macOS.

## 5. Co sledovat po změnách

Měřit čas do zobrazení prvního místního skriptu, počet kroků ke spuštění oblíbeného nástroje a úspěšnost výběru správné kopie mezi podobnými názvy. Zvlášť evidovat chyby lokálního zápisu a přenosu do Affinity. Před změnami zopakovat stejné scénáře na testovací sadě jako výchozí měření.

**První konkrétní výstup:** opravit druhé uložení a přidat regresní test. Jako první viditelnou změnu přesunout aktualizace do samostatné záložky. Tím se na hlavní obrazovku okamžitě vrátí vlastní skripty.
