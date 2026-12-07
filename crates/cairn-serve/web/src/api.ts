// The JSON API of `cairn serve`. Each function matches one route in
// crates/cairn-serve/src. The types match the Rust types that the server
// serializes.

/** The answer of `/api/status`. */
export interface Status {
  /** The version of Cairn. */
  version: string;
  /** The name of the vault folder. */
  vault: string;
}

const STATUS_PATH = "/api/status";
const LOGIN_PATH = "/login";
const UNAUTHORIZED = 401;

/** Reads a JSON answer. A request without the token opens the login page. */
async function getJson<T>(path: string): Promise<T> {
  const response = await fetch(path, { headers: { Accept: "application/json" } });
  if (response.status === UNAUTHORIZED) {
    window.location.assign(LOGIN_PATH);
    throw new Error("This server needs its token.");
  }
  if (!response.ok) {
    throw new Error(`${path}: ${response.status} ${response.statusText}`);
  }
  return (await response.json()) as T;
}

export function getStatus(): Promise<Status> {
  return getJson<Status>(STATUS_PATH);
}
