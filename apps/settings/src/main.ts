import { mount } from 'svelte';
import './app.css';
import './scrollbars.css';
import { loadTexts } from './lib/i18n';

const target = document.getElementById('app');
if (!target) throw new Error('missing #app');
await loadTexts();
// Many texts are looked up while these files load.
const { default: App } = await import('./App.svelte');
mount(App, { target });
