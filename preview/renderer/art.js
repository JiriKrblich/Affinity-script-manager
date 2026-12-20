// Abstract vector covers shared by the library, inspector and marketplace.
function cover(id) {
  const repeat = (n, fn) =>
    Array.from(
      {
        length: n,
      },
      (_, i) => fn(i),
    ).join("");
  const [bg, ink, accent] = [
    ["#36318b", "#b4acff", "#f0efea"],
    ["#58273c", "#ff846e", "#ffe2a7"],
    ["#103f46", "#43dac2", "#c9fcbd"],
    ["#48236c", "#d48fff", "#ffa9de"],
    ["#163d86", "#6cb7ff", "#b7f4ff"],
    ["#6a3616", "#ffab49", "#fff2af"],
    ["#2a4626", "#a5d760", "#edffc6"],
    ["#6a2149", "#ff6daf", "#ffc0bb"],
  ][id % 8];
  const forms = [
    () =>
      [
        [46, 37, 113, 102],
        [169, 37, 65, 46],
        [244, 37, 70, 102],
        [169, 93, 65, 46],
        [46, 149, 66, 54],
        [122, 149, 192, 54],
      ]
        .map(
          ([x, y, w, h], i) =>
            `<rect x="${x}" y="${y}" width="${w}" height="${h}" rx="12" fill="${i === 3 ? accent : ink}" opacity="${[1, 0.51, 0.8, 1, 0.65, 0.95][i]}"/>`,
        )
        .join(""),
    () =>
      repeat(
        22,
        (i) =>
          `<ellipse cx="180" cy="120" rx="102" ry="44" transform="rotate(${i * 8.18} 180 120)" fill="none" stroke="${i % 3 ? ink : accent}" stroke-width="3"/>`,
      ),
    () =>
      repeat(
        8,
        (i) =>
          `<rect x="${61 + i * 14}" y="${73 - i * 4}" width="137" height="120" rx="9" fill="${bg}" stroke="${i === 7 ? accent : ink}" stroke-width="4"/>`,
      ),
    () =>
      repeat(
        12,
        (i) =>
          `<path d="M-20 ${90 + i * 11} Q80 ${-60 + i * 15} 180 ${93 + i * 9} T380 ${80 + i * 11}" fill="none" stroke="${i % 4 ? ink : accent}" stroke-width="5"/>`,
      ),
    () =>
      repeat(
        6,
        (i) =>
          `<path d="M180 ${24 + i * 24}l101 37-101 37-101-37Z" stroke="${i ? ink : accent}" stroke-width="4" fill="none"/>`,
      ),
    () =>
      repeat(
        18,
        (i) =>
          `<rect x="176" y="21" width="13" height="${i % 2 ? 54 : 81}" rx="6" fill="${i % 2 ? ink : accent}" transform="rotate(${20 * i} 180 120)"/>`,
      ),
    () =>
      repeat(
        5,
        (i) =>
          `<circle cx="${96 + i * 42}" cy="120" r="67" fill="${ink}" opacity=".36" stroke="${accent}" stroke-width="4"/>`,
      ),
    () =>
      '<text x="180" y="178" text-anchor="middle" font-family="Georgia" font-size="168" font-style="italic">Aa</text>',
  ];
  return `<svg class="art" viewBox="0 0 360 240" preserveAspectRatio="xMidYMid slice" style="background:${bg};color:${ink}" fill="currentColor" aria-hidden="true">${forms[id % 8]()}</svg>`;
}
export { cover };
