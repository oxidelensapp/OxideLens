// Process execution belongs to the Rust core; the renderer only asks for it
// through the compatibility bridge.

function unavailable(name: string) {
  return () => {
    throw new Error(`child_process.${name} is not bridged to the OxideLens shell yet`);
  };
}

export const exec = unavailable("exec");
export const execFile = unavailable("execFile");
export const fork = unavailable("fork");
export const spawn = unavailable("spawn");
export const spawnSync = unavailable("spawnSync");

export default { exec, execFile, fork, spawn, spawnSync };
