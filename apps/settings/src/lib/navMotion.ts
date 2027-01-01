import type { Page } from './types';

/** How one part of an icon moves. Distances are in shares of that part. */
export interface Motion {
  frames: Keyframe[];
  delay?: number;
}

const there = (away: string): Keyframe[] => [{ transform: 'none' }, { transform: away, offset: 0.4 }, { transform: 'none' }];
const grow = (from: string): Keyframe[] => [{ transform: from }, { transform: 'none' }];

/** For the parts of each icon, in the order of its file. */
export const MOTIONS: Record<Page, (Motion | null)[]> = {
  // The knobs of the sliders go back and forth.
  general: [{ frames: there('translateX(-20%)') }, null, { frames: there('translateX(28%)'), delay: 50 }, null, { frames: there('translateX(-24%)'), delay: 100 }, null],
  // The pointer clicks on the globe.
  browsers: [{ frames: there('translate(32%, 32%)') }, { frames: [{ transform: 'none' }, { transform: 'none', offset: 0.5 }, { transform: 'scale(0.92)', offset: 0.7 }, { transform: 'none' }] }],
  // The arrow leaves, and the next one arrives.
  apps: [
    null,
    {
      frames: [
        { transform: 'none', opacity: 1 },
        { transform: 'translate(60%, -60%)', opacity: 0, offset: 0.4 },
        { transform: 'translate(-60%, 60%)', opacity: 0, offset: 0.41 },
        { transform: 'none', opacity: 1 },
      ],
    },
  ],
  // The choices come up one after the other.
  popup: [{ frames: grow('translateY(20%) scale(0.8)') }, { frames: grow('translateY(30%) scale(0.7)'), delay: 70 }],
  // The cross and the tick are drawn after their lines.
  rules: [{ frames: grow('scale(0)'), delay: 160 }, { frames: grow('scale(0)'), delay: 80 }, { frames: grow('scaleX(0.3)'), delay: 80 }, { frames: grow('scaleX(0.3)') }],
  // Back in time.
  history: [{ frames: grow('rotate(360deg)') }, { frames: grow('rotate(180deg)') }],
  // The i hops.
  about: [null, { frames: there('scaleY(0.7)') }, { frames: there('translateY(-90%)') }],
};
