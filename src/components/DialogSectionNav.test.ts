import assert from 'node:assert/strict';
import test from 'node:test';
import { loadHookModule } from '../../tests/helpers/reactHookHarness';

function renderNav() {
  const bodyEvents = new Map<string, () => void>();
  const windowEvents = new Map<string, () => void>();
  const sections = [
    { label: 'Presets', offset: 16 }, { label: 'Streaming', offset: 300 },
    { label: 'Retries', offset: 740 }, { label: 'WebSocket', offset: 880 },
  ];
  class ScrollBody {
    clientHeight = 400;
    scrollHeight = 1000;
    position = 0;
    get scrollTop() { return this.position; }
    set scrollTop(value) { this.position = Math.min(this.scrollHeight - this.clientHeight, Math.max(value, 0)); }
    getBoundingClientRect() { return { top: 120 }; }
    querySelectorAll() {
      return sections.map(section => ({
        dataset: { dialogSection: section.label },
        getBoundingClientRect: () => ({ top: 120 + section.offset - this.scrollTop }),
      }));
    }
    addEventListener(key: string, callback: () => void) { bodyEvents.set(key, callback); }
    removeEventListener(key: string) { bodyEvents.delete(key); }
  }
  const body = new ScrollBody();
  const harness = loadHookModule(new URL('./DialogSectionNav.tsx', import.meta.url), {}, {
    HTMLElement: ScrollBody,
    window: {
      addEventListener(key: string, callback: () => void) { windowEvents.set(key, callback); },
      removeEventListener(key: string) { windowEvents.delete(key); },
    },
  });
  const revealed: number[] = [];
  const bar = {
    nextElementSibling: body, scrollWidth: 480, clientWidth: 270,
    children: sections.map((_, index) => ({ scrollIntoView: () => revealed.push(index) })),
  };
  harness.render(() => {
    const output = harness.exports.DialogSectionNav({ label: 'Timeouts' });
    output.props.ref.current = bar;
    return output;
  });
  const buttons = () => harness.flush().props.children;
  const active = () => buttons().findIndex((b: { props: Record<string, string> }) => b.props['aria-current'] === 'location');
  const scroll = (top: number) => {
    body.scrollTop = top;
    bodyEvents.get('scroll')!();
  };
  return { body, buttons, active, scroll, sections, revealed, harness, bodyEvents, windowEvents };
}

test('jumps share the dialog scroll area and keep the chosen section when the last offsets coincide', () => {
  const nav = renderNav();
  assert.equal(nav.active(), 0);
  nav.buttons()[1].props.onClick();
  assert.equal(nav.body.scrollTop, 286);
  assert.equal(nav.active(), 1);
  nav.buttons()[2].props.onClick();
  nav.scroll(600);
  assert.equal(nav.active(), 2);
  nav.buttons()[3].props.onClick();
  assert.equal(nav.body.scrollTop, 600);
  assert.equal(nav.active(), 3);
  assert.equal(nav.revealed[nav.revealed.length - 1], 3);
  nav.scroll(340);
  assert.equal(nav.active(), 1);
  nav.buttons()[0].props.onClick();
  assert.equal(nav.body.scrollTop, 0);
  assert.equal(nav.active(), 0);
  nav.harness.unmount();
  assert.equal(nav.bodyEvents.size + nav.windowEvents.size, 0);
});

test('keyboard focus reveals the entire heading without selecting it or moving the form', () => {
  const nav = renderNav();
  nav.scroll(320);
  const target = nav.buttons()[3];
  nav.revealed.length = 0;
  target.props.onFocus({ currentTarget: { matches: () => false } });
  assert.equal(nav.revealed.length, 0);
  target.props.onFocus({ currentTarget: { matches: (selector: string) => selector === ':focus-visible' } });
  assert.deepEqual(nav.revealed, [3]);
  assert.equal(nav.active(), 1);
  assert.equal(nav.body.scrollTop, 320);
  nav.harness.unmount();
});

test('section labels update on a task or language change without resetting the form scroll position', () => {
  const nav = renderNav();
  nav.scroll(320);
  nav.sections[1].label = 'Flux';
  assert.equal(nav.buttons()[1].props.children, 'Flux');
  assert.equal(nav.active(), 1);
  assert.equal(nav.body.scrollTop, 320);
  nav.sections.splice(1);
  assert.equal(nav.harness.flush().props.hidden, true);
  nav.harness.unmount();
});
