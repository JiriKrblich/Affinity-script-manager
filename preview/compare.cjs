// Run from the repository root with Electron. Isolated test data only.
const { app, BrowserWindow, ipcMain, session, net } = require("electron");
const path = require("node:path"),
  fs = require("node:fs"),
  assert = require("node:assert/strict");
const { setTimeout: wait } = require("node:timers/promises");
const out = fs.mkdtempSync(path.join(app.getPath("temp"), "asm-compare-"));
console.log(out);
app.setPath("userData", out);
const stem = (name) => name.toLowerCase().replace(/[^a-z0-9_-]/g, "-");
const pages = {
  local: "My Scripts",
  favorites: "Favorites",
  updates: "Updates",
  community: "Community",
  resources: "Useful links",
  settings: "Settings",
  editor: "Code Editor",
  status: "Affinity Status",
  docs: "Documentation",
};
const production = {
  settings: "app-settings",
  editor: "develop",
  status: "affinity-status",
};
async function register() {
  const { createScripts } = await import("./renderer/demo.js");
  const catalog = await require("./catalog")(
    path.resolve("../Affinity-Community-Scripts"),
  );
  const scripts = createScripts(catalog);
  const files = scripts.map((s, i) => ({
    name: s.name,
    file: stem(s.name) + ".js",
    description: s.desc,
    modified: Date.now(),
    size: 2000,
    version: s.version,
    folder: "Studio Tools",
  }));
  const language = process.argv.includes("--cs") ? "cs" : "en";
  ipcMain.handle("preview:load", () => ({
    catalog,
    resources: require("./resources.json"),
  }));
  ipcMain.on(
    "app-version-sync",
    (e) => (e.returnValue = require("../package.json").version),
  );
  const featured = new Set([
    "bentoboxgenerator",
    "physicsdrop",
    "swiss_grid_generator_en",
    "blendtool_soulmate",
  ]);
  const fixtures = {
    "get-locale": require("../locales/" + language + ".json"),
    "get-app-language": language,
    "get-sidebar-collapsed": false,
    "list-local-scripts": files.filter((_, i) => scripts[i].owned),
    "list-watched-scripts": files.filter((_, i) => scripts[i].watched),
    "list-mcp-scripts": scripts
      .filter((s) => s.installed)
      .map((s) => s.name)
      .join(","),
    "get-favorites": scripts.filter((s) => s.fav).map((s) => stem(s.name)),
    "list-community-scripts": catalog.map((it, i) => ({
      ...it,
      _source: "test",
      id: it.key,
      download_url: "https://scripts.invalid/" + it.key + ".js",
      description: it.desc,
      category: it.cat,
      _featured: featured.has(it.key),
      _imageUrl: it.image ? "https://images.invalid/" + i : null,
    })),
    "get-script-folders": {
      primary: "My Scripts",
      default: "My Scripts",
      watched: ["Studio Tools"],
    },
    "get-editor-settings": { tabSize: 2, indentStyle: "spaces" },
    "get-repos": [],
    "get-affinity-health": {
      permissions: { fileSystem: false },
      roots: [],
      serverVersion: "1.0",
      latencyMs: 5,
    },
    "read-local-script": {
      code: '// Sample script for the layout comparison\nfunction main() {\n  console.log("Hello, Affinity!");\n}\nmain();',
    },
    "fetch-docs": [],
    "get-api-monitor": {},
    "sync-api-monitor": {},
  };
  ipcMain.handle("community-statistics", () =>
    fixtures["list-community-scripts"].map((item,i) => ({
      id:item.id, source:item._source, url:item.download_url, version:item.version,
      downloads:1000+i, week:catalog.length-i, month:catalog.length,
    })),
  );
  for (const [k, data] of Object.entries(fixtures))
    ipcMain.handle(k, async () => {
      if (
        process.argv.includes("--slow") &&
        [
          "list-local-scripts",
          "list-community-scripts",
          "list-mcp-scripts",
          "get-affinity-health",
          "fetch-docs",
        ].includes(k)
      )
        await wait(k === "list-mcp-scripts" ? 950 : 450);
      return { success: true, data };
    });
  session.defaultSession.protocol.handle("https", (req) => {
    const url = new URL(req.url);
    const image = catalog[Number(url.pathname.slice(1))]?.image;
    return url.host === "images.invalid" && image
      ? net.fetch(image)
      : new Response("", { status: 404 });
  });
}
async function capture(preview) {
  const prefix = preview ? "concept" : "production";
  const win = new BrowserWindow({
    width: 1320,
    height: 860,
    titleBarStyle: "hiddenInset",
    webPreferences: {
      backgroundThrottling: false,
      preload: path.resolve(preview ? "preview/preload.js" : "preload.js"),
    },
  });
  const c = win.webContents,
    js = (code) => c.executeJavaScript(code);
  const errors = [];
  c.on("console-message", (...args) => {
    const msg = args[0].message || args[2] || "";
    if (/Uncaught|TypeError|not defined/.test(msg)) errors.push(msg);
  });
  await win.loadFile(
    path.resolve(preview ? "preview/index.html" : "index.html"),
  );
  for (
    let n = 0;
    n < 100 && !(await js('!!document.querySelector("nav button")'));
    n++
  )
    await wait(50);
  if (process.argv.includes("--slow")) {
    for (const [page, selector] of [
      ["local", ".library-row"],
      ["community", ".c-card:not(.c-skeleton)"],
      ["develop", ".ace_editor"],
      ["affinity-status", "#affinity-status-refresh:not(:disabled)"],
      ["docs", ".docs-grid"],
    ]) {
      if (page !== "local")
        await js(`document.querySelector('[data-nav="${page}"]').click()`);
      await wait(210);
      const ghost = ".ghost-list,.c-skeleton";
      assert.ok(await js(`!!document.querySelector('${ghost}')`), page);
      fs.writeFileSync(
        path.join(out, page + "-skeleton.jpg"),
        (await win.capturePage()).resize({ width: 1320 }).toJPEG(90),
      );
      for (
        let n = 0;
        n < 200 && !(await js(`!!document.querySelector('${selector}')`));
        n++
      )
        await wait(50);
      assert.ok(
        await js(
          `!!document.querySelector('${selector}') && !document.querySelector('${ghost}')`,
        ),
        page,
      );
      console.log(page, "skeleton replaced");
      if (page === "local") {
        await wait(1100);
        assert.ok(
          await js('!document.querySelector(".filter-group select").disabled'),
        );
        await wait(1050);
      }
    }
    assert.deepEqual(errors, []);
    win.destroy();
    return;
  }
  if (process.argv.includes("--bench")) {
    // Measure the first usable DOM rows and synchronous input handling, not image downloads.
    async function measure() {
      const waitFor = async (selector) => {
        const start = performance.now();
        while (!document.querySelector(selector)) {
          if (performance.now() - start > 10000) throw Error(selector);
          await new Promise((resolve) => setTimeout(resolve, 4));
        }
      };
      await waitFor(".library-row");
      const startup = performance.now(),
        nav = [],
        search = [];
      for (let i = 0; i < 5; i++) {
        const start = performance.now();
        document.querySelector('[data-nav="community"]').click();
        await waitFor(".c-card:not(.c-skeleton)");
        nav.push(performance.now() - start);
        const input = document.querySelector("#page-search input");
        for (const value of ["g", "gr", "g", ""]) {
          input.value = value;
          const t = performance.now();
          input.dispatchEvent(new Event("input"));
          search.push(performance.now() - t);
        }
        document.querySelector('[data-nav="local"]').click();
        await waitFor(".library-row");
      }
      const median = (samples) =>
        samples.sort((a, b) => a - b)[Math.floor(samples.length / 2)];
      return { startup, nav: median(nav), search: median(search) };
    }
    console.log(await js(`(${measure.toString()})()`));
    assert.deepEqual(errors, []);
    win.destroy();
    return;
  }
  const metrics = {};
  for (const page of [...Object.keys(pages), "small", "dialog"]) {
    if (page === "small") win.setSize(960, 640);
    const id = page === "small" ? "local" : page;
    const selector =
      page === "dialog"
        ? preview
          ? '[data-a="reset"]'
          : "#btn-open-upload"
        : preview
          ? '[data-a="page:' + pages[id] + '"]'
          : '[data-nav="' + (production[id] || id) + '"]';
    await js(`document.querySelector('${selector}').click()`);
    await wait(180);

    await js(
      `Promise.all(Array.from(document.images).filter(i=>i.getBoundingClientRect().y<innerHeight).map(i=>i.decode().catch(()=>{}))).then(()=>true)`,
    );
    await wait(310);
    const m = await js(`(()=>{
 const rect=selector=>{let e=document.querySelector(selector);if(!e)return null;let b=e.getBoundingClientRect();return [b.x,b.y,b.width,b.height].map(Math.round)}
 const main=document.querySelector("main")
 return {header:rect("header"),sidebar:rect(".sidebar,body #workspace nav"),search:rect("#search,#page-search"),content:rect("main"),details:rect("#inspector, #workspace aside"),first:rect(".library-row,article,.product,.c-card,.resource-card,.resourceCard,.updates-row,.file-choice"),overflow:main.scrollWidth-main.clientWidth,buttons:[...document.querySelectorAll("dialog[open] .dialog-actions button,.modal-foot button")].map(b=>Math.round(b.getBoundingClientRect().y)),colors:[getComputedStyle(main).backgroundColor==="rgba(0, 0, 0, 0)"?getComputedStyle(document.body).backgroundColor:getComputedStyle(main).backgroundColor,getComputedStyle(document.querySelector(".sidebar,nav")).backgroundColor]}
 })()`);
    if (!preview) {
      const wrongRatio = await js(`[...document.querySelectorAll(
        ".script-art, .c-card-preview, .cc-media, .resource-preview, .community-detail-preview, .run-preview img"
      )].filter(el => el.offsetWidth && Math.abs(el.offsetHeight - el.offsetWidth * 9 / 16) > 1)
        .map(el => [el.className, el.offsetWidth, el.offsetHeight])`);
      assert.deepEqual(wrongRatio, [], page + " thumbnail ratio");
      const squareControls = await js(`[...document.querySelectorAll(
        ".accent-btn, .gh-btn, .icon-btn, .install-btn, .detail-link, .row-fav, .cat-tab, .settings-categories button, .nav-item, .tag, select"
      )].filter(el => el.offsetWidth && parseFloat(getComputedStyle(el).borderTopLeftRadius) < el.offsetHeight / 2)
        .map(el => el.className || el.id)`);
      assert.deepEqual(squareControls, [], page + " control shape");
    }
    metrics[page] = m;
    assert.equal(m.overflow, 0, page + " overflow");
    if (page === "dialog")
      assert.ok(
        m.buttons.length >= 2 &&
          Math.max(...m.buttons) - Math.min(...m.buttons) < 4,
      );
    const snap = (await win.capturePage()).resize({
      width: page === "small" || page === "dialog" ? 960 : 1320,
    });
    fs.writeFileSync(
      path.join(out, prefix + "-" + page + ".jpg"),
      snap.toJPEG(92),
    );
    if (!preview && page === "community") {
      const counts = await js(`(()=>{
        const sort = document.querySelector("#c-sort");
        const select = value => {
          sort.value = value;
          sort.dispatchEvent(new Event('change',{bubbles:true}));
          return Number(document.querySelector(".c-card .community-downloads").textContent.replace(/[^0-9]/g,""));
        };
        const first = select("downloads");
        const trending = select("week");
        select("name");
        return [first,trending];
      })()`);
      assert.ok(counts[0] > counts[1] && counts[1] === 1000);
      assert.ok(await js(`(async () => {
        const card = document.querySelector(".c-card");
        card.click();
        await Promise.resolve();
        const label = document.querySelector(".community-detail-modal .download-summary");
        const matches = !label.hidden && label.textContent === card.querySelector(".community-downloads").title;
        document.querySelector(".community-detail-modal #m-close").click();
        return matches;
      })()`));
      for (const width of [1320, 960]) {
        win.setSize(width, width === 960 ? 640 : 860);
        await wait(180);
        const info = await js(`(()=>{
          const get = selector => document.querySelector(selector);
          const change = (field,value) => {
            field.value = value;
            field.dispatchEvent(new Event('change',{bubbles:true}));
          };
          const category = get('#c-category');
          change(category,category.options[2].value);
          const count = document.querySelectorAll('.c-card').length;
          change(category,'all');
          get('.filter-group > button').click();
          const panel = get('.tool-menu:popover-open').getBoundingClientRect();
          const field = get('#c-library-filter');
          change(field,'present');
          const filtered = get('.filter-group > button').classList.contains('filtered') && !get('#c-featured');
          change(field,'all');
          return [count, filtered, panel.x, panel.y, get('#page-tools').getBoundingClientRect().left - get('#page-search').getBoundingClientRect().right];
        })()`);
        await wait(160);
        fs.writeFileSync(
          path.join(out, "menu-" + width + ".jpg"),
          (await win.capturePage()).resize({ width }).toJPEG(90),
        );
        await js(
          "document.querySelector('.tool-menu:popover-open').hidePopover()",
        );
        assert.ok(
          info[0] > 0 && info[1] && info[2] > 0 && info[3] > 0 && info[4] > 0,
        );
      }
      win.setSize(1320, 860);
    }
    console.log(prefix, page, m.first);
  }
  assert.deepEqual(errors, []);
  fs.writeFileSync(
    path.join(out, prefix + ".json"),
    JSON.stringify(metrics, null, 2),
  );
  win.destroy();
}
app.on("window-all-closed", () => {});
app
  .whenReady()
  .then(async () => {
    await register();
    if (!process.argv.includes("--bench") && !process.argv.includes("--slow"))
      await capture(true);
    await capture(false);
    app.exit(0);
  })
  .catch((e) => {
    console.error(e);
    app.exit(1);
  });
