import { useEffect, useState } from "react";
import { Button } from "@/components/ui/button";

// Placeholder: replace with the real app.
export function App() {
  const [visits, setVisits] = useState<number | null>(null);

  useEffect(() => {
    fetch("/api/visits", { method: "POST" })
      .then((r) => r.json())
      .then((d: { count: number }) => setVisits(d.count));
  }, []);

  return (
    <main className="mx-auto max-w-xl p-8">
      <h1 className="text-3xl font-semibold">It works</h1>
      <p className="mt-2 text-muted-foreground">
        This is the template's placeholder page. Ask your agent to build something here.
      </p>
      <p className="mt-6 text-sm">Visits so far: {visits ?? "…"}</p>
      <Button className="mt-4" onClick={() => location.reload()}>
        Visit again
      </Button>
    </main>
  );
}
