// Four small charts over the weeks of the game, all built from the record's own
// events: nothing here is invented, and each one answers a question a viewer
// asks while watching ("who is running out of fuel?", "whose supply line is
// working?"). They are static once the game loads; only the week cursor moves.

const SIDE_COLORS = { Allied: '#5b8ff9', Axis: '#de8a4b' };

const PAD = { left: 6, right: 6, top: 10, bottom: 14 };

function extent(values) {
  const max = Math.max(1, ...values);
  return max;
}

function frame(width, height, weeks, current) {
  const plotWidth = width - PAD.left - PAD.right;
  const plotHeight = height - PAD.top - PAD.bottom;
  const step = plotWidth / Math.max(1, weeks);
  const x = (week) => PAD.left + step * (week - 1);
  const y = (value, max) => PAD.top + plotHeight - (value / max) * plotHeight;
  const band = '';
  const axis = `<line x1="${PAD.left}" y1="${PAD.top + plotHeight}" x2="${width - PAD.right}" y2="${PAD.top + plotHeight}" stroke="#232c36"/>`;
  return { x, y, step, plotWidth, plotHeight, band, axis };
}

function bars(series, weeks, width, height, current, unit = '') {
  const max = extent(series.flatMap((s) => s.values));
  const { x, y, step, band, axis, plotHeight } = frame(width, height, weeks, current);
  const groupWidth = step * 0.62;
  const barWidth = groupWidth / series.length;
  const bars = series
    .map((s) =>
      s.values
        .map((value, index) => {
          const heightPx = Math.max(0, plotHeight - (y(value, max) - PAD.top));
          return `<rect x="${(x(index + 1) + (step - groupWidth) / 2 + series.indexOf(s) * barWidth).toFixed(1)}"
              y="${(y(value, max)).toFixed(1)}" width="${Math.max(1, barWidth - 1).toFixed(1)}" height="${heightPx.toFixed(1)}"
              fill="${s.color}" fill-opacity="${!current || index + 1 === current ? 1 : 0.45}"><title>${s.label} week ${index + 1}: ${value}${unit}</title></rect>`;
        })
        .join(''),
    )
    .join('');
  return `${band}${axis}${bars}`;
}

function lines(series, weeks, width, height, current, unit = '') {
  const max = extent(series.flatMap((s) => s.values));
  const { x, y, step, band, axis } = frame(width, height, weeks, current);
  const paths = series
    .map((s) => {
      const points = s.values.map((value, index) => `${(x(index + 1) + step / 2).toFixed(1)},${y(value, max).toFixed(1)}`);
      const dots = s.values
        .map(
          (value, index) =>
            `<circle cx="${(x(index + 1) + step / 2).toFixed(1)}" cy="${y(value, max).toFixed(1)}" r="1.8" fill="${s.color}"><title>${s.label} week ${index + 1}: ${value}${unit}</title></circle>`,
        )
        .join('');
      return `<polyline points="${points.join(' ')}" fill="none" stroke="${s.color}" stroke-width="1.6"/>${dots}`;
    })
    .join('');
  return `${band}${axis}${paths}`;
}

/**
 * Build the strip. `data` is per-week arrays, already summed by side.
 */
export function createCharts(root, data) {
  const weeks = data.weeks;
  const width = 250;
  const height = 74;
  const panels = [
    {
      title: 'Fuel burned',
      note: 'per week',
      draw: (current) =>
        bars(
          [
            { label: 'Allied', color: SIDE_COLORS.Allied, values: data.fuel.Allied },
            { label: 'Axis', color: SIDE_COLORS.Axis, values: data.fuel.Axis },
          ],
          weeks,
          width,
          height,
          current,
        ),
    },
    {
      title: 'Axis convoys',
      note: 'tons per week',
      draw: (current) =>
        bars(
          [{ label: 'Delivered', color: SIDE_COLORS.Axis, values: data.convoy }],
          weeks,
          width,
          height,
          current,
          ' tons',
        ),
    },
    {
      title: 'Units lost',
      note: 'per week',
      draw: (current) =>
        bars(
          [
            { label: 'Allied', color: SIDE_COLORS.Allied, values: data.losses.Allied },
            { label: 'Axis', color: SIDE_COLORS.Axis, values: data.losses.Axis },
          ],
          weeks,
          width,
          height,
          current,
        ),
    },
    {
      title: 'Orders refused',
      note: 'per week',
      draw: (current) =>
        bars(
          [
            { label: 'Allied', color: SIDE_COLORS.Allied, values: data.refusals.Allied },
            { label: 'Axis', color: SIDE_COLORS.Axis, values: data.refusals.Axis },
          ],
          weeks,
          width,
          height,
          current,
        ),
    },
  ];

  function render(currentWeek) {
    root.innerHTML = panels
      .map(
        (panel) => `<figure>
          <figcaption>${panel.title}<span>${panel.note}</span></figcaption>
          <svg viewBox="0 0 ${width} ${height}" role="img" aria-label="${panel.title}">${panel.draw(currentWeek)}</svg>
        </figure>`,
      )
      .join('');
  }

  return { render };
}
