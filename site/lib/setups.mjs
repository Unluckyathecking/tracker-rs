// How to set each experiment up, drawn as line pictures with labels.
import { dot, n, range, svg, text } from './draw.mjs';

const W = 400;

const bench = (y, h) => `<rect class="surface" y="${y}" width="${W}" height="${h - y}"/>`;

function rule(x, top, bottom, width = 12) {
  const step = (bottom - top) / 10;
  const ticks = range(11).map((i) => `M${x} ${n(top + i * step)}h${i % 5 ? 4 : 8}`);
  return `<rect class="rule" x="${x}" y="${top}" width="${width}" height="${bottom - top}"/><path class="ticks" d="${ticks.join('')}"/>`;
}

const ball = (x, y, r) => dot([x, y], r, 'class="object"');
const ghosts = (at) => `<g class="ghosts">${at.map(([x, y, r]) => dot([x, y], r)).join('')}</g>`;
const label = (x, y, lines, anchor = 'start') =>
  lines.map((words, i) => text(x, y + i * 18, words, `text-anchor="${anchor}"`)).join('');
/** A thin line from a label to the thing it names. */
const pointer = (d) => `<path class="pointer" d="${d}"/>`;
const frame = (d) => `<path class="frame" d="${d}"/>`;

function fall() {
  const h = 300;
  const floor = 262;
  const drop = [0, 1, 2, 3, 4].map((i) => [300, 52 + 11 * i * i, 6]);
  return svg(W, h, 'Side view. A phone on a stand faces a ball falling beside an upright metre rule. The phone is level with the middle of the fall and two metres or more away. The ball and the rule are the same distance from the phone, and there is a soft landing below.',
    bench(floor, h) +
      frame('M52 148V262M52 230L32 262M52 230L72 262') +
      '<rect class="phone" x="47" y="112" width="10" height="44" rx="3"/>' +
      '<path class="sight" d="M60 134L300 46M60 134L300 236"/>' +
      rule(322, 44, 246) +
      ghosts(drop.slice(0, -1)) +
      ball(...drop.at(-1).slice(0, 2), 9) +
      '<rect class="soft" x="272" y="250" width="58" height="12" rx="5"/>' +
      label(20, 78, ['Phone level with the', 'middle of the fall']) +
      `<path class="measure" d="M62 218H296M70 213L62 218L70 223M288 213L296 218L288 223"/>` +
      label(166, 240, ['2 m or more'], 'middle') +
      label(384, 24, ['Ball and rule the same distance away'], 'end') +
      label(300, 284, ['Soft landing'], 'middle'),
  );
}

function table() {
  const h = 280;
  const top = 214;
  return svg(W, h, 'Side view. A phone is clamped above a level table, pointing straight down. One ball rolls towards another that is still. A ruler lies on the table, raised until it is level with the middle of the balls.',
    `<rect class="surface" x="70" y="${top}" width="330" height="14"/>` +
      frame(`M96 ${top}V40H222M84 ${top}H130`) +
      '<rect class="phone" x="200" y="42" width="52" height="10" rx="3"/>' +
      `<path class="sight" d="M226 56L120 ${top - 4}M226 56L372 ${top - 4}"/>` +
      `<g class="ghosts">${[150, 170, 190].map((x) => dot([x, top - 11], 11)).join('')}</g>` +
      ball(212, top - 11, 11) +
      dot([262, top - 11], 11, 'class="second"') +
      `<rect class="soft" x="312" y="${top - 9}" width="10" height="9"/><rect class="soft" x="368" y="${top - 9}" width="10" height="9"/>` +
      `<rect class="rule" x="304" y="${top - 14}" width="82" height="5"/>` +
      label(264, 40, ['Phone straight', 'above the table,', 'facing down']) +
      label(84, 252, ['Level table']) +
      label(386, 252, ['Ruler raised to the', 'middle of the balls'], 'end') +
      label(20, 116, ['Heavy,', 'steady', 'stand']),
  );
}

