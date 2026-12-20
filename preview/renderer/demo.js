function createScripts(catalog) {
  const scripts = [
    [
      "Bento Box Generator",
      "Layout",
      "Build a modular grid of rounded tiles on the current artboard. Adjust the gaps, corners and proportions.",
      "JiriKrblich",
      "1.3",
    ],
    [
      "Radial Repeat",
      "Object",
      "Arrange copies of a selection around a central point.",
      "Studio North",
      "3.0",
    ],
    [
      "Artboard Resizer",
      "Artboards",
      "Resize multiple artboards while preserving their contents.",
      "JiriKrblich",
    ],
    [
      "Wave Distortion",
      "Effects",
      "Add flowing waves to vector paths.",
      "Pixel Works",
    ],
    [
      "Extrude Tool",
      "Object",
      "Create layered depth from flat vector shapes.",
      "Studio North",
      "6.0",
    ],
    [
      "Sunburst",
      "Generator",
      "Generate a ring of evenly spaced rays.",
      "Mika Chen",
    ],
    [
      "Color Harmonies",
      "Color",
      "Build a palette from a selected fill.",
      "Pixel Works",
    ],
    [
      "Type Explorer",
      "Text",
      "Preview font combinations on a canvas.",
      "Studio North",
    ],
    [
      "Gridify",
      "Layout",
      "Split a frame into equal rows and columns.",
      "Mika Chen",
    ],
    [
      "Spirograph",
      "Generator",
      "Draw intricate repeating curves.",
      "Studio North",
    ],
    [
      "Artboard Export",
      "Export",
      "Prepare multiple artboards for export.",
      "Pixel Works",
    ],
    [
      "Contour Lines",
      "Effects",
      "Generate flowing contours from a shape.",
      "Mika Chen",
    ],
    [
      "Layer Stack",
      "Object",
      "Sort layers by size or position.",
      "Studio North",
    ],
    ["Orbit", "Generator", "Place elements around an ellipse.", "Pixel Works"],
    [
      "Palette Mixer",
      "Color",
      "Blend two swatches into a palette.",
      "Mika Chen",
    ],
    ["Font Sampler", "Text", "Create a specimen sheet.", "Studio North"],
  ].map(([name, cat, desc, author, update], id) => ({
    name,
    cat,
    desc,
    author,
    update,
    id,
    version: ["1.1", "2.0", "1.4", "1.0", "4.0", "1.2"][id % 6],
    fav: [0, 2, 6].includes(id),
    owned: id < 12,
    watched: id === 12 || id === 13,
    remote: id === 14,
    installed: id === 14 || (id < 12 && ![3, 5, 8, 11].includes(id)),
    code:
      "// " +
      name +
      '\n// Preview buffer · code is never executed\n\nfunction main() {\n  const document = "Sample artboard";\n  console.log(document);\n}\n\nmain();',
  }));
  function attachCatalog() {
    if (!catalog?.length) {
      scripts.forEach((s) => (s.catalog = true));
      return;
    }
    const byName = new Map(scripts.map((s) => [s.name.toLowerCase(), s]));
    for (const entry of catalog) {
      const key = entry.name.toLowerCase();
      let s = byName.get(key);
      byName.delete(key);
      if (!s) {
        s = {
          id: scripts.length,
          code: "// Demo placeholder. Source code is not loaded.",
        };
        scripts.push(s);
      }
      const old = s.version;
      Object.assign(s, entry, {
        catalog: true,
      });
      if (s.update) {
        s.version = old;
        s.update = entry.version === old ? null : entry.version;
      }
    }
  }
  attachCatalog();
  scripts.forEach((s) => (s.saved = s.code));
  return scripts;
}
export { createScripts };
