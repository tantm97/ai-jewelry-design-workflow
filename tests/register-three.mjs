// Lets the node tests import the vendored three.js through the bare specifier "three",
// the way the browser does through the import map in renderer/render.html.
import { register } from 'node:module';

register('./resolve-three.mjs', import.meta.url);
