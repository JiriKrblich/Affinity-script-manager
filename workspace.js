// Production workspace. Script operations stay in the renderer and use its IPC API.
const Workspace = (() => {
  const byId = (id) => document.getElementById(id);
  const preference = (key, fallback) =>
    localStorage.getItem("workspace." + key) ?? fallback;
  const store = (key, value) => localStorage.setItem("workspace." + key, value);
  function applyAppearance(value) {
    document.documentElement.dataset.appearance =
      value === "light" ? "light" : "dark";
  }
  applyAppearance(preference("appearance", "dark"));
  const starts = {
    local: "nav.myScripts",
    favorites: "community.favorites",
    updates: "ui.updates",
    community: "nav.community",
    develop: "nav.codeEditor",
  };
  const startPage = () =>
    Object.hasOwn(starts, preference("start", ""))
      ? preference("start")
      : "local";
  const featured = () => preference("featured", "yes") === "yes";
  const selected = new Map();
  const filters = new Map();
  const closed = new Set();

  function element(tag, cls, text) {
    const node = document.createElement(tag);
    node.className = cls;
    if (text != null) node.textContent = text;
    return node;
  }
  function button(label, icon, click, cls = "icon-btn") {
    const node = element("button", cls);
    node.title = label;
    node.setAttribute("aria-label", label);
    if (icon) node.append(Ico(icon, { size: 15 }));
    if (cls !== "icon-btn") node.append(document.createTextNode(label));
    node.onclick = click;
    return node;
  }
  function select(label, values, initial, onChange) {
    const node = element("select", "view-select");
    node.setAttribute("aria-label", label);
    for (const [key, text] of Object.entries(values))
      node.add(new Option(text, key));
    if (Object.hasOwn(values, initial)) node.value = initial;
    node.onchange = () => onChange(node.value);
    return node;
  }
  function initialize() {
    document.body.dataset.tone = preference("tone", "Midnight");
    const isMac = document.body.classList.contains("platform-darwin");
    document.body.dataset.glass = preference(
      "liquidGlass",
      isMac ? "yes" : "no",
    );
    byId("brand-version").textContent = "v" + window.appVersion;
    byId("bridge-status").textContent = t("nav.affinityStatus");
    byId("bridge-status").onclick = () => navigate("affinity-status");

    byId("btn-open-upload").title = t("app.addScript");
  }
  function bridge(connected) {
    const status = byId("bridge-status");
    status.dataset.connected = String(connected);
    status.textContent =
      "Affinity · " +
      t(connected ? "affinityStatus.connected" : "affinityStatus.disconnected");
  }
  const viewFor = (page) =>
    preference(
      "view." + page,
      page === "community" ? "grid" : page === "updates" ? "compact" : "list",
    );
  function begin(page, sections) {
    const item = sections.flatMap((s) => s.items).find((i) => i.id === page);
    byId("page-title").textContent = t(item?.name || "nav.codeEditor");
    byId("page-search").replaceChildren();
    byId("page-tools").replaceChildren();
    document.body.dataset.page = page;
    document.body.dataset.view = viewFor(page);
    clearInspector();
  }
  function search(placeholder, value = "") {
    const field = element("input", "");
    field.type = "search";
    field.autocomplete = "off";
    field.placeholder = placeholder;
    field.setAttribute("aria-label", placeholder);
    field.value = value;
    byId("page-search").replaceChildren(
      Ico("search", { size: 15 }),
      field,
      element(
        "kbd",
        "",
        document.body.classList.contains("platform-darwin") ? "⌘ K" : "Ctrl K",
      ),
    );
    return field;
  }
  function clearSearch() {
    const field = byId("page-search").querySelector("input");
    if (field) field.value = "";
  }
  function ready(screen) {
    const selectors = {
      resources: ".resource-card",
      develop: ".dev-row",
      "app-settings": "[data-settings-panel]",
      "affinity-status": ".affinity-status-card,.affinity-status-events",
    };
    const selector = selectors[state.nav];
    if (!selector) return;
    const field = search(t("ui.search"));
    const apply = () => {
      const q = field.value.trim().toLowerCase();
      for (const row of screen.querySelectorAll(selector)) {
        row.hidden = q
          ? !row.textContent.toLowerCase().includes(q)
          : !!row.dataset.settingsPanel &&
            row.dataset.settingsPanel !== state.settingsCategory;
      }
      for (const group of screen.querySelectorAll(".resource-section")) {
        group.hidden = !group.querySelector(".resource-card:not([hidden])");
      }
    };
    field.oninput = apply;
    if (state.nav === "affinity-status")
      new MutationObserver(apply).observe(byId("affinity-status-content"), {
        childList: true,
      });
  }
  function views(parent, page) {
    const bar = element("div", "view-buttons");
    const options = { list: "list", grid: "grid", compact: "compact" };
    const apply = (value) => {
      document.body.dataset.view = value;
      for (const node of bar.children)
        node.setAttribute("aria-pressed", String(node.dataset.mode === value));
    };
    for (const [value, glyph] of Object.entries(options)) {
      const node = button(t(`ui.${value}`), glyph, () => {
        store("view." + page, value);
        apply(value);
      });
      node.dataset.mode = value;
      bar.append(node);
    }
    apply(document.body.dataset.view);
    parent.append(bar);
  }
  function settings(screen) {
    const card = element("section", "settings-card workspace-settings");
    card.dataset.settingsPanel = "general";
    card.append(element("h2", "", t("ui.workspace")));
    function row(label, control) {
      const line = element("label", "option-row", t(label));
      line.append(control);
      card.append(line);
    }
    const appearance = select(
      t("ui.appearance"),
      { dark: t("ui.dark"), light: t("ui.light") },
      document.documentElement.dataset.appearance,
      (value) => {
        applyAppearance(value);
        store("appearance", value);
      },
    );
    appearance.id = "setting-appearance";
    row("ui.appearance", appearance);
    const tones = ["Midnight", "Ink", "Slate", "Graphite", "Charcoal"];
    const tone = select(
      t("ui.tone"),
      Object.fromEntries(tones.map((k) => [k, k])),
      document.body.dataset.tone,
      (v) => {
        document.body.dataset.tone = v;
        store("tone", v);
      },
    );
    tone.id = "setting-tone";
    row("ui.tone", tone);
    row(
      "ui.start",
      select(
        t("ui.start"),
        Object.fromEntries(Object.entries(starts).map(([k, v]) => [k, t(v)])),
        startPage(),
        (v) => store("start", v),
      ),
    );
    for (const [key, label] of [
      ["liquidGlass", "ui.liquidGlass"],
      ["details", "community.details"],
      ["featured", "community.featured"],
    ]) {
      const toggle = element("input", "option-switch");
      toggle.type = "checkbox";
      toggle.setAttribute("role", "switch");
      toggle.id = "setting-" + key;
      toggle.checked =
        key === "liquidGlass"
          ? document.body.dataset.glass === "yes"
          : preference(key, "yes") === "yes";
      toggle.onchange = () => {
        const value = toggle.checked ? "yes" : "no";
        store(key, value);
        if (key === "liquidGlass") document.body.dataset.glass = value;
        if (key === "details") closed.clear();
      };
      row(label, toggle);
    }
    for (const key of ["local", "favorites", "updates", "community"]) {
      const modes = {
        list: t("ui.list"),
        grid: t("ui.grid"),
        compact: t("ui.compact"),
      };
      row(
        starts[key],
        select(t(starts[key]), modes, viewFor(key), (v) =>
          store("view." + key, v),
        ),
      );
    }
    screen.querySelector(".settings-categories").after(card);
    const editor = screen.querySelector('[data-settings-panel="editor"]');
    const size = select(
      t("ui.size"),
      Object.fromEntries(
        [11, 12, 13, 14, 15, 16, 18, 20].map((v) => [v, v + " px"]),
      ),
      editorSize(),
      (v) => store("size", v),
    );
    const wrap = element("input", "option-switch");
    wrap.type = "checkbox";
    wrap.setAttribute("role", "switch");
    wrap.checked = editorWrap();
    wrap.onchange = () => store("wrap", wrap.checked ? "yes" : "no");
    for (const [label, control] of [
      ["ui.size", size],
      ["ui.wrap", wrap],
    ]) {
      const line = element("label", "option-row", t(label));
      line.append(control);
      editor.append(line);
    }
  }
  function communityFavorites(parent) {
    const node = button(
      t("nav.community"),
      "star",
      () => {
        state.communityFilter = "__favorites";
        state.communityQuery = "";
        state.communityLibraryFilter = "all";
        navigate("community");
      },
      "gh-btn compact",
    );
    parent.insertBefore(node, parent.querySelector(".view-buttons"));
  }
  function remoteFavorites(parent, local, catalog, query) {
    const stems = new Set(local.map((it) => scriptStem(it.file)));
    const remote = catalog.filter(
      (it) =>
        state.favorites.has(communityFavoriteKey(it)) &&
        !stems.has(communityFavoriteKey(it)) &&
        [it.name, it.author, it.description]
          .join(" ")
          .toLowerCase()
          .includes(query),
    );
    if (!remote.length) return;
    if (!parent.querySelector(".library-row")) parent.replaceChildren();
    parent.append(element("h3", "", t("nav.community")));
    for (const it of remote) {
      const entry = button(
        it.name,
        null,
        () => {
          state.communityQuery = it.name;
          state.communityLibraryFilter = "all";
          state.communityFilter = "__favorites";
          navigate("community");
        },
        "remote-favorite",
      );
      entry.prepend(artwork(it));
      entry.append(Ico("chevronR", { size: 14 }));
      parent.append(entry);
    }
  }
  function toolMenu(parent, label, icon, panel) {
    const trigger = button(label, icon, null);
    panel.popover = "auto";
    panel.classList.add("tool-menu");
    trigger.popoverTargetElement = panel;
    trigger.style.anchorName = "--" + icon;
    panel.style.positionAnchor = "--" + icon;
    parent.append(trigger, panel);
    return trigger;
  }
  function pageTools(page, status, sort, category, actions) {
    const parent = byId("page-tools");
    const group = element("div", "filter-group");
    parent.append(group);
    if (category) {
      const field = element("div", "category-field");
      field.append(category, Ico("chevronD", { size: 14 }));
      group.append(field);
    }
    const panel = element("div", "");
    const trigger = toolMenu(
      group,
      status.getAttribute("aria-label") + " · " + t("ui.sort"),
      "filters",
      panel,
    );
    for (const field of [status, sort]) {
      const row = element("label", "", field.getAttribute("aria-label"));
      row.append(field);
      panel.append(row);
    }
    const refresh = () => {
      trigger.classList.toggle(
        "filtered",
        status.value !== "all" || sort.value !== (category ? "name" : "fav"),
      );
      trigger.title = [status, sort]
        .map((field) => field.selectedOptions[0]?.text)
        .join(" · ");
    };
    panel.addEventListener("change", refresh);
    refresh();
    views(group, page);
    if (actions) {
      toolMenu(parent, t("nav.community"), "more", actions);
      actions.addEventListener("click", (event) => {
        if (event.target.closest("button")) actions.hidePopover();
      });
    }
    return group;
  }
  function libraryTools(paint, online) {
    const key = state.nav;
    const current = filters.get(key) || { filter: "all", sort: "fav" };
    filters.set(key, current);
    const filter = select(
      t("local.status"),
      {
        all: t("community.all"),
        installed: t("ui.installed"),
        local: t("ui.notInstalled"),
      },
      online ? current.filter : "all",
      (v) => {
        current.filter = v;
        paint();
      },
    );
    filter.disabled = !online;
    const sortControl = select(
      t("ui.sort"),
      {
        fav: t("community.favorites"),
        name: "A – Z",
        modified: t("local.modified"),
        size: t("local.size"),
      },
      current.sort,
      (v) => {
        current.sort = v;
        paint();
      },
    );
    const group = pageTools(key, filter, sortControl);
    return {
      group,
      setOnline(value) {
        filter.disabled = !value;
        filter.value = value ? current.filter : "all";
        filter.parentElement.dispatchEvent(
          new Event("change", { bubbles: true }),
        );
      },
      matches: (active) =>
        filter.value === "all" || active === (filter.value === "installed"),
      sort(list) {
        const fav = (it) => Number(state.favorites.has(scriptStem(it.file)));
        list.sort((a, b) => {
          if (current.sort === "name") return a.name.localeCompare(b.name);
          if (current.sort === "fav") return fav(b) - fav(a);
          return b[current.sort] - a[current.sort];
        });
      },
    };
  }
  function clearInspector() {
    const panel = byId("inspector");
    panel.hidden = true;
    panel.replaceChildren();
    document
      .querySelector(".library-row.selected")
      ?.classList.remove("selected");
  }
  function restoreSelection(table) {
    if (closed.has(state.nav)) return;
    const rows = [...table.querySelectorAll(".library-row")];
    const previous = rows.find(
      (row) => row.dataset.file === selected.get(state.nav),
    );
    if (preference("details", "yes") === "yes") (previous || rows[0])?.click();
  }
  function artwork(script) {
    const holder = element("div", "script-art");
    const fallback = () => holder.replaceChildren(Ico("code", { size: 22 }));
    const url = communityPreviewUrl(script);
    if (/^https:\/\//i.test(url)) {
      const img = new Image();
      img.loading = "lazy";
      img.alt = "";
      img.onerror = fallback;
      img.src = url;
      holder.append(img);
    } else fallback();
    return holder;
  }
  function libraryRow({
    row,
    it,
    active,
    online,
    nameCell,
    actions,
    update,
    updateAction,
    community,
  }) {
    row.classList.add("library-row");
    row.dataset.file = it.file;
    row.tabIndex = 0;
    const install = async () => {
      if (!online || active || quick.disabled) return;
      quick.disabled = true;
      const result = await window.api
        .pushToMcp(it.file)
        .catch((error) => ({ error: error.message }));
      quick.disabled = false;
      if (!result?.success) return alert(result?.error || t("common.error"));
      if (row.isConnected) renderScreen();
    };
    const commands = [...actions.children];
    const status =
      online === undefined
        ? t("common.loading")
        : !online
          ? t("affinityStatus.disconnected")
          : t(active ? "ui.installed" : "local.tabLocal");
    const run = async () => {
      const result = await window.api
        .readLocalScript(it.file)
        .catch((error) => ({ error: error.message }));
      if (!row.isConnected) return;
      if (!result?.success) return alert(result?.error || t("common.error"));
      openRunModal({ name: it.name, code: result.data.code });
    };
    const shortcuts = element("div", "library-actions");
    const quick = button(
      t(active ? "action.run" : "community.install"),
      active ? "play" : "install",
      active ? run : install,
    );
    quick.disabled = !online;
    if (state.nav !== "updates") shortcuts.append(quick);
    if (update) {
      const label = t("community.update") + " · v" + update.version;
      const upgrade = button(label, "update", updateAction);
      upgrade.className = "accent-btn compact update row-update";
      upgrade.append(element("span", "", "v" + update.version));
      shortcuts.append(upgrade);
    }
    const meta = element("div", "script-meta");
    if (it.version) meta.append(element("span", "", "v" + it.version));
    meta.append(element("span", active ? "installed" : "", status));
    const art = artwork(community);
    if (community) {
      const description = nameCell.querySelector(".row-desc");
      if (description)
        description.textContent =
          [community.category, community.author].filter(Boolean).join(" · ") ||
          description.textContent;
    }
    row.replaceChildren(art, nameCell, meta, shortcuts);
    function inspect() {
      clearInspector();
      closed.delete(state.nav);
      selected.set(state.nav, it.file);
      row.classList.add("selected");
      const panel = byId("inspector");
      const title = element("div", "panel-title", t("community.details"));
      title.append(
        button(t("action.done"), "close", () => {
          closed.add(state.nav);
          clearInspector();
          row.focus({ preventScroll: true });
        }),
      );
      const controls = element("div", "detail-controls");
      const primary = button(
        t(active ? "action.run" : "community.install"),
        active ? "play" : "install",
        active ? run : install,
        "accent-btn compact",
      );
      primary.disabled = !online;
      controls.append(
        primary,
        button(
          t("action.edit"),
          "edit",
          () => commands[0].click(),
          "gh-btn compact",
        ),
      );
      panel.append(title, artwork(community), element("h2", "", it.name));
      if (community?.author)
        panel.append(
          element("small", "", t("community.by", { author: community.author })),
        );
      panel.append(
        element("p", "", it.description || community?.description || it.file),
        controls,
      );
      if (update)
        panel.append(
          button(
            t("community.update") + " · v" + update.version,
            "update",
            updateAction,
            "accent-btn compact update script-update",
          ),
        );
      const details = element("dl", "file-details");
      for (const [key, value] of [
        ["local.status", status],
        ["local.name", it.file],
        ["local.modified", fmtRel(it.modified)],
        ["local.size", fmtBytes(it.size)],
      ]) {
        details.append(element("dt", "", t(key)), element("dd", "", value));
      }
      if (it.version)
        details.append(
          element("dt", "", t("ui.version")),
          element("dd", "", "v" + it.version),
        );
      if (community?.category)
        details.append(
          element("dt", "", t("community.category")),
          element("dd", "", community.category),
        );
      panel.append(details);
      const more = element("div", "detail-more");
      for (const command of commands.slice(1)) more.append(command);
      panel.append(more);
      panel.hidden = false;
      panel.scrollTop = 0;
    }
    row.onclick = (e) => {
      if (!e.target.closest("button")) inspect();
    };
    row.onkeydown = (e) => {
      if (e.target === row && ["Enter", " "].includes(e.key)) {
        e.preventDefault();
        inspect();
      }
    };
  }
  const editorSize = () => Number(preference("size", "13"));
  const editorWrap = () => preference("wrap", "yes") === "yes";
  let lastCatalog = new Map();
  function rememberCatalog(map) {
    lastCatalog = map;
  }
  function fileButton(it) {
    const row = button(
      it.name,
      null,
      () => openEditor(it.file, "develop"),
      "file-choice",
    );
    row.title = it.file;
    row.classList.toggle("selected", it.file === state.editorFile);
    row.prepend(artwork(lastCatalog.get(scriptStem(it.file))));
    row.dataset.file = it.file;
    return row;
  }
  function editorFiles(panel, input, files) {
    const list = panel.querySelector("#dev-local");
    const sort = select(
      t("ui.sort"),
      { name: "A – Z", modified: t("local.modified"), size: t("local.size") },
      preference("sort.editor", "name"),
      (value) => {
        store("sort.editor", value);
        paint();
      },
    );
    const label = element("span", "", t("nav.myScripts"));
    panel.querySelector("#editor-tools").append(label, sort);
    function paint() {
      const q = state.editorQuery.toLowerCase().trim();
      const visible = files.filter((it) =>
        [it.file, it.name, it.description].join(" ").toLowerCase().includes(q),
      );
      visible.sort((a, b) =>
        sort.value === "name"
          ? a.name.localeCompare(b.name)
          : b[sort.value] - a[sort.value],
      );
      label.textContent = t("nav.myScripts") + " (" + visible.length + ")";
      list.replaceChildren(...visible.map(fileButton));
      list.querySelector(".selected")?.scrollIntoView({ block: "nearest" });
    }
    input.oninput = () => {
      state.editorQuery = input.value;
      paint();
    };
    state.editorQuery = input.value;
    list.oncreated = (file) => {
      files.push({
        file,
        name: file.slice(0, -3),
        modified: Date.now(),
        size: 0,
      });
      state.editorQuery = input.value = "";
      paint();
    };
    paint();
  }
  function addEditorFile(file) {
    byId("dev-local")?.oncreated?.(file);
  }
  return {
    remoteFavorites,
    pageTools,
    editorSize,
    editorWrap,
    editorFiles,
    addEditorFile,
    rememberCatalog,
    initialize,
    begin,
    ready,
    search,
    clearSearch,
    bridge,
    settings,
    views,
    libraryTools,
    communityFavorites,
    libraryRow,
    clearInspector,
    restoreSelection,
    startPage,
    featured,
  };
})();
