# Náhled Script Manageru

Z kořene projektu spusť `npm run preview`. Přepínače `--community`, `--links`, `--settings` a `--status` otevřou vybranou stránku, například `npm run preview -- --status`.

## Hranice prototypu

- `main.js` vytvoří okno s vlastním uživatelským profilem. Přes `preload.js` zpřístupňuje pouze načtení katalogu a odkazů a ruční kontrolu Affinity. Externí URL povoluje podle `resources.json`.
- `catalog.js` čte sousední adresář Affinity-Community-Scripts. Bez něj se použijí ukázky z `renderer/demo.js`. Identifikátor skriptu v náhledu je index v paměti, platný jen pro dané spuštění.
- `health.js` je skutečná diagnostika. Tlačítko Check connection odešle na místní MCP pevně daný dotaz na oprávnění. Obsah editoru se nespouští.
- `renderer/app.js` spouští rozhraní a obsluhuje události. `actions.js` řeší import a další ukázkové operace. Import čte vybrané soubory do paměti. Uložení konceptu, instalace a aktualizace nemění soubory na disku.

## Rozhraní

- `state.js` drží stav relace. `preferences.js` doplňuje a kontroluje uložené volby. `library.js` filtruje a řadí data bez přístupu k DOM.
- `render.js` řídí obsah a uchovává navštívené stránky. Po změně dat nebo nastavení je třeba zneplatnit uložené stránky. Výběr skriptu mění jen označení a detail.
- `elements.js` a `widgets.js` obsahují sdílené prvky. Styl se načítá v pořadí `style.css`, volitelný `graphite.css` a `controls.css`.

## Ověření

Z kořene projektu spusť `node --test` a `./node_modules/.bin/electron preview/smoke.cjs`. Druhá kontrola otevře vlastní okno, projde navigaci a vyzkouší hledání, oblíbené, detail, koncept a nastavení. Nevyžaduje běžící Affinity.

Při převodu do ostré verze napoj pohledy na existující rozhraní produkčního preloadu. Zachovej produkční identitu souborů, kontroly oprávnění, ochranu konceptů a lokalizaci. Ukázkové akce a diagnostiku z náhledu nepřenášej přes produkční obsluhu.

### Production rendering checks

Run from the repository root with the sibling Affinity-Community-Scripts catalog available.
Both checks use isolated Electron fixtures and leave the user's script folders untouched.

- `node_modules/.bin/electron preview/compare.cjs --slow` delays fixture responses and checks loading placeholders, resolved content and bridge controls.
- `node_modules/.bin/electron preview/compare.cjs --bench` reports milliseconds from renderer navigation to local rows, median community navigation to first cards over five switches, and median synchronous search handler duration. This excludes real network delays and final image decoding.
