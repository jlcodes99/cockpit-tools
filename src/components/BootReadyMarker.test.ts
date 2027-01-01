import assert from 'node:assert/strict';
import test from 'node:test';
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

function loadBootPage() {
  const stages: string[] = [];
  const signals: string[] = [];
  const harness = loadHookModule(new URL('./BootReadyMarker.tsx', import.meta.url), {
    '../utils/errorReporter': { markFrontendReady: (stage: string) => signals.push(stage) },
    '../utils/bootSplash': {
      setBootSplashStage: (stage: string) => {
        stages.push(stage);
      },
    },
  });
  return { harness, stages, signals };
}

test('mount readiness does not need an animation frame, double-report on replay, or dismiss the page splash', () => {
  const { harness, stages, signals } = loadBootPage();
  assert.deepEqual(signals, []);
  harness.render(() => harness.exports.FrontendMountMarker());
  harness.replayEffects();
  assert.deepEqual(stages, ['react_mounted']);
  assert.deepEqual(signals, ['react_mounted']);
  harness.unmount();
});

test('VisibleBootPage renders nothing while inactive', () => {
  const { harness, stages } = loadBootPage();
  const view = harness.render(() =>
    harness.exports.VisibleBootPage({ when: false, motion: true, children: 'page' }),
  );
  assert.equal(view, null);
  assert.deepEqual(stages, []);
});

test('VisibleBootPage keeps its default output free of a motion wrapper', () => {
  const { harness } = loadBootPage();
  const view = harness.render(() =>
    harness.exports.VisibleBootPage({ when: true, children: 'page' }),
  );
  assert.equal(renderToStaticMarkup(view), 'page');
});

test('VisibleBootPage opts into the shared layered entrance when motion is set', () => {
  const { harness } = loadBootPage();
  const view = harness.render(() =>
    harness.exports.VisibleBootPage({
      when: true,
      motion: true,
      children: createElement('main', { className: 'demo-page' }, 'page'),
    }),
  );
  assert.equal(
    renderToStaticMarkup(view),
    '<div class="anim-tab-enter"><main class="demo-page">page</main></div>',
  );
});
