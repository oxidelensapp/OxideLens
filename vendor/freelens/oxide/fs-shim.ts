// Filesystem calls in the renderer must become Rust commands. Until those
// commands exist, fail loudly instead of pretending a write succeeded.

function unavailable(name: string) {
  return () => {
    throw new Error(`fs.${name} is not bridged to the OxideLens shell yet`);
  };
}

export const access = unavailable("access");
export const appendFile = unavailable("appendFile");
export const chmod = unavailable("chmod");
export const chown = unavailable("chown");
export const close = unavailable("close");
export const copyFile = unavailable("copyFile");
export const cp = unavailable("cp");
export const exists = unavailable("exists");
export const fchmod = unavailable("fchmod");
export const fchown = unavailable("fchown");
export const fstat = unavailable("fstat");
export const fsync = unavailable("fsync");
export const ftruncate = unavailable("ftruncate");
export const futimes = unavailable("futimes");
export const glob = unavailable("glob");
export const lchmod = unavailable("lchmod");
export const lchown = unavailable("lchown");
export const link = unavailable("link");
export const lstat = unavailable("lstat");
export const lutimes = unavailable("lutimes");
export const mkdir = unavailable("mkdir");
export const mkdtemp = unavailable("mkdtemp");
export const open = unavailable("open");
export const opendir = unavailable("opendir");
export const read = unavailable("read");
export const readFile = unavailable("readFile");
export const readdir = unavailable("readdir");
export const readlink = unavailable("readlink");
export const readv = unavailable("readv");
export const realpath = unavailable("realpath");
export const rename = unavailable("rename");
export const rm = unavailable("rm");
export const rmdir = unavailable("rmdir");
export const stat = unavailable("stat");
export const statfs = unavailable("statfs");
export const symlink = unavailable("symlink");
export const truncate = unavailable("truncate");
export const unlink = unavailable("unlink");
export const utimes = unavailable("utimes");
export const watch = unavailable("watch");
export const watchFile = unavailable("watchFile");
export const unwatchFile = unavailable("unwatchFile");
export const write = unavailable("write");
export const writeFile = unavailable("writeFile");
export const writev = unavailable("writev");

export const accessSync = unavailable("accessSync");
export const appendFileSync = unavailable("appendFileSync");
export const chmodSync = unavailable("chmodSync");
export const closeSync = unavailable("closeSync");
export const copyFileSync = unavailable("copyFileSync");
export const cpSync = unavailable("cpSync");
export const existsSync = unavailable("existsSync");
export const fstatSync = unavailable("fstatSync");
export const lstatSync = unavailable("lstatSync");
export const mkdirSync = unavailable("mkdirSync");
export const mkdtempSync = unavailable("mkdtempSync");
export const openSync = unavailable("openSync");
export const readFileSync = unavailable("readFileSync");
export const readdirSync = unavailable("readdirSync");
export const readlinkSync = unavailable("readlinkSync");
export const realpathSync = unavailable("realpathSync");
export const renameSync = unavailable("renameSync");
export const rmSync = unavailable("rmSync");
export const rmdirSync = unavailable("rmdirSync");
export const statSync = unavailable("statSync");
export const unlinkSync = unavailable("unlinkSync");
export const writeFileSync = unavailable("writeFileSync");

export const createReadStream = unavailable("createReadStream");
export const createWriteStream = unavailable("createWriteStream");
export const constants = {};

export const promises = {
  access: unavailable("promises.access"),
  chmod: unavailable("promises.chmod"),
  copyFile: unavailable("promises.copyFile"),
  lstat: unavailable("promises.lstat"),
  mkdir: unavailable("promises.mkdir"),
  mkdtemp: unavailable("promises.mkdtemp"),
  open: unavailable("promises.open"),
  readFile: unavailable("promises.readFile"),
  readdir: unavailable("promises.readdir"),
  readlink: unavailable("promises.readlink"),
  realpath: unavailable("promises.realpath"),
  rename: unavailable("promises.rename"),
  rm: unavailable("promises.rm"),
  rmdir: unavailable("promises.rmdir"),
  stat: unavailable("promises.stat"),
  unlink: unavailable("promises.unlink"),
  writeFile: unavailable("promises.writeFile"),
};

const fs = {
  access,
  appendFile,
  chmod,
  chown,
  close,
  copyFile,
  cp,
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
