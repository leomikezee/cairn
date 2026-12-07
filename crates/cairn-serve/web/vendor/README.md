# Vendored packages

The markdown editor of the web app (`web/src/editor.ts`) uses
[CodeMirror 6](https://codemirror.net/). This folder keeps its packages in
the layout of npm, so the build bundles them with esbuild and never runs npm.
`build.rs` makes `editor.js` from them, a bundle of its own that the app
loads only when a person edits a note.

`node_modules/` holds only what the browser bundle needs from each package:
the ES modules, their types for `tsc`, `package.json`, and the license.

To fetch them again, or to move to newer releases:

```sh
scripts/vendor-codemirror.sh --latest   # prints the latest versions
# paste them into PACKAGES in the script and into the table below, then
scripts/vendor-codemirror.sh
```

The script checks the SHA-256 of each file against the hash that jsDelivr
lists for the npm package.

All the packages are under the MIT license. Each package has its `LICENSE`
file.

| Package | Version |
|---|---|
| @codemirror/autocomplete | 6.20.4 |
| @codemirror/commands | 6.11.2 |
| @codemirror/lang-css | 6.3.1 |
| @codemirror/lang-html | 6.4.12 |
| @codemirror/lang-javascript | 6.2.5 |
| @codemirror/lang-markdown | 6.5.3 |
| @codemirror/language | 6.13.1 |
| @codemirror/lint | 6.9.8 |
| @codemirror/search | 6.7.3 |
| @codemirror/state | 6.7.6 |
| @codemirror/streamparser | 6.0.0 |
| @codemirror/view | 6.44.2 |
| @lezer/common | 1.5.7 |
| @lezer/css | 1.3.9 |
| @lezer/highlight | 1.2.5 |
| @lezer/html | 1.3.13 |
| @lezer/javascript | 1.5.7 |
| @lezer/lr | 1.4.13 |
| @lezer/markdown | 1.8.3 |
| @marijn/find-cluster-break | 1.0.4 |
| crelt | 1.0.7 |
| style-mod | 4.1.5 |
| w3c-keyname | 2.2.8 |

`@codemirror/lang-markdown` imports the HTML, CSS, and JavaScript packages
for HTML inside markdown, so they are here too.
