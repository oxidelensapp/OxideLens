/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import { base64 } from "@freelensapp/utilities";

/**
 * One registry entry of a Docker config secret.
 */
export interface DockerRegistryAuth {
  /** Registry host the credentials belong to. */
  registry: string;
  /** User the credentials authenticate as, when the entry names one. */
  username?: string;
  /** Password of the user, when the entry carries one. */
  password?: string;
  /** Email of the user, when the entry names one. */
  email?: string;
  /** Token used instead of a password by some registries. */
  identityToken?: string;
}

function asRecord(value: unknown): Record<string, unknown> | undefined {
  return typeof value === "object" && value !== null && !Array.isArray(value)
    ? (value as Record<string, unknown>)
    : undefined;
}

function asString(value: unknown): string | undefined {
  return typeof value === "string" && value.length > 0 ? value : undefined;
}

/**
 * The credentials of a Docker config secret, one entry per registry.
 *
 * Reads both the `kubernetes.io/dockerconfigjson` document, whose entries live
 * under `auths`, and the older `kubernetes.io/dockercfg` document, which is the
 * entries map itself. An entry that carries an `auth` field only, the way
 * `docker login` writes it, is split into its user and password. Values that
 * are not strings, and the document when it is not JSON, are ignored rather
 * than trusted, because the data may be edited while the drawer is open.
 */
export function parseDockerConfig(data: Partial<Record<string, string>>): DockerRegistryAuth[] {
  const encoded = data[".dockerconfigjson"] ?? data[".dockercfg"];

  if (!encoded) {
    return [];
  }

  let document: unknown;

  try {
    document = JSON.parse(base64.decode(encoded));
  } catch {
    return [];
  }

  const record = asRecord(document);
  const auths = asRecord(record?.auths) ?? record;

  if (!auths) {
    return [];
  }

  return Object.entries(auths).flatMap(([registry, value]) => {
    const entry = asRecord(value);

    if (!entry) {
      return [];
    }

    let username = asString(entry.username);
    let password = asString(entry.password);
    const encodedAuth = asString(entry.auth);

    if (encodedAuth && (!username || !password)) {
      try {
        const decoded = base64.decode(encodedAuth);
        const separator = decoded.indexOf(":");

        if (separator >= 0) {
          username ??= asString(decoded.slice(0, separator));
          password ??= asString(decoded.slice(separator + 1));
        }
      } catch {
        // Keep whatever the entry named itself; the auth field stays unread.
      }
    }

    const email = asString(entry.email);
    const identityToken = asString(entry.identitytoken) ?? asString(entry.identityToken);

    if (!username && !password && !email && !identityToken) {
      return [];
    }

    return [{ registry, username, password, email, identityToken }];
  });
}
