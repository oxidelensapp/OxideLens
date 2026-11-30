// os-browserify omits `userInfo`, which the renderer reads at startup.

import os from "os-browserify/browser";

export const EOL = "\n";
export const arch = () => "arm64";
export const cpus = () => [];
export const endianness = () => "LE";
export const freemem = () => 0;
export const homedir = () => "/";
export const hostname = () => "localhost";
export const loadavg = () => [0, 0, 0];
export const networkInterfaces = () => ({});
export const platform = () => "darwin";
export const release = () => "";
export const tmpdir = () => "/tmp";
export const totalmem = () => 0;
export const type = () => "Darwin";
export const uptime = () => 0;
export const userInfo = () => ({
  username: "oxide",
  uid: 0,
  gid: 0,
  shell: "/bin/zsh",
  homedir: "/",
});

export default {
  ...os,
  EOL,
  arch,
  cpus,
  endianness,
  freemem,
  homedir,
  hostname,
  loadavg,
  networkInterfaces,
  platform,
  release,
  tmpdir,
  totalmem,
  type,
  uptime,
  userInfo,
};
