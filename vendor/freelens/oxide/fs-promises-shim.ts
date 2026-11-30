function unavailable(name: string) {
  return async () => {
    throw new Error(`fs/promises.${name} is not bridged to the OxideLens shell yet`);
  };
}

export const access = unavailable("access");
export const chmod = unavailable("chmod");
export const copyFile = unavailable("copyFile");
export const lstat = unavailable("lstat");
export const mkdir = unavailable("mkdir");
export const mkdtemp = unavailable("mkdtemp");
export const open = unavailable("open");
export const readFile = unavailable("readFile");
export const readdir = unavailable("readdir");
export const readlink = unavailable("readlink");
export const realpath = unavailable("realpath");
export const rename = unavailable("rename");
export const rm = unavailable("rm");
export const rmdir = unavailable("rmdir");
export const stat = unavailable("stat");
export const unlink = unavailable("unlink");
export const writeFile = unavailable("writeFile");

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