function pendulum() {
  const h = 320;
  const pivot = [200, 46];
  const long = 200;
  const angle = (9 * Math.PI) / 180;
  const at = (a) => [pivot[0] + long * Math.sin(a), pivot[1] + long * Math.cos(a)];
  const [right, middle, left] = [at(angle), at(0), at(-angle)];
  const string = ([x, y]) => `M${pivot[0]} ${pivot[1]}L${n(x)} ${n(y)}`;
  return svg(W, h, 'What the phone should see. A string is gripped between two blocks and holds a small bob. The bob swings a little to each side. The length is measured from the bottom of the blocks to the centre of the bob.',
    frame('M110 24H164M236 24H262') +
      '<rect class="block" x="164" y="8" width="35" height="38"/><rect class="block" x="201" y="8" width="35" height="38"/>' +
      `<path class="faint" d="${string(middle)}${string(left)}"/>` +
      frame(string(right)) +
      ghosts([[...middle, 11], [...left, 11]]) +
      ball(...right, 11) +
      `<path class="measure" d="M112 46H150M112 246H150M124 46V246M119 54L124 46L129 54M119 238L124 246L129 238"/>` +
      label(102, 138, ['Length: blocks', 'to the centre', 'of the bob'], 'end') +
      label(252, 58, ['String gripped', 'between blocks']) +
      label(200, 296, ['A small swing, straight across the picture'], 'middle'),
  );
}

function spring() {
  const h = 320;
  const coils = range(9).map((i) => `L${i % 2 ? 188 : 212} ${66 + i * 12}`);
  return svg(W, h, 'What the phone should see. A spring hangs from a clamp on a stand that is fixed to the bench. A mass with a bright sticker hangs from it. An upright ruler stands beside the mass, the same distance from the phone.',
    bench(288, h) +
      frame('M96 288V24M60 284H140M96 36H200V54') +
      '<path class="frame" d="M200 54' + coils.join('') + 'L200 174V190"/>' +
      '<rect class="block" x="178" y="190" width="44" height="46" rx="3"/>' +
      ball(200, 213, 8) +
      rule(262, 130, 288) +
      `<path class="measure" d="M164 178V248M159 186L164 178L169 186M159 240L164 248L169 240"/>` +
      pointer('M210 213H240V108H252') +
      label(256, 100, ['Bright sticker', 'to follow']) +
      label(286, 206, ['Ruler the', 'same distance', 'away']) +
      label(20, 312, ['Clamp the stand to the bench']) +
      label(154, 208, ['Up and', 'down'], 'end'),
  );
}

function tube() {
  const h = 330;
  const speedingUp = [50, 56, 69, 90];
  const steady = [118, 148, 178, 208, 238, 268];
  return svg(W, h, 'What the phone should see. A ball sinks down the middle of a tall, wide container of clear liquid. Its marks get further apart at the top, then become evenly spaced. Two bands mark the lower part, where the speed is steady.',
    '<rect class="liquid" x="140" y="42" width="120" height="256"/>' +
      frame('M140 18V298H260V18') +
      ghosts([...speedingUp, ...steady].map((y) => [200, y, 6])) +
      ball(200, 208, 8) +
      '<path class="ring-band" d="M136 118H264M136 268H264"/>' +
      `<path class="measure" d="M284 118V268M279 126L284 118L289 126M279 260L284 268L289 260"/>` +
      pointer('M128 50H188') +
      label(122, 46, ['Let go gently,', 'in the middle'], 'end') +
      pointer('M128 90H188') +
      label(122, 95, ['Speeding up'], 'end') +
      label(296, 184, ['Even gaps:', 'steady speed,', 'measure here']) +
      label(122, 188, ['Wide container,', 'so the sides', 'matter less'], 'end') +
      label(200, 321, ['Plain, bright background'], 'middle'),
  );
}

const captions = {
  'free-fall': [fall, 'Seen from the side. The dashed lines show what the phone can see.'],
  collisions: [table, 'Seen from the side, for balls on a table. For trolleys on a track, put the phone beside the track instead.'],
  pendulum: [pendulum, 'What the phone should see, with the angle drawn at 9°.'],
  spring: [spring, 'What the phone should see.'],
  liquid: [tube, 'What the phone should see. The marks show the ball at equal intervals of time.'],
};

export function setup(slug) {
  const [draw, caption] = captions[slug];
  return `<figure class="setup">${draw()}<figcaption>${caption}</figcaption></figure>`;
}
