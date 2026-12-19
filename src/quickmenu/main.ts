import { mount } from 'svelte';
import './quickmenu.css';
import QuickMenu from './QuickMenu.svelte';

const root = document.getElementById('app')!;
root.dataset.theme = 'dark';
export default mount(QuickMenu, { target: root });
