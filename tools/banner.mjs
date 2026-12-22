// Regenerate both README banners with "node tools/banner.mjs". No dependencies.
import { readFileSync, writeFileSync } from 'node:fs';

const logo = readFileSync(new URL('../assets/player-land.svg', import.meta.url), 'utf8')
  .replace(/\r\n/g, '\n')
  .replace(/^[\s\S]*?<svg[^>]*>|<\/svg>\s*$/g, '')
  .replace(/<title>.*?<\/title>|<!--[\s\S]*?-->/g, '')
  .replace(/^[ \t]*\n/gm, '').trim();

const day = {
  sky: ['#b6e1ee', '#e3f5ef', '#fff6de', '#ffce9b'],
  sun: '#ffae5f', cloud: '#fff9e8', ink: '#102940', sub: '#304f61',
  vinyl: ['#101e34', '#243951', '#765862', '#ed9672'],
  land: ['#e29b71', '#c68171', '#977486', '#55758a', '#32667a', '#19455b', '#0d2b40'],
  fog: '#fff1ce', water: ['#ffd7a2', '#9fc9c9', '#478eaa'],
  reflection: '#fff7ca', edge: '#e5f3e9', label: ['#ffcd66', '#f26442'],
};
const night = {
  sky: ['#081326', '#14274c', '#4f5585', '#f09886'],
  sun: '#ff8754', cloud: '#ffcdae', ink: '#fffcf5', sub: '#d2e4f1',
  vinyl: ['#060d21', '#111833', '#452c56', '#c15f69'],
  land: ['#cd7068', '#a65064', '#693f64', '#38305b', '#222949', '#121d38', '#080f24'],
  fog: '#f8ae89', water: ['#ffb486', '#4f6095', '#152c55'],
  reflection: '#ffdf94', edge: '#a3c6fe', label: ['#ffe48b', '#ff5243'],
};

const times = (n, draw) => Array.from({ length: n }, (_, i) => draw(i)).join('');
const number = x => Math.round(x * 10) / 10;
const path = (d, fill, opacity = 1) => `<path fill="${fill}" opacity="${opacity}" d="${d}"/>`;
const paint = id => `url(#${id})`;

