import { test, expect } from 'bun:test';
import { resumePrompt, type Prompt } from './resume';

const state: Prompt = {
  dismissed: false,
  explicitTime: false,
  explicitPart: false,
  automatic: false,
  show: false,
  signed: true,
  sync: true,
  now: '1700000060000',
  watched: '1700000000',
  local: { index: 1, duration: '90000', ms: '14000' },
  cloud: { index: 2, duration: '80000', ms: '16000', finished: false },
};
test('manual resume respects explicit zero, dismissal and exact freshness boundary', () => {
  expect(resumePrompt(state)).toEqual([2, '16000']);
  expect(resumePrompt({ ...state, now: '1700000059999' })).toEqual([1, '14000']);
  for (const flag of ['dismissed', 'explicitTime', 'explicitPart', 'automatic']) {
    expect(resumePrompt({ ...state, [flag]: true })).toBeNull();
  }
  expect(resumePrompt({ ...state, automatic: true, show: true })).toEqual([2, '16000']);
});
test('finished or different episodes never override local progress', () => {
  const episode = { same: false, ms: '50000', duration: '90000', finished: false };
  expect(resumePrompt({ ...state, episode })).toEqual([1, '14000']);
  expect(resumePrompt({ ...state, episode: { ...episode, same: true, finished: true } })).toEqual([
    1,
    '14000',
  ]);
  expect(resumePrompt({ ...state, episode: { ...episode, same: true } })).toEqual([0, '50000']);
  expect(resumePrompt({ ...state, sync: false })).toEqual([1, '14000']);
});
