import about from '../../../../assets/logo-about.svg?raw';
import source from '../../../../assets/logo.svg?raw';

/** Of the letters and of the green parts, in our own file. */
const INK = '#15181d';
const GREEN = '#18794e';

/** In the colours of the theme. */
export const aboutLogo = about.replaceAll(INK, 'currentColor').replaceAll(GREEN, 'var(--brand)');
/** For small sizes: only the mark, which comes first, is green. */
export const smallLogo = source.replaceAll(INK, 'currentColor').replace(GREEN, 'var(--brand)').replaceAll(GREEN, 'currentColor');
