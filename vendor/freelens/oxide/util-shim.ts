// The browser build of Node's `util` omits `isDeepStrictEqual`, which the
// renderer's theme and storage stores use for change detection. The other
// helpers are re-exported explicitly because a CommonJS module cannot be
// star-exported reliably by the bundler.

import util from "util";

export const callbackify = util.callbackify;
export const debug = util.debug;
export const debuglog = util.debuglog;
export const deprecate = util.deprecate;
export const format = util.format;
export const formatWithOptions = util.formatWithOptions;
export const inherits = util.inherits;
export const inspect = util.inspect;
export const parseArgs = util.parseArgs;
export const promisify = util.promisify;
export const stripVTControlCharacters = util.stripVTControlCharacters;
export const types = util.types;

export function isDeepStrictEqual(left: unknown, right: unknown): boolean {
  if (Object.is(left, right)) {
    return true;
  }

  if (typeof left !== typeof right || left === null || right === null) {
    return false;
  }

  if (typeof left !== "object" || typeof right !== "object") {
    return false;
  }

  return JSON.stringify(left) === JSON.stringify(right);
}

export default {
  ...util,
  isDeepStrictEqual,
};
