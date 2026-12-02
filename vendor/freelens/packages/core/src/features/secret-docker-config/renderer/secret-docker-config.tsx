/**
 * Copyright (c) Freelens Authors. All rights reserved.
 * Licensed under MIT License. See LICENSE in root directory for more information.
 */

import "./secret-docker-config.scss";

import { Icon } from "@freelensapp/icon";
import React, { useState } from "react";
import { DrawerItem, DrawerTitle } from "../../../renderer/components/drawer";
import { parseDockerConfig } from "./parse-docker-config";

/** Fixed number of dots, so that the mask does not disclose the length. */
const maskedValue = "••••••••";

export interface SecretDockerConfigProps {
  /**
   * The data of a secret: its values base64 encoded, as in `Secret.data`.
   */
  data: Partial<Record<string, string>>;
}

interface SecretValueProps {
  id: string;
  value: string;
  revealed: boolean;
  onToggle: () => void;
}

function SecretValue({ id, value, revealed, onToggle }: SecretValueProps) {
  return (
    <span className="secret-value">
      {revealed ? value : maskedValue}
      <Icon
        material={revealed ? "visibility" : "visibility_off"}
        tooltip={revealed ? "Hide" : "Show"}
        onClick={onToggle}
        data-testid={`${id}-docker-config-reveal`}
      />
    </span>
  );
}

/**
 * The registries of a Docker config secret, with the password and the identity
 * token masked until they are shown. Renders nothing when the secret's data
 * holds no Docker config.
 */
export function SecretDockerConfig({ data }: SecretDockerConfigProps) {
  const registries = parseDockerConfig(data);
  const [revealed, setRevealed] = useState<Set<string>>(() => new Set());

  if (registries.length === 0) {
    return null;
  }

  const toggle = (key: string) => {
    setRevealed((current) => {
      const next = new Set(current);

      if (next.has(key)) {
        next.delete(key);
      } else {
        next.add(key);
      }

      return next;
    });
  };

  return (
    <div className="SecretDockerConfig">
      <DrawerTitle>Docker config</DrawerTitle>
      {registries.map((entry) => (
        <div className="registry" key={entry.registry} data-testid={`${entry.registry}-docker-config`}>
          <div className="registry-title">{entry.registry}</div>
          <DrawerItem name="Username" hidden={!entry.username}>
            {entry.username}
          </DrawerItem>
          <DrawerItem name="Password" hidden={!entry.password}>
            {entry.password && (
              <SecretValue
                id={`${entry.registry}-password`}
                value={entry.password}
                revealed={revealed.has(`${entry.registry}\0password`)}
                onToggle={() => toggle(`${entry.registry}\0password`)}
              />
            )}
          </DrawerItem>
          <DrawerItem name="Email" hidden={!entry.email}>
            {entry.email}
          </DrawerItem>
          <DrawerItem name="Identity token" hidden={!entry.identityToken}>
            {entry.identityToken && (
              <SecretValue
                id={`${entry.registry}-identity-token`}
                value={entry.identityToken}
                revealed={revealed.has(`${entry.registry}\0identityToken`)}
                onToggle={() => toggle(`${entry.registry}\0identityToken`)}
              />
            )}
          </DrawerItem>
        </div>
      ))}
    </div>
  );
}
