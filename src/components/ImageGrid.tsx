import { useEffect, useState } from "react";
import { api, ImageRecord } from "../api";

interface Props {
  patientId?: string;
  sessionUuid?: string;
  title: string;
}

function Thumbnail({ record }: { record: ImageRecord }) {
  const [src, setSrc] = useState<string | null>(null);
  const [failed, setFailed] = useState(false);

  useEffect(() => {
    let cancelled = false;
    const ext = record.stored_path.split(".").pop()?.toLowerCase() ?? "";
    if (["jpg", "jpeg"].includes(ext)) {
      api
        .readImageBase64(record.stored_path)
        .then((data) => {
          if (!cancelled) setSrc(data);
        })
        .catch(() => {
          if (!cancelled) setFailed(true);
        });
    } else {
      setFailed(true); // NEF/HEIF/TIFF: show placeholder in Phase 1
    }
    return () => {
      cancelled = true;
    };
  }, [record.stored_path]);

  return (
    <figure className="thumb">
      {src && !failed ? (
        <img src={src} alt={record.original_filename} loading="lazy" />
      ) : (
        <div className="thumb-placeholder">
          {record.stored_path.split(".").pop()?.toUpperCase() ?? "IMG"}
        </div>
      )}
      <figcaption>
        <span className="thumb-name">{record.stored_path.split(/[\\/]/).pop()}</span>
        <span className="thumb-time muted">{record.registered_at}</span>
      </figcaption>
    </figure>
  );
}

export function ImageGrid({ patientId, sessionUuid, title }: Props) {
  const [images, setImages] = useState<ImageRecord[]>([]);

  useEffect(() => {
    if (!patientId && !sessionUuid) {
      setImages([]);
      return;
    }
    api
      .listImages(patientId, sessionUuid)
      .then(setImages)
      .catch(console.error);
  }, [patientId, sessionUuid]);

  return (
    <section className="image-grid-panel">
      <h2>{title}</h2>
      {images.length === 0 ? (
        <p className="muted empty">
          {patientId || sessionUuid
            ? "まだ画像がありません。カメラから転送すると自動的に表示されます。"
            : "患者を選択して撮影セッションを開始してください。"}
        </p>
      ) : (
        <div className="image-grid">
          {images.map((img) => (
            <Thumbnail key={img.id} record={img} />
          ))}
        </div>
      )}
    </section>
  );
}
