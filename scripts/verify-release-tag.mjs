#!/usr/bin/env node
// Validates that a release tag is strict SemVer and matches the versions
// declared by the workspace and the renderer.
//
// Usage: GITHUB_REF_NAME=v1.2.3 node scripts/verify-release-tag.mjs
//        node scripts/verify-release-tag.mjs v1.2.3

import { readFileSync } from "node:fs";

const tag = process.env.GITHUB_REF_NAME ?? process.argv[2];
const STRICT_SEMVER = /^v(0|[1-9]\d*)\.(0|[1-9]\d*)\.(0|[1-9]\d*)$/;

function fail(message) {
  console.error(`release validation failed: ${message}`);
  process.exit(1);
}

if (!tag) {
  fail("no tag provided; set GITHUB_REF_NAME or pass the tag as an argument");
}

if (!STRICT_SEMVER.test(tag)) {
  fail(`tag "${tag}" is not strict SemVer (expected vMAJOR.MINOR.PATCH)`);
}

const expected = tag.slice(1);

const cargoToml = readFileSync(new URL("../Cargo.toml", import.meta.url), "utf8");
const workspacePackage = cargoToml.match(
  /\[workspace\.package\]([\s\S]*?)(?=\n\[|$)/,
);
const cargoVersion = workspacePackage?.[1].match(
  /^version\s*=\s*"([^"]+)"/m,
)?.[1];

if (cargoVersion !== expected) {
  fail(
    `tag ${tag} does not match workspace version "${cargoVersion ?? "missing"}" in Cargo.toml`,
  );
}

const packageJson = JSON.parse(
  readFileSync(
    new URL("../apps/desktop/ui/package.json", import.meta.url),
    "utf8",
  ),
);

if (packageJson.version !== expected) {
  fail(
    `tag ${tag} does not match renderer version "${packageJson.version}" in apps/desktop/ui/package.json`,
  );
}

console.log(`release tag ${tag} matches the workspace and renderer versions`);
