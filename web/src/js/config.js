// Where the studio finds the LDraw library and its file lists when the page's address does not say (?ldraw=, ?index=).
// `web/build.sh --ldraw-url URL` writes another copy of this file into web/dist for a deployment that holds the library elsewhere.
export default { ldraw: '/ldraw', lists: '.' };
