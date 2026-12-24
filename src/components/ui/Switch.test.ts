import assert from 'node:assert/strict';
import test from 'node:test';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { Switch } from './Switch';

test('Switch renders the shared switch markup with a switch role', () => {
  const markup = renderToStaticMarkup(
    createElement(Switch, { checked: true, 'aria-label': 'Enable', onChange: () => {} }),
  );
  assert.equal(
    markup,
    '<label class="switch"><input type="checkbox" role="switch" aria-label="Enable" checked=""/><span class="slider" aria-hidden="true"></span></label>',
  );
});

test('Switch keeps page-specific label and slider classes', () => {
  const markup = renderToStaticMarkup(
    createElement(Switch, {
      checked: false,
      disabled: true,
      labelClassName: 'demo-switch',
      sliderClassName: 'demo-slider',
      onChange: () => {},
    }),
  );
  assert.equal(
    markup,
    '<label class="switch demo-switch"><input type="checkbox" role="switch" disabled=""/><span class="slider demo-slider" aria-hidden="true"></span></label>',
  );
});
