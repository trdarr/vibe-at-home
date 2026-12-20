import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";
import { api, signInUrl, signOutUrl } from "@/lib/api";

type User = { id: string; username: string; email: string; groups: string[] };

// Placeholder: replace with the real app.
export function App() {
  const [user, setUser] = useState<User | null>(null);
  const [visits, setVisits] = useState<{ you: number; everyone: number } | null>(null);

  useEffect(() => {
    api<User>("/api/me").then(setUser);
    api<{ you: number; everyone: number }>("/api/visits", { method: "POST" }).then(setVisits);
  }, []);

  return (
    <main className="mx-auto max-w-xl p-8">
      <h1 className="text-3xl font-semibold">Hi{user ? `, ${user.username}` : ""}!</h1>
      <p className="mt-2 text-muted-foreground">
        This is the template's placeholder page. Ask your agent to build something here.
      </p>
      <p className="mt-6 text-sm">
        Your visits: {visits?.you ?? "…"} · everyone's: {visits?.everyone ?? "…"}
      </p>
      <div className="mt-4 flex gap-2">
        <Button onClick={() => location.reload()}>Visit again</Button>
        <Button variant="outline" asChild>
          {user ? <a href={signOutUrl}>Log out</a> : <a href={signInUrl()}>Sign in</a>}
        </Button>
      </div>
    </main>
  );
}
