// The renderer was written with Node integration: stores, themes, and
// extension loaders touch the filesystem during startup. Tauri IPC is
// asynchronous, so this boot slice answers reads with empty values, completes
// callback-style operations, and discards writes. The Rust core owns real
// filesystem work; replace these stubs one call site at a time.

type Callback<T = unknown> = (error: Error | null, value?: T) => void;

function lastCallback(args: unknown[]): Callback | undefined {
  return args.findLast((argument) => typeof argument === "function") as Callback | undefined;
}

function succeed<T>(args: unknown[], value?: T) {
  const callback = lastCallback(args);

  if (callback) {
    queueMicrotask(() => callback(null, value));
  }
}

function fakeStat() {
  return {
    atimeMs: 0,
    birthtimeMs: 0,
    blksize: 0,
    blocks: 0,
    ctimeMs: 0,
    dev: 0,
    gid: 0,
    ino: 0,
    mode: 0,
    mtimeMs: 0,
    nlink: 0,
    rdev: 0,
    size: 0,
    uid: 0,
    isBlockDevice: () => false,
    isCharacterDevice: () => false,
    isDirectory: () => false,
    isFIFO: () => false,
    isFile: () => false,
    isSocket: () => false,
    isSymbolicLink: () => false,
  };
}

function fakeWatcher() {
  return {
    close() {},
    on() {
      return this;
    },
    once() {
      return this;
    },
    add() {
      return this;
    },
    unwatch() {
      return this;
    },
  };
}

const emptyFile = "{}";

// Synchronous subset.

export function readFileSync() {
  return emptyFile;
}
export function existsSync() {
  return false;
}
export function readdirSync() {
  return [];
}
export function statSync() {
  return fakeStat();
}
export function lstatSync() {
  return fakeStat();
}
export function fstatSync() {
  return fakeStat();
}
export function realpathSync(path: string) {
  return path;
}
export function readlinkSync(path: string) {
  return path;
}
export function mkdirSync() {}
export function mkdtempSync(prefix: string) {
  return `${prefix}000000`;
}
export function writeFileSync() {}
export function appendFileSync() {}
export function chmodSync() {}
export function copyFileSync() {}
export function cpSync() {}
export function renameSync() {}
export function rmSync() {}
export function rmdirSync() {}
export function unlinkSync() {}
export function utimesSync() {}
export function watch() {
  return fakeWatcher();
}
export function watchFile() {}
export function unwatchFile() {}

// Callback subset used by fs-extra and other Node-style callers.

export function readFile(...args: unknown[]) {
  succeed(args, emptyFile);
}
export function writeFile(...args: unknown[]) {
  succeed(args);
}
export function appendFile(...args: unknown[]) {
  succeed(args);
}
export function readdir(...args: unknown[]) {
  succeed(args, []);
}
export function stat(...args: unknown[]) {
  succeed(args, fakeStat());
}
export function lstat(...args: unknown[]) {
  succeed(args, fakeStat());
}
export function fstat(...args: unknown[]) {
  succeed(args, fakeStat());
}
export function access(...args: unknown[]) {
  succeed(args);
}
export function mkdir(...args: unknown[]) {
  succeed(args);
}
export function mkdtemp(...args: unknown[]) {
  succeed(args, "/tmp/oxide");
}
export function open(...args: unknown[]) {
  succeed(args, 0);
}
export function close(...args: unknown[]) {
  succeed(args);
}
export function realpath(...args: unknown[]) {
  succeed(args, args[0]);
}
export function readlink(...args: unknown[]) {
  succeed(args, args[0]);
}
export function unlink(...args: unknown[]) {
  succeed(args);
}
export function rm(...args: unknown[]) {
  succeed(args);
}
export function rmdir(...args: unknown[]) {
  succeed(args);
}
export function rename(...args: unknown[]) {
  succeed(args);
}
export function copyFile(...args: unknown[]) {
  succeed(args);
}
export function chmod(...args: unknown[]) {
  succeed(args);
}
export function chown(...args: unknown[]) {
  succeed(args);
}
export function utimes(...args: unknown[]) {
  succeed(args);
}
export function truncate(...args: unknown[]) {
  succeed(args);
}
export function symlink(...args: unknown[]) {
  succeed(args);
}
export function link(...args: unknown[]) {
  succeed(args);
}
export function read(...args: unknown[]) {
  succeed(args, 0);
}
export function write(...args: unknown[]) {
  succeed(args, 0);
}
export function readv(...args: unknown[]) {
  succeed(args, 0);
}
export function writev(...args: unknown[]) {
  succeed(args, 0);
}
export function fchmod(...args: unknown[]) {
  succeed(args);
}
export function fchown(...args: unknown[]) {
  succeed(args);
}
export function fsync(...args: unknown[]) {
  succeed(args);
}
export function ftruncate(...args: unknown[]) {
  succeed(args);
}
export function futimes(...args: unknown[]) {
  succeed(args);
}
export function lchmod(...args: unknown[]) {
  succeed(args);
}
export function lchown(...args: unknown[]) {
  succeed(args);
}
export function lutimes(...args: unknown[]) {
  succeed(args);
}
export function statfs(...args: unknown[]) {
  succeed(args, {});
}
export function glob(...args: unknown[]) {
  succeed(args, []);
}
export function opendir(...args: unknown[]) {
  succeed(args, {});
}
export function exists(path: string, callback: (exists: boolean) => void) {
  queueMicrotask(() => callback(false));
}

