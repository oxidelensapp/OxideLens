// See fs-shim.ts: reads return empty values and writes are discarded until the
// Rust filesystem commands replace them.

function fakeStat() {
  return {
    size: 0,
    isDirectory: () => false,
    isFile: () => false,
    isSymbolicLink: () => false,
  };
}

export const access = async () => {};
export const chmod = async () => {};
export const copyFile = async () => {};
export const lstat = async () => fakeStat();
export const mkdir = async () => {};
export const mkdtemp = async (prefix: string) => `${prefix}000000`;
export const open = async () => ({});
export const readFile = async () => "{}";
export const readdir = async () => [];
export const readlink = async (path: string) => path;
export const realpath = async (path: string) => path;
export const rename = async () => {};
export const rm = async () => {};
export const rmdir = async () => {};
export const stat = async () => fakeStat();
export const unlink = async () => {};
export const writeFile = async () => {};

export default {
  access,
  chmod,
  copyFile,
  lstat,
  mkdir,
  mkdtemp,
  open,
  readFile,
  readdir,
  readlink,
  realpath,
  rename,
  rm,
  rmdir,
  stat,
  unlink,
  writeFile,
};
