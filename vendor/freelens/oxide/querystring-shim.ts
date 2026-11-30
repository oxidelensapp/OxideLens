// Browser replacement for `node:querystring`.
//
// The shared JSON API client frames Kubernetes list parameters with Node's
// `querystring.stringify`. Bundling for the webview leaves the builtin
// externalised, so its `stringify` is undefined and every list request throws
// before it reaches the network. Node is not needed for this: the API is a
// percent-encoding form serializer, reproduced here with the same rules —
// `encodeURIComponent`, repeated keys for arrays, and `String()` for scalars.

type Primitive = string | number | boolean | bigint;

type QueryValue = Primitive | readonly Primitive[] | null | undefined;

type QueryObject = Record<string, QueryValue>;

/** Serialises a query object the way Node's `querystring.stringify` does. */
export function stringify(
  value: QueryObject,
  separator = "&",
  equals = "=",
): string {
  const pairs: string[] = [];

  for (const [key, entry] of Object.entries(value)) {
    if (entry === undefined) {
      continue;
    }

    const values = Array.isArray(entry) ? entry : [entry];

    for (const item of values) {
      if (item === null || item === undefined) {
        pairs.push(`${encode(key)}${equals}`);
      } else {
        pairs.push(`${encode(key)}${equals}${encode(String(item))}`);
      }
    }
  }

  return pairs.join(separator);
}

/** Parses a query string into an object, repeating keys for repeated values. */
export function parse(
  value: string,
  separator = "&",
  equals = "=",
): Record<string, string | string[]> {
  const result: Record<string, string | string[]> = {};

  for (const pair of value.split(separator)) {
    if (!pair) {
      continue;
    }

    const index = pair.indexOf(equals);
    const key = decode(index === -1 ? pair : pair.slice(0, index));
    const entry = index === -1 ? "" : decode(pair.slice(index + equals.length));
    const existing = result[key];

    if (existing === undefined) {
      result[key] = entry;
    } else if (Array.isArray(existing)) {
      existing.push(entry);
    } else {
      result[key] = [existing, entry];
    }
  }

  return result;
}

function encode(value: string): string {
  return encodeURIComponent(value);
}

function decode(value: string): string {
  try {
    return decodeURIComponent(value.replace(/\+/g, " "));
  } catch {
    return value;
  }
}
