// Which guide goes with which practical, in our own words. Each entry was
// checked against the exam board's own document on 24 December 2026: Edexcel
// 9PH0 issue 3, AQA 7407 and 7408 version 1.4, OCR H556 version 3.0 and OCR
// H557 version 2.9.

export const courses = [
  {
    board: 'Edexcel',
    code: '9PH0',
    url: 'https://qualifications.pearson.com/content/dam/pdf/A%20Level/Physics/2015/Specification%20and%20sample%20assessments/pearsonedexcel-alevel-physics-spec.pdf',
    guides: {
      'free-fall': ['Core practical 1', 'Finding the acceleration of an object in free fall.'],
      collisions: ['Core practical 10', 'Using ICT to analyse collisions between small spheres. Core practical 9 is related: it links the force on an object to its change of momentum.'],
      spring: ['Core practical 16 (related)', 'It finds an unknown mass from the resonant frequencies of known masses, so check how your class is meant to find those frequencies.'],
      liquid: ['Core practical 4', 'Finding the viscosity of a liquid with a falling ball.'],
    },
  },
  {
    board: 'AQA',
    code: '7408',
    url: 'https://www.aqa.org.uk/subjects/physics/a-level/physics-7408/specification/practical-assessment',
    guides: {
      'free-fall': ['Required practical 3', 'Finding g by a free-fall method.'],
      pendulum: ['Required practical 7', 'Simple harmonic motion. The pendulum is one of its two parts.'],
      spring: ['Required practical 7', 'Simple harmonic motion. The mass on a spring is one of its two parts.'],
    },
  },
  {
    board: 'OCR A',
    code: 'H556',
    url: 'https://www.ocr.org.uk/Images/171726-specification-accredited-a-level-gce-physics-a-h556.pdf',
    guides: {
      'free-fall': ['Practical group 1', 'Section 3.1.2 covers finding g. It names the trapdoor and light gate methods, and does not mention video for this one.'],
      collisions: ['Practical group 1', 'Section 3.1.2 covers motion and collisions, and lists video among the methods.'],
      pendulum: ['Practical group 10', 'Section 5.3.1 covers finding the period of an oscillator, with a pendulum as an example.'],
      spring: ['Practical group 10', 'Section 5.3.1 covers finding the period of an oscillator, with a mass on a spring as an example.'],
      liquid: ['Practical group 1', 'Section 3.2.2 covers terminal velocity in fluids, with a ball bearing in a thick liquid as an example.'],
    },
  },
  {
    board: 'OCR B',
    code: 'H557',
    url: 'https://www.ocr.org.uk/Images/171729-specification-accredited-a-level-gce-physics-b-advancing-physics-h557.pdf',
    guides: {
      'free-fall': ['Practical group 1', 'Section 4.2 covers finding g, and lists video among the methods.'],
      collisions: ['Practical group 1', 'Section 4.2 covers motion and collisions, and lists video among the methods.'],
      pendulum: ['Practical group 10', 'Section 5.1.1 covers measuring the period of an oscillator, with a pendulum as an example.'],
      spring: ['Practical group 10', 'Section 5.1.1 covers measuring the period of an oscillator, with a mass on a spring as an example.'],
      liquid: ['Practical group 1', 'Section 4.2 covers terminal velocity, with a ball bearing in a thick liquid as an example.'],
    },
  },
];

const source = ({ board, code, url }) => `<a href="${url}">${board} ${code}</a>`;

const caution =
  'No exam board has checked or approved this guide or the program. Ask your teacher whether filming suits the practical you have to do.';

const closing = 'OCR B (H557) is ending. Its last exams are in summer 2028.';

/** The practicals one guide goes with. */
export function coursesFor(slug) {
  const rows = courses
    .filter(({ guides }) => guides[slug])
    .map((course) => {
      const [name, detail] = course.guides[slug];
      return `<dt>${source(course)}</dt><dd><strong>${name}.</strong> ${detail}</dd>`;
    });
  return `<dl class="courses">${rows.join('')}</dl>
<p>${caution} ${courses.at(-1).guides[slug] ? closing : ''}</p>`;
}

/** Every guide against every course. */
export function courseTable(guides) {
  const head = courses.map((course) => `<th scope="col">${source(course)}</th>`).join('');
  const rows = guides.map(({ slug, short, path }) => {
    const cells = courses.map(({ guides: entries }) => `<td>${entries[slug]?.[0] ?? 'Not listed'}</td>`);
    return `<tr><th scope="row"><a href="${path}">${short}</a></th>${cells.join('')}</tr>`;
  });
  return `<div class="scroll" role="region" aria-label="Practicals in each course" tabindex="0"><table>
<thead><tr><th scope="col">Guide</th>${head}</tr></thead>
<tbody>${rows.join('')}</tbody>
</table></div>
<p>The links go to each exam board’s own document, where you can check the exact wording. ${closing}</p>`;
}
