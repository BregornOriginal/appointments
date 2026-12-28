/* eslint-disable react-hooks/set-state-in-effect */
import { useEffect, useMemo, useRef, useState, type FormEvent } from "react";
import { ApiError } from "../api/client";
import {
  getDirectoryProfile,
  replaceDirectoryProfile,
  type DirectoryProfile,
} from "../api/platformAdministration";
import { loadGeographicCatalog, type GeographicCatalog } from "../georef/catalog";

type EditableProfile = {
  locality_id: string;
  address_line: string | null;
  postal_code: string | null;
  public_phone: string | null;
  public_email: string | null;
  website_url: string | null;
  short_description: string | null;
};

function editableProfile(profile: DirectoryProfile | null): EditableProfile {
  return {
    locality_id: profile?.locality_id ?? "",
    address_line: profile?.address_line ?? null,
    postal_code: profile?.postal_code ?? null,
    public_phone: profile?.public_phone ?? null,
    public_email: profile?.public_email ?? null,
    website_url: profile?.website_url ?? null,
    short_description: profile?.short_description ?? null,
  };
}

export function DirectoryProfileEditor({
  clinicId,
  canEdit,
}: {
  clinicId: string;
  canEdit: boolean;
}) {
  const [catalog, setCatalog] = useState<GeographicCatalog>();
  const [profile, setProfile] = useState<DirectoryProfile | null>();
  const [form, setForm] = useState<EditableProfile>(() => editableProfile(null));
  const [provinceId, setProvinceId] = useState("");
  const [loading, setLoading] = useState(false);
  const [saving, setSaving] = useState(false);
  const [error, setError] = useState("");
  const [message, setMessage] = useState("");
  const lifecycle = useRef(0);
  const saveInFlight = useRef(false);

  useEffect(() => {
    const requestId = ++lifecycle.current;
    saveInFlight.current = false;
    setProfile(undefined);
    setForm(editableProfile(null));
    setProvinceId("");
    setCatalog(undefined);
    setLoading(false);
    setSaving(false);
    setError("");
    setMessage("");
    if (!canEdit) return;
    let active = true;
    setLoading(true);
    setError("");
    setMessage("");
    void Promise.all([getDirectoryProfile(clinicId), loadGeographicCatalog()])
      .then(([loadedProfile, loadedCatalog]) => {
        if (!active || requestId !== lifecycle.current) return;
        setProfile(loadedProfile);
        setForm(editableProfile(loadedProfile));
        setProvinceId(loadedProfile?.province_id ?? "");
        setCatalog(loadedCatalog);
      })
      .catch((cause: unknown) => {
        if (!active || requestId !== lifecycle.current) return;
        setError(
          cause instanceof ApiError && cause.status === 403
            ? "No tenés autorización para editar esta ubicación."
            : "No se pudo cargar la ubicación y el perfil. No se guardaron cambios.",
        );
        setProfile(undefined);
        setCatalog(undefined);
      })
      .finally(() => {
        if (active && requestId === lifecycle.current) setLoading(false);
      });
    return () => {
      active = false;
      lifecycle.current += 1;
      saveInFlight.current = false;
    };
  }, [canEdit, clinicId]);

  const localities = useMemo(
    () => catalog?.localities.filter((item) => item.province_id === provinceId) ?? [],
    [catalog, provinceId],
  );
  const currentRetired =
    profile?.locality_id &&
    form.locality_id === profile.locality_id &&
    provinceId === profile.province_id &&
    !localities.some((item) => item.id === profile.locality_id)
      ? { id: profile.locality_id, name: profile.locality ?? profile.locality_id }
      : undefined;
  const validSelection =
    Boolean(catalog?.provinces.some((item) => item.id === provinceId)) &&
    (Boolean(localities.some((item) => item.id === form.locality_id)) || Boolean(currentRetired));

  function setField(field: keyof EditableProfile, value: string) {
    setForm((current) => ({ ...current, [field]: value || null }));
  }

  async function save(event: FormEvent<HTMLFormElement>) {
    event.preventDefault();
    if (
      !canEdit ||
      saveInFlight.current ||
      saving ||
      profile === undefined ||
      !catalog ||
      !validSelection
    ) {
      setError("Seleccioná una localidad válida antes de guardar.");
      return;
    }
    const requestId = lifecycle.current;
    saveInFlight.current = true;
    setSaving(true);
    setError("");
    setMessage("");
    try {
      const saved = await replaceDirectoryProfile(clinicId, form);
      if (requestId !== lifecycle.current) return;
      setProfile(saved);
      setForm(editableProfile(saved));
      setProvinceId(saved?.province_id ?? provinceId);
      setMessage("Ubicación guardada correctamente.");
    } catch (cause: unknown) {
      if (requestId !== lifecycle.current) return;
      if (cause instanceof ApiError && cause.status === 403)
        setError("No tenés autorización para editar esta ubicación.");
      else if (cause instanceof ApiError && cause.status === 400)
        setError("La localidad no es válida o ya no está disponible.");
      else setError("No se pudo guardar la ubicación. Revisá los datos e intentá nuevamente.");
    } finally {
      if (requestId === lifecycle.current) {
        saveInFlight.current = false;
        setSaving(false);
      }
    }
  }

  if (!canEdit) return null;
  return (
    <section className="directory-profile-editor" aria-labelledby="directory-profile-editor-title">
      <h4 id="directory-profile-editor-title">Ubicación pública</h4>
      {loading && <p role="status">Cargando ubicación…</p>}
      {error && <p role="alert">{error}</p>}
      {!loading && catalog && profile !== undefined && (
        <form onSubmit={save}>
          <label>
            Provincia
            <select
              value={provinceId}
              onChange={(event) => {
                setProvinceId(event.target.value);
                setForm((current) => ({ ...current, locality_id: "" }));
              }}
              disabled={saving}
            >
              <option value="">Seleccionar provincia</option>
              {catalog.provinces.map((province) => (
                <option key={province.id} value={province.id}>
                  {province.name}
                </option>
              ))}
            </select>
          </label>
          <label>
            Localidad
            <select
              value={form.locality_id}
              onChange={(event) =>
                setForm((current) => ({ ...current, locality_id: event.target.value }))
              }
              disabled={!provinceId || saving}
              required
            >
              <option value="">Seleccionar localidad</option>
              {currentRetired && (
                <option value={currentRetired.id}>{currentRetired.name} (conservada)</option>
              )}
              {localities.map((locality) => (
                <option key={locality.id} value={locality.id}>
                  {locality.name}
                </option>
              ))}
            </select>
          </label>
          {(
            [
              "address_line",
              "postal_code",
              "public_phone",
              "public_email",
              "website_url",
              "short_description",
            ] as const
          ).map((field) => (
            <label key={field}>
              {field === "address_line" ? "Dirección" : field}
              <input
                value={form[field] ?? ""}
                onChange={(event) => setField(field, event.target.value)}
                disabled={saving}
              />
            </label>
          ))}
          <button className="primary-button" type="submit" disabled={saving || !validSelection}>
            {saving ? "Guardando…" : "Guardar ubicación"}
          </button>
        </form>
      )}
      {message && <p role="status">{message}</p>}
    </section>
  );
}
