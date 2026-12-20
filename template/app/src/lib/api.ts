// fetch() for the app's own API. A 401 means there's no login (it expired, or
// in a login-optional app nobody signed in): go through the login and come
// back here (fetch() itself can't follow the login redirect).
export async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, init);
  if (res.status === 401) {
    location.href = signInUrl();
    return new Promise(() => {});
  }
  if (!res.ok) throw new Error(`${init?.method ?? "GET"} ${path}: HTTP ${res.status}`);
  return res.json() as Promise<T>;
}

// Signing in: only login-optional apps need a link to it (everywhere else the
// router signs people in before the app loads). Comes back to `back`.
export function signInUrl(back = location.href) {
  return `https://auth.vibe.iiad.cc/oauth2/start?rd=${encodeURIComponent(back)}`;
}

// Logging out ends the vibe login; Pocket ID may still remember you, so the
// next visit can log straight back in without a passkey prompt.
export const signOutUrl = "https://auth.vibe.iiad.cc/oauth2/sign_out?rd=https%3A%2F%2Fvibe.iiad.cc%2F";