export const accessSync = () => {};
export const closeSync = () => {};
export const openSync = () => 0;
export const readSync = () => 0;
export const writeSync = () => 0;
export const fsyncSync = () => {};
export const ftruncateSync = () => {};
export const fchmodSync = () => {};
export const fchownSync = () => {};
export const chownSync = () => {};
export const linkSync = () => {};
export const symlinkSync = () => {};
export const truncateSync = () => {};
export const opendirSync = () => ({});
export const statfsSync = () => ({});
export const globSync = () => [];

export function createReadStream() {
  throw new Error("fs.createReadStream is not bridged to the OxideLens shell yet");
}
export function createWriteStream() {
  throw new Error("fs.createWriteStream is not bridged to the OxideLens shell yet");
}

export const constants = {};

export const promises = {
  access: async () => {},
  chmod: async () => {},
  copyFile: async () => {},
  lstat: async () => fakeStat(),
  mkdir: async () => {},
  mkdtemp: async (prefix: string) => `${prefix}000000`,
  open: async () => ({}),
  readFile: async () => emptyFile,
  readdir: async () => [],
  readlink: async (path: string) => path,
  realpath: async (path: string) => path,
  rename: async () => {},
  rm: async () => {},
  rmdir: async () => {},
  stat: async () => fakeStat(),
  unlink: async () => {},
  writeFile: async () => {},
};

// `realpath.native` is accessed by graceful-fs and by Node-style callers.
Object.assign(realpath, { native: realpath });
Object.assign(realpathSync, { native: realpathSync });

const fs = {
  access,
  appendFile,
  chmod,
  chown,
  close,
  copyFile,
  exists,
  fchmod,
  fchown,
  fstat,
  fsync,
  ftruncate,
  futimes,
  glob,
  lchmod,
  lchown,
  link,
  lstat,
  lutimes,
  mkdir,
  mkdtemp,
  open,
  opendir,
  read,
  readFile,
  readdir,
  readlink,
  readv,
  realpath,
  rename,
  rm,
  rmdir,
  stat,
  statfs,
  symlink,
  truncate,
  unlink,
  utimes,
  watch,
  watchFile,
  unwatchFile,
  write,
  writeFile,
  writev,
  accessSync,
  appendFileSync,
  chownSync,
  fchmodSync,
  fchownSync,
  fsyncSync,
  globSync,
  linkSync,
  opendirSync,
  readSync,
  statfsSync,
  symlinkSync,
  truncateSync,
  writeSync,
  chmodSync,
  closeSync,
  copyFileSync,
  cpSync,
  existsSync,
  fstatSync,
  lstatSync,
  mkdirSync,
  mkdtempSync,
  openSync,
  readFileSync,
  readdirSync,
  readlinkSync,
  realpathSync,
  renameSync,
  rmSync,
  rmdirSync,
  statSync,
  unlinkSync,
  writeFileSync,
  createReadStream,
  createWriteStream,
  constants,
  promises,
};

export default fs;
