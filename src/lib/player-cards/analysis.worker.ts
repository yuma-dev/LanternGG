import { analyze } from './analysis';
import type { LocalMatch, Player } from './types';
self.onmessage = (event: MessageEvent<{generation: number; revision: number; roster: Player[]; matches: LocalMatch[]}>) => {
  const {generation, revision, roster, matches} = event.data;
  self.postMessage({generation, revision, analysis: analyze(roster, matches)});
};