function banner(c) {
  const dark = c === night;
  // Use the same terrain and reflections in both colour schemes.
  let seed = 154;
  const rand = () => ((seed = (1664525 * seed + 1013904223) >>> 0) / 4294967296);
  const pick = (start, end) => start + rand() * (end - start);

  const stops = colors => colors.map((color, i) =>
    `<stop offset="${number(100 * i / (colors.length - 1))}%" stop-color="${color}"/>`).join('');
  const gradient = (id, colors) =>
    `<linearGradient id="${id}" x2="0" y2="1">${stops(colors)}</linearGradient>`;
  const light = (id, color) => `<radialGradient id="${id}">
    <stop stop-color="${color}"/><stop offset="1" stop-color="${color}" stop-opacity="0"/>
  </radialGradient>`;

  // Subdivide the silhouette between explicitly composed peaks and headlands.
  function ridge(points, endY, fill, relief = 0.1, reflect = false) {
    function segment([x, y], [u, v]) {
      if (u - x < 14) return `L${number(u)} ${number(v)}`;
      const m = [(x + u) / 2, (y + v) / 2 + pick(-1, 1) * (u - x) * relief];
      return segment([x, y], m) + segment(m, [u, v]);
    }
    const crest = points.slice(1).map((p, i) => segment(points[i], p)).join('');
    const shape = path(`M${points[0].join(' ')}${crest}V${endY}H${points[0][0]}Z`, fill);
    if (!reflect) return shape;
    return shape + `<g opacity=".21" transform="translate(0 ${endY * 1.46}) scale(1 -.46)">${shape}</g>`;
  }

  // The highlights sit between the pressed grooves and the paper label.
  function record() {
    const grooves = times(29, i => `<circle r="${number(55 + i * 3.8)}" stroke-width="${i % 6 ? 0.95 : 2.1}"/>`);
    return `<g transform="translate(1176 226)">
    <circle r="169" fill="#fff2d0" opacity=".6"/>
    <circle r="167" fill="url(#vinyl)"/>
    <circle r="163" stroke="#fff" stroke-opacity=".18" fill="none"/>
    <g stroke="#ece5ef" stroke-opacity=".15" fill="none">${grooves}</g>
    <g clip-path="url(#grooves)">
      <path fill="url(#sheen)" d="M0 0L-178 -34L-87 -167Z"/>
      <path fill="url(#sheen)" transform="rotate(180)" d="M0 0L-178 -34L-87 -167Z"/>
    </g>
    <circle r="54" fill="#10162b" opacity=".72"/>
    <circle r="49" fill="url(#label)"/>
    <circle r="44" stroke="#fffbdc" opacity=".50" stroke-width="1.5" fill="none"/>
    <circle r="8" fill="${c.vinyl[0]}"/>
    <circle r="6.5" fill="#ffefbb"/>
  </g>`;
  }

  function lake() {
    const water = times(5, depth => {
      const lines = times(34, () => {
        const y = pick(352, 509);
        return `M${number(pick(0, 1600))} ${number(y)}h${number(pick(6, 82))}`;
      });
      return `<path d="${lines}" stroke="${depth % 2 ? c.reflection : c.land[4]}" stroke-width="${0.6 + depth * 0.35}" opacity=".26"/>`;
    });
    const ripples = times(3, i => {
      const d = times(40, () => {
        const z = rand() ** 1.7;
        const x = 1176 + pick(-1, 1) * (68 + 130 * z);
        return `M${number(x - 25)} ${number(351 + z * 155)}h${number(pick(6, 54))}`;
      });
      return `<path d="${d}" stroke="${c.reflection}" stroke-width="${1 + i}" opacity="${[.37,.64,.87][i]}"/>`;
    });
    return `<rect y="350" width="1600" height="170" fill="url(#water)"/>
    <ellipse cx="359" cy="351" rx="480" ry="62" fill="url(#distantWater)" clip-path="url(#shore)"/>
    <ellipse cx="1176" cy="350" rx="426" ry="224" fill="url(#sun)"/>
    ${water}${ripples}`;
  }

  // A group of pines on the nearest headland gives scale to the tiny boat.
  function pines(x, y, span, slope, maxHeight, count, fill) {
    return `<g fill="${fill}">${times(count, i => {
      const t = i / count;
      const height = pick(0.18, 1) * maxHeight * (1 - 0.77 * t);
      return `<use href="#fir" transform="translate(${number(x + t * span)} ${number(y + t * slope)}) scale(${number(height)})"/>`;
    })}</g>`;
  }

  const mountains = [
    ridge([[621,350],[755,294],[826,307],[911,244],[1024,314],[1119,343],[1173,354]], 352, c.land[0]),
    ridge([[1176,351],[1242,318],[1311,287],[1402,217],[1439,223],[1536,130],[1600,159]], 355, c.land[0]),
    ridge([[0,333],[174,306],[278,329],[412,314],[515,335],[640,307],[724,320],[819,282],[938,322],[998,314],[1132,353]], 355, paint('dawn'), 0.065),
    ridge([[1225,351],[1354,279],[1403,285],[1500,211],[1600,185]], 355, paint('dusk')),
    ridge([[0,295],[110,306],[191,335],[261,330],[399,343],[561,334],[732,303],[847,319],[955,353]], 355, paint('mist'), 0.065),
    ridge([[1296,353],[1434,306],[1511,280],[1600,268]], 355, c.land[4], 0.085),
  ].join('\n  ');

  const clouds = [
    [755,184,188,8],[847,169,90,4],[1310,134,186,6],[1420,119,124,4],
    [905,277,158,4],[1094,309,208,4],
  ].map(([x,y,w,h]) => path(`M${x} ${y}q${number(w*.43)} ${-h} ${w} 0q${-number(w*.65)} ${number(h*.34)} ${-w} 0`,c.cloud,0.49)).join('');
  const birds = [[907,132,1],[958,107,0.69],[993,138,0.53],[866,154,0.49]]
    .map(([x,y,s]) => `<use href="#bird" transform="translate(${x} ${y}) scale(${s})"/>`).join('');

  return `<svg xmlns="http://www.w3.org/2000/svg" width="1600" height="520" viewBox="0 0 1600 520" role="img" aria-labelledby="title description">
  <title id="title">Player Land</title>
  <desc id="description">一座播放岛，装下电影与音乐。山间湖面上，一张黑胶唱片如太阳般升起。</desc>
  <!-- Generated by tools/banner.mjs -->
  <defs>
    ${gradient('sky', c.sky)}
    ${gradient('vinyl', c.vinyl)}
    ${gradient('label', c.label)}
    ${gradient('water', c.water)}
    ${gradient('dawn', [c.land[1], c.land[0]])}
    ${gradient('dusk', [c.land[2], c.land[1]])}
    ${gradient('mist', [c.land[3], c.land[2]])}
    ${light('distantWater', c.land[3])}
    ${light('sun', c.sun)}
    ${light('fog', c.fog)}
    <linearGradient id="sheen" gradientUnits="userSpaceOnUse" x1="-152" y1="-30" x2="-73" y2="-145">
      <stop stop-color="#fff" stop-opacity="0"/>
      <stop offset=".43" stop-color="#fff" stop-opacity=".22"/>
      <stop offset=".88" stop-color="#fff" stop-opacity="0"/>
    </linearGradient>
    <clipPath id="grooves"><circle r="161"/></clipPath>
    <clipPath id="frame"><rect width="1600" height="520" rx="28"/></clipPath>
    <clipPath id="shore"><rect y="350" width="1600" height="170"/></clipPath>
    <path id="fir" d="M0-1L.07-.69 .04-.7 .12-.54 .065-.56 .16-.35 .09-.37 .21-.17 .045-.2 .025 0H-.025L-.04-.2 -.2-.16 -.1-.39 -.16-.34 -.07-.55 -.12-.52 -.04-.69 -.07-.66Z"/>
    <path id="bird" fill="${c.ink}" d="M-17-6Q-6-7 0-1Q5-10 19-10Q6-7 1 4Q-7-4-17-6"/>
  </defs>
  <g clip-path="url(#frame)">
    <rect width="1600" height="364" fill="url(#sky)"/>
    <ellipse cx="1190" cy="328" rx="595" ry="386" fill="url(#sun)" opacity=".94"/>
    ${record()}
    ${clouds}
    ${birds}
    ${mountains}
    <ellipse cx="1165" cy="350" rx="531" ry="92" fill="url(#fog)" opacity=".78"/>
    ${lake()}
    ${ridge([[0,303],[85,326],[134,315],[244,353],[412,365],[466,371]],371,c.land[4],0.05,true)}
    ${ridge([[452,369],[516,360],[570,356],[651,336],[733,348],[792,361],[845,369]],369,c.land[4],0.075,true)}
    ${ridge([[1244,382],[1354,345],[1434,331],[1500,326],[1600,281]],382,c.land[5],0.065,true)}
    ${ridge([[0,334],[104,347],[264,374],[370,381],[513,396]],396,c.land[5],0.034,true)}
    ${pines(0,356,241,21,77,26,c.land[5])}
    <g transform="translate(987 404)">
      <path d="M-81-1L-16 1M-104 4H-53M46 1H61" stroke="${c.reflection}" stroke-width="1.6" opacity=".72"/>
      <path d="M-4-66V-3" stroke="${c.land[5]}" stroke-width="1.4"/>
      <path d="M-39-5L37-6L22 2H-27Z" fill="${c.land[6]}"/>
      <path d="M-5-8V-68L-34-8Z" fill="#fffbe3"/>
      <path d="M-2-8V-58Q19-37 26-9Z" fill="#ffae55"/>
      <path d="M-31 6H25M-18 10H14M-11 14H6" stroke="${c.land[6]}" stroke-width="2" opacity=".52"/>
      <path d="M-24 17H12M-13 22H-2M-16 28H1" stroke="#fff9d9" stroke-width="2" opacity=".45"/>
    </g>
    ${ridge([[0,410],[113,453],[248,503],[277,520]],520,c.land[6],0.056)}
    ${pines(0,434,211,74,117,34,c.land[6])}
    ${ridge([[1261,520],[1368,476],[1448,457],[1548,431],[1600,412]],520,c.land[6],0.085)}
    ${pines(1600,452,-246,66,189,37,c.land[6])}
    <g transform="translate(85 96) scale(.82)">${logo}</g>
    <text x="207" y="182" fill="${c.ink}" font-family="Segoe UI, Helvetica Neue, Arial, sans-serif" font-size="103" font-weight="700" letter-spacing="-4">Player Land</text>
    <text x="99" y="258" fill="${c.sub}" font-family="Microsoft YaHei UI, PingFang SC, Noto Sans CJK SC, sans-serif" font-size="39" font-weight="500" letter-spacing="3">一座播放岛，装下电影与音乐。</text>
  </g>
</svg>\n`;
}
for (const [name, colors] of Object.entries({ day, night })) {
  writeFileSync(new URL(`../docs/banner-${name}.svg`, import.meta.url), banner(colors));
}
