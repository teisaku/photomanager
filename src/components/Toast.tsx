export interface ToastItem {
  id: number;
  kind: "success" | "info" | "warn" | "error";
  text: string;
}

export function Toast({ items }: { items: ToastItem[] }) {
  return (
    <div className="toast-container">
      {items.map((t) => (
        <div key={t.id} className={`toast toast-${t.kind}`}>
          {t.text}
        </div>
      ))}
    </div>
  );
}
