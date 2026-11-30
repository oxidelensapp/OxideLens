// path-browserify implements only the POSIX side and sets `win32` to null.
// Some upstream dependencies destructure `path.win32` unconditionally, so the
// shim provides a minimal Windows-compatible object instead.

import pathBrowserify from "path-browserify";

const posix = pathBrowserify;

const win32 = {
  ...pathBrowserify,
  sep: "\\",
  delimiter: ";",
  isAbsolute(value: string) {
    return /^[A-Za-z]:[\\/]/.test(value) || value.startsWith("\\\\");
  },
};

export const from = pathBrowserify.from;
export const toNamespacedPath = pathBrowserify.toNamespacedPath;
export const resolve = pathBrowserify.resolve;
export const normalize = pathBrowserify.normalize;
export const isAbsolute = pathBrowserify.isAbsolute;
export const join = pathBrowserify.join;
export const relative = pathBrowserify.relative;
export const dirname = pathBrowserify.dirname;
export const basename = pathBrowserify.basename;
export const extname = pathBrowserify.extname;
export const format = pathBrowserify.format;
export const parse = pathBrowserify.parse;
export const sep = pathBrowserify.sep;
export const delimiter = pathBrowserify.delimiter;
export { posix, win32 };

export default {
  ...pathBrowserify,
  posix,
  win32,
};
