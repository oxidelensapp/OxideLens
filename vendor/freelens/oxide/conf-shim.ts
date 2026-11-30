// Browser replacement for `conf`.
//
// Freelens persistent stores are backed by `conf`, which reads its JSON file
// synchronously. A webview has no synchronous filesystem access, and cluster
// frames need the cluster store before their dependency graph is built. The
// shell therefore caches every `store-sync-renderer:<path>` payload in
// `localStorage`, and this shim exposes that cache through the small part of
// the `conf` API the renderer uses. Writes still flow to Rust through the
// store's regular sync channel, which persists them to the real file.

interface ConfOptions<T extends Record<string, unknown>> {
  configName?: string;
  cwd?: string;
  defaults?: T;
  migrations?: Record<string, unknown>;
  projectName?: string;
}

const STORAGE_PREFIX = "oxide-conf:";

function storageKey(path: string): string {
  return `${STORAGE_PREFIX}${path}`;
}

export default class Config<T extends Record<string, unknown>> {
  readonly path: string;
  private value: T;

  constructor(options: ConfOptions<T> = {}) {
    const cwd = (options.cwd ?? "/").replace(/\/+$/, "");
    const name = options.configName ?? "config";

    this.path = `${cwd}/${name}.json`;

    let cached: T | undefined;

    try {
      const raw = localStorage.getItem(storageKey(this.path));

      if (raw) {
        cached = JSON.parse(raw) as T;
      }
    } catch {
      cached = undefined;
    }

    this.value = cached ?? options.defaults ?? ({} as T);
  }

  get store(): T {
    return this.value;
  }

  set store(next: T) {
    this.value = next;
    this.persist();
  }

  get size(): number {
    return Object.keys(this.value).length;
  }

  get<Key extends keyof T>(key: Key): T[Key] {
    return this.value[key];
  }

  set<Key extends keyof T>(key: Key, value: T[Key]): void {
    this.value[key] = value;
    this.persist();
  }

  has(key: keyof T): boolean {
    return Object.hasOwn(this.value, key);
  }

  delete(key: keyof T): void {
    delete this.value[key];
    this.persist();
  }

  clear(): void {
    this.value = {} as T;
    this.persist();
  }

  private persist(): void {
    try {
      localStorage.setItem(storageKey(this.path), JSON.stringify(this.value));
    } catch {
      // Storage can be disabled; the Rust bridge still owns the durable copy.
    }
  }
}
