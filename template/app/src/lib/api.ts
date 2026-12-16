// fetch() for the app's own API. A 401 means the login has expired: reloading
// the page sends the browser through the login again (fetch() itself can't
// follow the login redirect).
export async function api<T>(path: string, init?: RequestInit): Promise<T> {
  const res = await fetch(path, init);
  if (res.status === 401) {
    location.reload();
    return new Promise(() => {});
  }
  if (!res.ok) throw new Error(`${init?.method ?? "GET"} ${path}: HTTP ${res.status}`);
  return res.json() as Promise<T>;
}

// Logging out ends the vibe login; Pocket ID may still remember you, so the
// next visit can log straight back in without a passkey prompt.
export const signOutUrl = "https://auth.vibe.iiad.cc/oauth2/sign_out?rd=https%3A%2F%2Fvibe.iiad.cc%2F";
