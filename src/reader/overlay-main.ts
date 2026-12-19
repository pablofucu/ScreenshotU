// Entrada del overlay nativo de lectura japonesa (1 monitor / tele con mando).
import { mount } from 'svelte';
import '../assets/fonts.css';
import '../tokens.css';
import './reader.css';
import './overlay.css';
import Overlay from './Overlay.svelte';

export default mount(Overlay, { target: document.getElementById('app')! });
