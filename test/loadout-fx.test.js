// The particle engine of the hero preview, run without a screen, against what the game was read to do.
import test from 'node:test';
import assert from 'node:assert/strict';
import { Library, Simulation } from '../vendor/dota-loadout/src/fx.js';

const one = (more) => ({
  m_flConstantLifespan: 100,
  m_Emitters: [{ _class: 'C_OP_InstantaneousEmitter', m_nParticlesToEmit: 1 }],
  ...more,
});
const start = (systems) => new Simulation(systems.top, new Library({ systems, textures: {}, snapshots: {}, url: (f) => f }));

test('a pull weakens by whole quarters of a power, so a small one does not weaken', () => {
  const pull = { _class: 'C_OP_AttractToControlPoint', m_fForceAmount: 1720, m_fFalloffPower: 0.175 };
  const falls = { _class: 'C_OP_BasicMovement', m_Gravity: [0, 0, -1200] };
  const sim = start({ top: one({ m_ForceGenerators: [pull], m_Operators: [falls] }) });
  sim.update(0.02);
  sim.particles[0].pos.z -= 200;
  sim.particles[0].prev.z -= 200;
  const from = sim.particles[0].pos.z;
  for (let i = 0; i < 10; i++) sim.update(0.02);
  assert.ok(sim.particles[0].pos.z > from + 1, `${from} to ${sim.particles[0].pos.z}`);
});

test('a child that stops leaves its parent going', () => {
  const stop = { _class: 'C_OP_StopAfterCPDuration', m_flDuration: 0.1 };
  const sim = start({ top: one({ m_Children: [{ m_ChildRef: 'child' }] }), child: one({ m_PreEmissionOperators: [stop] }) });
  for (let i = 0; i < 5; i++) sim.update(0.1);
  assert.equal(sim.stopped, false);
  assert.equal(sim.children[0].stopped, true);
});
